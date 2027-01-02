//! One attempt at fetching one file, single stream, resuming a partial file.
//!
//! - A partial file is resumed with `Range: bytes=<size>-` (rule 21).
//! - `206` must start where the partial file ends; `200` means the server
//!   ignored the range, so the file restarts from 0 (rule 21).
//! - `416` counts as complete only when the partial file has the expected size;
//!   a stream that ends early is never complete (rule 22, bug B-ACQ-12).
//! - A connection that sends nothing for the idle timeout is abandoned and
//!   retried with a range (rule 23, bug B-ACQ-13).
//! - An unwritable folder fails with its name; nothing is written elsewhere
//!   (rule 26, bug B-ACQ-14).

use std::{
    error::Error as _,
    io,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::{header, StatusCode};
use tokio::{fs, io::AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::{
    job::FileTarget,
    limits::SpeedLimiter,
    resume::{self, local},
    retry::Failure,
};

/// What one attempt needs besides the file.
pub struct Transfer<'a> {
    pub http: &'a reqwest::Client,
    pub idle_timeout: Duration,
    pub limiter: Arc<SpeedLimiter>,
    pub cancel: &'a CancellationToken,
    /// How many connections a segmented file may use (ADR-0018).
    pub workers: super::segment::workers::Workers,
}

/// Fetches the rest of `file`. `Ok` when the final file is in place.
pub async fn attempt(ctx: &Transfer<'_>, file: &Arc<FileTarget>) -> Result<(), Failure> {
    let link = file.link();
    if link.stream_kind == flasharr_core::ports::DirectLinkKind::Hls {
        return crate::hls::attempt(ctx, file).await;
    }
    let provider_size = link.size_bytes;

    // Mode gate (ADR-0018), before the legacy completeness check: a
    // pre-allocated `.part` is full length while it downloads, so only the
    // sidecar knows whether it is complete. A reusable link with range
    // support and a known size runs through the segment table (one worker
    // until T-A2). Anything else — and any stale sidecar the segmented path
    // could not resolve — falls back to the single stream, whose worst case
    // is "no faster than today".
    let record_path = super::segment::record::record_path_for(&file.path);
    let has_sidecar = tokio::fs::try_exists(&record_path).await.unwrap_or(false);
    if link.reusable {
        let probe = file.probed_or(ctx).await?;
        let total = probe.and_then(|probe| probe.total.filter(|_| probe.range_ok));
        let part_len = match total {
            // Sidecar-less non-empty `.part` is a pre-M11 download: legacy
            // append-resume below. A sidecar-less full part is a complete
            // legacy download: `already_complete` finalizes it below.
            Some(total) if total > 0 && !has_sidecar => Some(
                tokio::fs::metadata(file.part_path())
                    .await
                    .map(|meta| meta.len())
                    .unwrap_or(0),
            ),
            _ => None,
        };
        let segmented = match total {
            Some(total) => total == 0 || has_sidecar || part_len == Some(0),
            None => false,
        };
        if segmented {
            let Some(total) = total else {
                unreachable!("segmented is only true when total is known");
            };
            if super::segment::workers::run(ctx, Arc::clone(file), total).await? {
                return Ok(());
            }
        }
    }
    if has_sidecar {
        // A `.part` accompanied by `.segrecord` is a sparse pre-allocation,
        // never a contiguous legacy prefix: discard both before falling back
        // to the single-stream path.
        super::segment::record::remove(&record_path).await?;
        resume::discard(&file.part_path()).await?;
        file.done.store(0, Ordering::Relaxed);
    }

    if resume::already_complete(file, provider_size).await? {
        return Ok(());
    }
    if let Some(parent) = file.path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|error| local(&error, &file.path, "create the folder"))?;
    }

    let part = file.part_path();
    let mut existing = resume::existing_len(&part).await?;
    if provider_size.is_some_and(|size| existing > size) {
        resume::discard(&part).await?;
        existing = 0;
    }
    file.done.store(existing, Ordering::Relaxed);
    if existing > 0 && provider_size == Some(existing) {
        return resume::finalize(file, existing).await;
    }

    let mut request = crate::headers::apply_link_headers(
        ctx.http.get(link.url.expose()),
        link.url.expose(),
        link.url.expose(),
        &link.headers,
    );
    if existing > 0 {
        request = request.header(header::RANGE, format!("bytes={existing}-"));
    }
    let response = tokio::select! {
        () = ctx.cancel.cancelled() => return Err(Failure::Cancelled),
        sent = tokio::time::timeout(ctx.idle_timeout, request.send()) => match sent {
            Err(_) => return Err(Failure::Timeout),
            Ok(sent) => sent.map_err(|error| classify(&error))?,
        },
    };
    let (start, server_total) = accept_response(&response, existing, &part).await?;
    if let Some(total) = server_total {
        file.size.store(total, Ordering::Relaxed);
    }
    let written = stream_body(ctx, file, response, start).await?;
    check_size(written, server_total, provider_size)?;
    resume::finalize(file, written).await
}

/// Decides where the body goes: appended to the partial file or from byte 0.
/// Returns the offset the body starts at and the full size when known.
async fn accept_response(
    response: &reqwest::Response,
    existing: u64,
    part: &std::path::Path,
) -> Result<(u64, Option<u64>), Failure> {
    let status = response.status();
    let length = response.content_length();
    match status {
        StatusCode::PARTIAL_CONTENT => {
            let (start, total) = content_range(response).unwrap_or((u64::MAX, None));
            if start != existing {
                // The server resumed from another offset: start over.
                resume::discard(part).await?;
                return Err(Failure::RangeNotSatisfiable);
            }
            Ok((existing, total.or_else(|| length.map(|len| existing + len))))
        }
        StatusCode::OK => {
            if existing > 0 {
                resume::discard(part).await?;
            }
            Ok((0, length))
        }
        StatusCode::RANGE_NOT_SATISFIABLE => {
            resume::discard(part).await?;
            Err(Failure::RangeNotSatisfiable)
        }
        other => Err(Failure::Status {
            code: other.as_u16(),
            retry_after: retry_after(response),
        }),
    }
}

/// Writes the body to the partial file. Returns the partial file's size.
async fn stream_body(
    ctx: &Transfer<'_>,
    file: &FileTarget,
    response: reqwest::Response,
    start: u64,
) -> Result<u64, Failure> {
    let part = file.part_path();
    let mut options = fs::OpenOptions::new();
    options.create(true);
    if start == 0 {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    let mut out = options
        .open(&part)
        .await
        .map_err(|error| local(&error, &part, "write the file"))?;
    let mut written = start;
    file.done.store(written, Ordering::Relaxed);
    let mut body = response.bytes_stream();
    let outcome = loop {
        let next = tokio::select! {
            () = ctx.cancel.cancelled() => break Err(Failure::Cancelled),
            next = tokio::time::timeout(ctx.idle_timeout, body.next()) => next,
        };
        let chunk = match next {
            Err(_) => break Err(Failure::Idle),
            Ok(None) => break Ok(()),
            Ok(Some(Err(error))) => break Err(classify(&error)),
            Ok(Some(Ok(chunk))) => chunk,
        };
        tokio::select! {
            () = ctx.cancel.cancelled() => break Err(Failure::Cancelled),
            () = ctx.limiter.take(chunk.len() as u64) => {}
        }
        if let Err(error) = out.write_all(&chunk).await {
            break Err(local(&error, &part, "write the file"));
        }
        written += chunk.len() as u64;
        file.done.store(written, Ordering::Relaxed);
    };
    // Keep what arrived, whatever happened: the next attempt resumes from it.
    let flushed = out.flush().await.and(out.sync_data().await);
    outcome?;
    flushed.map_err(|error| local(&error, &part, "write the file"))?;
    Ok(written)
}

/// A stream that ended before the announced size is cut off, not complete.
///
/// When the server stated the full size and delivered all of it, a different
/// size from the provider is a definite mismatch: retrying would fetch the same
/// file again and again.
fn check_size(
    written: u64,
    server_total: Option<u64>,
    provider: Option<u64>,
) -> Result<(), Failure> {
    let mismatch = |expected| Failure::SizeMismatch {
        expected,
        actual: written,
    };
    match (server_total, provider) {
        (Some(total), _) if written < total => Err(Failure::BodyInterrupted),
        (Some(total), _) if written > total => Err(mismatch(total)),
        (Some(_), Some(expected)) if expected != written => Err(mismatch(expected)),
        (None, Some(expected)) if written < expected => Err(Failure::BodyInterrupted),
        (None, Some(expected)) if written > expected => Err(mismatch(expected)),
        _ => Ok(()),
    }
}

/// `Content-Range: bytes <start>-<end>/<total or *>`.
pub(crate) fn content_range(response: &reqwest::Response) -> Option<(u64, Option<u64>)> {
    let value = response
        .headers()
        .get(header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    let rest = value.strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let start = range.split_once('-')?.0.trim().parse().ok()?;
    Some((start, total.trim().parse().ok()))
}

pub(crate) fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let value = response.headers().get(header::RETRY_AFTER)?.to_str().ok()?;
    value.trim().parse::<u64>().ok().map(Duration::from_secs)
}

/// Types a client error by what it is, never by the words in its message.
pub fn classify(error: &reqwest::Error) -> Failure {
    if error.is_timeout() {
        return Failure::Timeout;
    }
    if let Some(kind) = io_kind(error) {
        match kind {
            io::ErrorKind::ConnectionRefused => return Failure::ConnectionRefused,
            io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
            | io::ErrorKind::UnexpectedEof => return Failure::ConnectionReset,
            io::ErrorKind::TimedOut => return Failure::Timeout,
            _ => {}
        }
    }
    if error.is_connect() {
        return Failure::Connect;
    }
    Failure::BodyInterrupted
}

/// The kind of the first I/O error in the error's source chain.
fn io_kind(error: &reqwest::Error) -> Option<io::ErrorKind> {
    let mut source = error.source();
    while let Some(current) = source {
        if let Some(io_error) = current.downcast_ref::<io::Error>() {
            return Some(io_error.kind());
        }
        source = current.source();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_end_is_cut_off_and_oversize_is_a_mismatch() {
        assert_eq!(
            check_size(50, Some(100), None),
            Err(Failure::BodyInterrupted)
        );
        assert!(matches!(
            check_size(120, Some(100), None),
            Err(Failure::SizeMismatch { .. })
        ));
        assert!(matches!(
            check_size(100, Some(100), Some(90)),
            Err(Failure::SizeMismatch {
                expected: 90,
                actual: 100
            })
        ));
        // Complete per the server but smaller than announced: a mismatch, not a
        // cut-off that would be retried forever.
        assert!(matches!(
            check_size(1500, Some(1500), Some(2000)),
            Err(Failure::SizeMismatch { expected: 2000, .. })
        ));
        assert_eq!(
            check_size(50, None, Some(100)),
            Err(Failure::BodyInterrupted)
        );
        assert_eq!(check_size(100, None, Some(100)), Ok(()));
        assert_eq!(check_size(100, None, None), Ok(()));
    }
}
