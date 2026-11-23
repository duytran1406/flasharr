//! The segmented path with one worker (T-A1).
//!
//! The file runs through a one-segment [`SegmentTable`] whose state is
//! persisted in the `.segrecord` sidecar: the `.part` is pre-allocated with
//! `set_len`, the worker writes at absolute offsets, and the sidecar's
//! position makes a partial pre-allocated file resumable. T-A2 replaces the
//! single worker with several; the table and sidecar code carries over.

use std::sync::atomic::Ordering;

use futures_util::StreamExt;
use reqwest::header;
use tokio::{
    fs,
    io::{AsyncSeekExt, AsyncWriteExt},
};

use crate::{
    job::FileTarget,
    retry::Failure,
    segment::{record, SegmentTable},
    transfer::Transfer,
};

/// Runs `file` through the segmented path. Returns `Ok(true)` when the final
/// file is in place, `Ok(false)` when the caller should fall back to the
/// single stream (stale sidecar with a legacy `.part` beside it).
pub async fn attempt_single(
    ctx: &Transfer<'_>,
    file: &FileTarget,
    total: u64,
) -> Result<bool, Failure> {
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

    let mut table = match record::read(&record_path).await? {
        Some((recorded, records)) => {
            if recorded != total {
                // The server's size changed under us: everything restarts.
                record::remove(&record_path).await?;
                discard_part(&part).await?;
                SegmentTable::split(total, 1)
            } else if let Some(table) = SegmentTable::restore(&records, total) {
                table
            } else {
                // Corrupt or non-tiling record: restart the file.
                record::remove(&record_path).await?;
                discard_part(&part).await?;
                SegmentTable::split(total, 1)
            }
        }
        None => {
            let existing = fs::metadata(&part).await.map(|meta| meta.len()).ok();
            match existing {
                None => SegmentTable::split(total, 1),
                Some(0) => SegmentTable::split(total, 1),
                // A `.part` without a sidecar is a pre-M11 download: leave it
                // to the legacy append-resume.
                Some(_) => return Ok(false),
            }
        }
    };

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

    // The sidecar exists from now on, so no later run can mistake the
    // full-length pre-allocated `.part` for a complete download.
    persist(&record_path, total, &table).await?;

    if let Some(index) = first_unfinished(&table) {
        fetch_segment(ctx, file, &record_path, &mut table, index, total).await?;
    }

    // Every segment complete: verify, drop the sidecar, finalize.
    if table.done_bytes() == total {
        record::remove(&record_path).await?;
        crate::resume::finalize(file, total).await?;
        return Ok(true);
    }
    Ok(false)
}

fn first_unfinished(table: &SegmentTable) -> Option<usize> {
    table
        .segments()
        .iter()
        .position(|segment| segment.position < segment.end)
}

/// Fetches one segment with a range request, writing at absolute offsets and
/// persisting the position after every chunk.
async fn fetch_segment(
    ctx: &Transfer<'_>,
    file: &FileTarget,
    record_path: &std::path::Path,
    table: &mut SegmentTable,
    index: usize,
    total: u64,
) -> Result<(), Failure> {
    let segment = table.segments()[index];
    let part = file.part_path();
    let request = ctx
        .http
        .get(file.link().url.expose())
        .header(
            header::RANGE,
            format!("bytes={}-{}", segment.position, segment.end - 1),
        )
        .header(header::IF_RANGE, if_range_value(file));
    let response = tokio::select! {
        () = ctx.cancel.cancelled() => return Err(Failure::Cancelled),
        sent = request.send() => sent.map_err(|error| crate::transfer::classify(&error))?,
    };
    let response = accept(response, &segment, total).await?;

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
            () = ctx.cancel.cancelled() => break Err(Failure::Cancelled),
            next = tokio::time::timeout(ctx.idle_timeout, body.next()) => next,
        };
        let chunk = match next {
            Err(_) => break Err(Failure::Idle),
            Ok(None) => break Ok(()),
            Ok(Some(Err(error))) => break Err(crate::transfer::classify(&error)),
            Ok(Some(Ok(chunk))) => chunk,
        };
        tokio::select! {
            () = ctx.cancel.cancelled() => break Err(Failure::Cancelled),
            () = ctx.limiter.take(chunk.len() as u64) => {}
        }
        if let Err(error) = handle.write_all(&chunk).await {
            break Err(local(&error, &part, "write the file"));
        }
        written += chunk.len() as u64;
        table.advance(index, chunk.len() as u64);
        file.done.store(table.done_bytes(), Ordering::Relaxed);
        persist(record_path, total, table).await?;
        if written >= table.segments()[index].end {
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

/// The sidecar is small and rewritten in place on every chunk; the 1 s tick
/// batching arrives with the multi-worker pass (T-A2).
async fn persist(
    record_path: &std::path::Path,
    total: u64,
    table: &SegmentTable,
) -> Result<(), Failure> {
    let records: Vec<record::Record> = table
        .segments()
        .iter()
        .map(|segment| record::Record {
            start: segment.start,
            position: segment.position,
            end: segment.end,
        })
        .collect();
    record::write(record_path, total, &records).await
}

/// Validates the response: a `206` must start at the segment position and
/// cover it. Anything else is a stale view of the file.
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

/// `If-Range` validator captured at resolve; empty for now until the probe
/// stores ETag/Last-Modified (T-A3 carries the validator).
fn if_range_value(file: &FileTarget) -> String {
    let _ = file;
    String::new()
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
