//! The segmented transfer with several connections (T-A2).
//!
//! The file runs through a [`SegmentTable`] shared by independent workers:
//! each opens its own connection with a `Range` request and writes at
//! absolute offsets into the pre-allocated `.part`. Connections grow with a
//! slow start (1 → 2 → 4 → …, capped by `segments_per_file`); when one
//! finishes, it claims half of the segment with the most remaining work
//! ([`Segments::claim`], floor `max_reassign_kib`). Crash-recovery state
//! lives in the `.segrecord` sidecar, flushed at most once per second and
//! always when the transfer stops.

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use reqwest::header;
use tokio::{
    fs,
    io::{AsyncSeekExt, AsyncWriteExt},
};
use tokio_util::sync::CancellationToken;

use crate::{
    job::FileTarget,
    limits::SpeedLimiter,
    retry::Failure,
    segment::{record, state::Segments, SegmentTable},
    transfer::Transfer,
};

/// How the segmented transfer is configured.
#[derive(Debug, Clone, Copy)]
pub struct Workers {
    /// Connections per file, 1 to 16.
    pub segments_per_file: u8,
    /// The smallest remaining range worth handing to another connection.
    pub max_reassign_kib: u32,
}

impl Default for Workers {
    fn default() -> Self {
        Self {
            segments_per_file: 4,
            max_reassign_kib: 512,
        }
    }
}

impl Workers {
    /// From the `downloads` settings section, clamped to the valid ranges.
    pub fn from_settings(settings: &crate::settings::DownloadSettings) -> Self {
        Self {
            segments_per_file: settings.segments_per_file.clamp(1, 16),
            max_reassign_kib: settings.max_reassign_kib.clamp(64, 65536),
        }
    }
}

/// Runs `file` through the segmented path. Returns `Ok(true)` when the final
/// file is in place, `Ok(false)` when the caller should fall back to the
/// single stream (a pre-M11 `.part` without a sidecar, an empty file).
pub async fn run(ctx: &Transfer<'_>, file: Arc<FileTarget>, total: u64) -> Result<bool, Failure> {
    let config = ctx.workers;
    let cancel = ctx.cancel.clone();
    if total == 0 {
        // An empty file needs no segments; the single stream handles it.
        return Ok(false);
    }
    let part = file.part_path();
    let record_path = record::record_path_for(&file.path);
    if let Some(parent) = part.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|error| local(&error, &part, "create the folder"))?;
    }

    let loaded = match record::read(&record_path).await {
        Ok(loaded) => loaded,
        Err(Failure::StaleSegments { .. }) => {
            // Corrupt sidecar on disk: discard both the sidecar and the sparse
            // pre-allocated `.part` and start fresh from byte 0.
            record::remove(&record_path).await?;
            discard_part(&part).await?;
            file.done.store(0, std::sync::atomic::Ordering::Relaxed);
            None
        }
        Err(other) => return Err(other),
    };
    let table = match loaded {
        Some((recorded, records)) => {
            if recorded != total {
                // The server's size changed under us: everything restarts.
                record::remove(&record_path).await?;
                discard_part(&part).await?;
                file.done.store(0, std::sync::atomic::Ordering::Relaxed);
                SegmentTable::split(total, 1)
            } else if let Some(table) = SegmentTable::restore(&records, total) {
                table
            } else {
                // Corrupt or non-tiling record: restart the file.
                record::remove(&record_path).await?;
                discard_part(&part).await?;
                file.done.store(0, std::sync::atomic::Ordering::Relaxed);
                SegmentTable::split(total, 1)
            }
        }
        None => {
            let existing = fs::metadata(&part).await.map(|meta| meta.len()).ok();
            match existing {
                None | Some(0) => SegmentTable::split(total, 1),
                // A `.part` without a sidecar is a pre-M11 download: leave it
                // to the legacy append-resume.
                Some(_) => return Ok(false),
            }
        }
    };

    let segments = Arc::new(Segments::new(table, total));
    // Persist `.segrecord` BEFORE pre-allocating `.part` to `total` bytes:
    // if SIGKILL or power loss hits immediately after `set_len(total)`, the
    // sidecar proves `.part` is a sparse pre-allocation rather than a finished
    // legacy download.
    segments.flush(file.as_ref()).await?;

    // Pre-allocate the part so the file system cannot fail half-way.
    if fs::metadata(&part)
        .await
        .map(|meta| meta.len())
        .unwrap_or(0)
        != total
    {
        let handle = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&part)
            .await
            .map_err(|error| local(&error, &part, "open the file"))?;
        handle
            .set_len(total)
            .await
            .map_err(|error| local(&error, &part, "pre-allocate the file"))?;
    }

    // Slow start: one connection, then 2, 4, … while the table still has
    // work worth splitting. Each worker is a tokio task with its own
    // connection and file handle.
    let initial_unfinished = u32::try_from(segments.unfinished_count()).unwrap_or(u32::MAX);
    let attempt_cancel = cancel.child_token();
    let mut handles = Vec::new();
    let mut connections = 1u32;
    loop {
        let task = Task {
            http: ctx.http.clone(),
            idle_timeout: ctx.idle_timeout,
            limiter: Arc::clone(&ctx.limiter),
            cancel: attempt_cancel.clone(),
            config,
        };
        let task_file = Arc::clone(&file);
        let task_segments = Arc::clone(&segments);
        handles.push(tokio::spawn(async move {
            worker(&task, task_file, task_segments).await
        }));
        if connections >= u32::from(config.segments_per_file) {
            break;
        }
        // Only split a new segment once every already-restored unfinished
        // segment has a dedicated worker slot.
        if connections >= initial_unfinished && segments.claim(min_bytes(&config)).is_none() {
            break;
        }
        connections += 1;
    }

    let mut first_error: Option<Failure> = None;
    for handle in handles {
        match handle.await {
            Ok(Ok(())) => {}
            Ok(Err(failure @ Failure::StaleSegments { .. })) => {
                if !matches!(first_error, Some(Failure::StaleSegments { .. })) {
                    first_error = Some(failure);
                }
            }
            Ok(Err(Failure::Cancelled)) if !cancel.is_cancelled() => {
                // Stopped early because a sibling worker hit `StaleSegments`.
            }
            Ok(Err(failure)) if first_error.is_none() => first_error = Some(failure),
            Ok(Err(_)) => {}
            Err(join_error) if first_error.is_none() => {
                first_error = Some(Failure::Local {
                    kind: std::io::ErrorKind::Other,
                    path: part.clone(),
                    action: "join a download worker",
                });
                let _ = join_error;
            }
            Err(_) => {}
        }
    }
    if !cancel.is_cancelled()
        && !matches!(first_error, Some(Failure::StaleSegments { .. }))
        && segments.complete()
    {
        // Every byte delivered: verify, drop the sidecar, finalize.
        segments.drop_record(file.as_ref()).await?;
        crate::resume::finalize(file.as_ref(), total).await?;
        return Ok(true);
    }
    if let Some(failure) = first_error {
        if let Failure::StaleSegments { ref reason } = failure {
            record::remove(&record_path).await?;
            discard_part(&part).await?;
            file.done.store(0, std::sync::atomic::Ordering::Relaxed);
            if reason == "the server's size changed" {
                file.clear_probe();
            } else {
                file.disable_range();
            }
        } else {
            segments.flush(file.as_ref()).await?;
        }
        return Err(failure);
    }

    segments.flush(file.as_ref()).await?;
    // Incomplete but error-free (cancel): keep the sidecar for the resume.
    Err(Failure::Cancelled)
}

/// What one worker task owns: cheap clones of the shared handles.
struct Task {
    http: reqwest::Client,
    idle_timeout: Duration,
    limiter: Arc<SpeedLimiter>,
    cancel: CancellationToken,
    config: Workers,
}

/// One connection: claim work, fetch it with a range request, write at
/// absolute offsets, claim again — until the file is complete, nothing worth
/// splitting remains, or the connection fails.
async fn worker(
    task: &Task,
    file: Arc<FileTarget>,
    segments: Arc<Segments>,
) -> Result<(), Failure> {
    loop {
        if segments.complete() || task.cancel.is_cancelled() {
            return Ok(());
        }
        // Take a segment nobody owns; when everything is owned, try to steal
        // half of the one with the most remaining work.
        let index = match segments.take_unfinished() {
            Some(index) => index,
            None => match segments.claim_owned(min_bytes(&task.config)) {
                Some(index) => index,
                None => return Ok(()),
            },
        };
        if let Err(failure) = fetch_segment(task, &file, &segments, index).await {
            if cancels_siblings(&failure) {
                task.cancel.cancel();
            } else {
                segments.release(index);
            }
            if !matches!(failure, Failure::StaleSegments { .. }) {
                segments.flush(file.as_ref()).await?;
            }
            return Err(failure);
        }
        segments.flush(file.as_ref()).await?;
    }
}

fn cancels_siblings(failure: &Failure) -> bool {
    matches!(
        failure,
        Failure::StaleSegments { .. }
            | Failure::Status {
                code: 400 | 401 | 402 | 403 | 404 | 410 | 429 | 451,
                ..
            }
            | Failure::Local { .. }
            | Failure::BadContent { .. }
            | Failure::SizeMismatch { .. }
    )
}

fn min_bytes(config: &Workers) -> u64 {
    u64::from(config.max_reassign_kib) * 1024
}

/// Fetches one segment with a range request, writing at absolute offsets and
/// updating the shared table after every chunk.
async fn fetch_segment(
    task: &Task,
    file: &FileTarget,
    segments: &Segments,
    index: usize,
) -> Result<(), Failure> {
    let flush_interval = Duration::from_secs(1);
    let segment = match segments.segments().get(index) {
        Some(segment) => *segment,
        None => return Ok(()),
    };
    let part = file.part_path();
    let link = file.link();
    let mut request = crate::headers::apply_link_headers(
        task.http.get(link.url.expose()).header(
            header::RANGE,
            format!("bytes={}-{}", segment.position, segment.end - 1),
        ),
        link.url.expose(),
        link.url.expose(),
        &link.headers,
    );
    if let Some(validator) = if_range_value(file).filter(|value| !value.trim().is_empty()) {
        request = request.header(header::IF_RANGE, validator);
    }
    let response = tokio::select! {
        () = task.cancel.cancelled() => return Err(Failure::Cancelled),
        sent = tokio::time::timeout(task.idle_timeout, request.send()) => match sent {
            Err(_) => return Err(Failure::Timeout),
            Ok(sent) => sent.map_err(|error| crate::transfer::classify(&error))?,
        },
    };
    let response = accept(response, &segment, segments.total_bytes()).await?;

    let mut handle = fs::OpenOptions::new()
        .write(true)
        .open(&part)
        .await
        .map_err(|error| local(&error, &part, "write the file"))?;
    handle
        .seek(std::io::SeekFrom::Start(segment.position))
        .await
        .map_err(|error| local(&error, &part, "seek the file"))?;

    let mut written = segment.position;
    let mut body = response.bytes_stream();
    loop {
        let next = tokio::select! {
            () = task.cancel.cancelled() => break Err(Failure::Cancelled),
            next = tokio::time::timeout(task.idle_timeout, body.next()) => next,
        };
        let chunk = match next {
            Err(_) => break Err(Failure::Idle),
            Ok(None) => break Ok(()),
            Ok(Some(Err(error))) => break Err(crate::transfer::classify(&error)),
            Ok(Some(Ok(chunk))) => chunk,
        };
        tokio::select! {
            () = task.cancel.cancelled() => break Err(Failure::Cancelled),
            () = task.limiter.take(chunk.len() as u64) => {}
        }
        let current_end = segments.segment_end(index).unwrap_or(segment.end);
        if written >= current_end {
            break Ok(());
        }
        let remaining = current_end - written;
        let take = usize::try_from(remaining).map_or(chunk.len(), |limit| chunk.len().min(limit));
        if let Err(error) = handle.write_all(&chunk[..take]).await {
            break Err(local(&error, &part, "write the file"));
        }
        written += take as u64;
        segments.advance(index, take as u64);
        file.done
            .store(segments.done_bytes(), std::sync::atomic::Ordering::Relaxed);
        if segments.flush_due(flush_interval) {
            segments.flush(file).await?;
        }
        if written >= current_end {
            break Ok(());
        }
    }?;

    handle
        .flush()
        .await
        .map_err(|error| local(&error, &part, "write the file"))?;
    handle
        .sync_data()
        .await
        .map_err(|error| local(&error, &part, "write the file"))?;
    Ok(())
}

/// Validates the response: a `206` must start at the segment position and
/// carry the same total. Anything else is a stale view of the file.
async fn accept(
    response: reqwest::Response,
    segment: &super::Segment,
    total: u64,
) -> Result<reqwest::Response, Failure> {
    use reqwest::StatusCode;
    let status = response.status();
    match status {
        StatusCode::PARTIAL_CONTENT => {
            let (start, response_total) =
                crate::transfer::content_range(&response).unwrap_or((u64::MAX, None));
            if start != segment.position {
                return Err(Failure::StaleSegments {
                    reason: "the server resumed from another offset".to_owned(),
                });
            }
            if let Some(response_total) = response_total {
                if response_total != total {
                    return Err(Failure::StaleSegments {
                        reason: "the server's size changed".to_owned(),
                    });
                }
            }
            Ok(response)
        }
        StatusCode::OK => Err(Failure::StaleSegments {
            reason: "the server ignored the range".to_owned(),
        }),
        StatusCode::RANGE_NOT_SATISFIABLE => Err(Failure::StaleSegments {
            reason: "the host refused to resume the segment".to_owned(),
        }),
        _ => Err(Failure::Status {
            code: status.as_u16(),
            retry_after: crate::transfer::retry_after(&response),
        }),
    }
}

/// Optional strong `If-Range` validator (`ETag` or `Last-Modified`).
///
/// RFC 9110 §13.1.5 requires a valid strong entity-tag or HTTP-date whenever
/// `If-Range` is sent; an empty or mismatched header forces compliant HTTP
/// servers and CDNs to ignore `Range` and answer `200 OK` with the full body.
fn if_range_value(file: &FileTarget) -> Option<String> {
    let _ = file;
    None
}

async fn discard_part(part: &std::path::Path) -> Result<(), Failure> {
    match fs::remove_file(part).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(local(&error, part, "remove the partial file")),
    }
}

fn local(error: &std::io::Error, path: &std::path::Path, action: &'static str) -> Failure {
    Failure::Local {
        kind: error.kind(),
        path: path.to_path_buf(),
        action,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::sync::atomic::{AtomicUsize, Ordering};

    use flasharr_core::{domain::locator::SensitiveUrl, ports::DirectLink};
    use tokio::{io::AsyncReadExt, net::TcpListener};

    use super::*;

    fn test_file(path: std::path::PathBuf, url: String, size: u64) -> Arc<FileTarget> {
        Arc::new(FileTarget::new(
            DirectLink {
                url: SensitiveUrl::new(url),
                file_name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                size_bytes: Some(size),
                expires_at: None,
                reusable: true,
                checksum: None,
                headers: Vec::new(),
                stream_kind: flasharr_core::ports::DirectLinkKind::File,
            },
            path,
        ))
    }

    fn test_transfer<'a>(
        http: &'a reqwest::Client,
        limiter: Arc<SpeedLimiter>,
        cancel: &'a CancellationToken,
        idle_timeout: Duration,
        workers: Workers,
    ) -> Transfer<'a> {
        Transfer {
            http,
            idle_timeout,
            limiter,
            cancel,
            workers,
        }
    }

    fn parse_range(request: &str, total: u64) -> (u64, u64) {
        for line in request.lines() {
            if let Some(val) = line
                .strip_prefix("range: bytes=")
                .or_else(|| line.strip_prefix("Range: bytes="))
            {
                let (s, e) = val.trim().split_once('-').unwrap_or(("0", ""));
                let start = s.parse::<u64>().unwrap_or(0);
                let end = e
                    .parse::<u64>()
                    .unwrap_or_else(|_| total.saturating_sub(1))
                    .min(total.saturating_sub(1));
                return (start, end);
            }
        }
        (0, total.saturating_sub(1))
    }

    #[tokio::test]
    async fn header_stall_times_out_for_both_single_stream_and_segmented() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                held.push(stream);
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let http = reqwest::Client::new();
        let limiter = Arc::new(SpeedLimiter::default());
        let cancel = CancellationToken::new();
        let idle = Duration::from_millis(200);

        let single_file = test_file(
            dir.path().join("single.bin"),
            format!("http://{addr}/single.bin"),
            1024,
        );
        single_file.disable_range();
        let ctx_single = test_transfer(
            &http,
            Arc::clone(&limiter),
            &cancel,
            idle,
            Workers {
                segments_per_file: 1,
                max_reassign_kib: 64,
            },
        );
        let started = std::time::Instant::now();
        let err = crate::transfer::attempt(&ctx_single, &single_file)
            .await
            .unwrap_err();
        assert_eq!(err, Failure::Timeout);
        assert!(started.elapsed() < Duration::from_secs(2));

        let seg_file = test_file(
            dir.path().join("seg.bin"),
            format!("http://{addr}/seg.bin"),
            1024,
        );
        let ctx_seg = test_transfer(
            &http,
            limiter,
            &cancel,
            idle,
            Workers {
                segments_per_file: 1,
                max_reassign_kib: 64,
            },
        );
        let started = std::time::Instant::now();
        let err = run(&ctx_seg, seg_file, 1024).await.unwrap_err();
        assert_eq!(err, Failure::Timeout);
        assert!(started.elapsed() < Duration::from_secs(2));

        server.abort();
    }

    #[tokio::test]
    async fn sibling_403_cancels_stalled_worker_immediately() {
        let total = 256 * 1024u64;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let req_count = Arc::new(AtomicUsize::new(0));
        let req_count_bg = Arc::clone(&req_count);
        let server = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((mut stream, _)) = listener.accept().await {
                let n = req_count_bg.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // First worker stalls before headers.
                    held.push(stream);
                } else {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf).await;
                    let resp = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(resp.as_bytes()).await;
                }
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let file = test_file(
            dir.path().join("auth.bin"),
            format!("http://{addr}/auth.bin"),
            total,
        );
        let http = reqwest::Client::new();
        let cancel = CancellationToken::new();
        let ctx = test_transfer(
            &http,
            Arc::new(SpeedLimiter::default()),
            &cancel,
            Duration::from_secs(10),
            Workers {
                segments_per_file: 2,
                max_reassign_kib: 64,
            },
        );
        let started = std::time::Instant::now();
        let err = run(&ctx, file, total).await.unwrap_err();
        assert!(matches!(err, Failure::Status { code: 403, .. }), "{err:?}");
        assert!(started.elapsed() < Duration::from_secs(2));

        server.abort();
    }

    #[tokio::test]
    async fn reset_releases_segment_so_sibling_completes_file() {
        let payload: Vec<u8> = (0..(256 * 1024)).map(|i| (i * 31 % 251) as u8).collect();
        let total = payload.len() as u64;
        let payload_arc = Arc::new(payload.clone());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let req_count = Arc::new(AtomicUsize::new(0));
        let req_count_bg = Arc::clone(&req_count);
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let n = req_count_bg.fetch_add(1, Ordering::SeqCst);
                let data = Arc::clone(&payload_arc);
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let read = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..read]);
                    let (start, end) = parse_range(&req, total);
                    if n == 0 {
                        // Drop connection abruptly on the first segment request.
                        let _ = stream.shutdown().await;
                        return;
                    }
                    let slice = &data[start as usize..=end as usize];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        slice.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes()).await;
                    let _ = stream.write_all(slice).await;
                });
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("recovered.bin");
        let file = test_file(final_path.clone(), format!("http://{addr}/recovered.bin"), total);
        let http = reqwest::Client::new();
        let cancel = CancellationToken::new();
        let ctx = test_transfer(
            &http,
            Arc::new(SpeedLimiter::default()),
            &cancel,
            Duration::from_secs(5),
            Workers {
                segments_per_file: 2,
                max_reassign_kib: 64,
            },
        );
        let done = run(&ctx, file, total).await.unwrap();
        assert!(done);
        let on_disk = fs::read(&final_path).await.unwrap();
        assert_eq!(on_disk, payload);

        server.abort();
    }

    #[tokio::test]
    async fn fetch_segment_stops_at_shortened_end_after_tail_steal() {
        let total = 256 * 1024u64;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf).await;
                let body = vec![0xAAu8; total as usize];
                let hdr = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{total}\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n",
                    total - 1
                );
                let _ = stream.write_all(hdr.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let file = test_file(
            dir.path().join("stolen.bin"),
            format!("http://{addr}/stolen.bin"),
            total,
        );
        let part = file.part_path();
        let handle = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part)
            .await
            .unwrap();
        handle.set_len(total).await.unwrap();
        drop(handle);

        let segments = Arc::new(Segments::new(SegmentTable::split(total, 1), total));
        assert_eq!(segments.take_unfinished(), Some(0));
        // Steal the second half before the worker streams bytes.
        let stolen = segments.claim_owned(64 * 1024).unwrap();
        assert_eq!(stolen, 1);
        let new_end = segments.segment_end(0).unwrap();
        assert_eq!(new_end, total / 2);

        let task = Task {
            http: reqwest::Client::new(),
            idle_timeout: Duration::from_secs(5),
            limiter: Arc::new(SpeedLimiter::default()),
            cancel: CancellationToken::new(),
            config: Workers {
                segments_per_file: 2,
                max_reassign_kib: 64,
            },
        };
        fetch_segment(&task, &file, &segments, 0).await.unwrap();
        assert_eq!(segments.done_bytes(), new_end);
        let bytes = fs::read(&part).await.unwrap();
        assert!(bytes[..new_end as usize].iter().all(|&b| b == 0xAA));
        assert!(bytes[new_end as usize..].iter().all(|&b| b == 0x00));

        server.abort();
    }
}
