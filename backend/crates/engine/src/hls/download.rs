//! Parallel resumable HLS segment, init-map, and AES-128 key fetcher.
//!
//! Writes every object atomically (`*.tmp` → rename) into `<file>.hls_parts/`
//! so interrupted or expired downloads resume cleanly without re-fetching
//! already-completed segments.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::header;
use tokio::{fs, io::AsyncWriteExt, sync::Mutex};
use tokio_util::sync::CancellationToken;

use crate::{
    headers::apply_link_headers,
    job::FileTarget,
    resume::local,
    retry::Failure,
    transfer::{classify, retry_after, Transfer},
};

use super::playlist::{ByteRange, MediaPlaylist};

/// Maximum playlist body size accepted (4 MiB).
pub const MAX_PLAYLIST_BYTES: usize = 4 * 1024 * 1024;
const WORKER_CAP: usize = 8;
const SEGMENT_RETRIES: u32 = 2;

/// Stored in `<staging_dir>/state.txt` to verify resume compatibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagingState {
    pub segment_count: usize,
    pub audio_segment_count: usize,
    pub has_map: bool,
}

impl StagingState {
    fn encode(&self) -> String {
        format!(
            "{} {} {}",
            self.segment_count,
            self.audio_segment_count,
            u8::from(self.has_map)
        )
    }

    fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split_whitespace();
        let segment_count = parts.next()?.parse().ok()?;
        let audio_segment_count = parts.next()?.parse().ok()?;
        let has_map = match parts.next()? {
            "1" => true,
            "0" => false,
            _ => return None,
        };
        Some(Self {
            segment_count,
            audio_segment_count,
            has_map,
        })
    }
}

/// Fetches a playlist body (bounded to [`MAX_PLAYLIST_BYTES`]) and returns
/// `(final_url, body_text)`.
pub async fn fetch_playlist(
    ctx: &Transfer<'_>,
    url: &str,
    origin_url: &str,
    headers: &[flasharr_core::domain::locator::StreamHeader],
) -> Result<(reqwest::Url, String), Failure> {
    let req = apply_link_headers(ctx.http.get(url), url, origin_url, headers);
    let resp = tokio::select! {
        () = ctx.cancel.cancelled() => return Err(Failure::Cancelled),
        sent = tokio::time::timeout(ctx.idle_timeout, req.send()) => match sent {
            Err(_) => return Err(Failure::Timeout),
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(classify(&e)),
        }
    };
    let status = resp.status();
    if !status.is_success() {
        return Err(Failure::Status {
            code: status.as_u16(),
            retry_after: retry_after(&resp),
        });
    }
    let final_url = resp.url().clone();
    let bytes = read_bounded_body(ctx, resp, MAX_PLAYLIST_BYTES).await?;
    let text = String::from_utf8(bytes).map_err(|_| Failure::BadContent {
        reason: "HLS playlist is not valid UTF-8.".to_owned(),
    })?;
    Ok((final_url, text))
}

/// Ensures `staging_dir` matches the playlist shape; wipes it if incompatible.
pub async fn prepare_staging(
    staging_dir: &Path,
    expected: &StagingState,
) -> Result<(), Failure> {
    let state_path = staging_dir.join("state.txt");
    if let Ok(raw) = fs::read_to_string(&state_path).await {
        if StagingState::decode(&raw).as_ref() == Some(expected) {
            return Ok(());
        }
        let _ = fs::remove_dir_all(staging_dir).await;
    }
    fs::create_dir_all(staging_dir)
        .await
        .map_err(|e| local(&e, staging_dir, "create HLS staging folder"))?;
    write_atomic(&state_path, expected.encode().as_bytes()).await
}

/// Downloads all init maps, AES-128 keys, and segments for one track.
pub async fn download_track(
    ctx: &Transfer<'_>,
    file: &Arc<FileTarget>,
    staging_dir: &Path,
    prefix: &str,
    media: &MediaPlaylist,
    total_all_segments: usize,
) -> Result<(), Failure> {
    let link = file.link();
    let origin_url = link.url.expose().to_owned();
    let headers = link.headers.clone();

    for (i, map) in media.maps.iter().enumerate() {
        let dest = staging_dir.join(format!("{prefix}_init_{i}.bin"));
        fetch_if_missing(ctx, &map.uri, &origin_url, &headers, map.byte_range, &dest).await?;
    }
    for (i, key) in media.keys.iter().enumerate() {
        let dest = staging_dir.join(format!("{prefix}_key_{i}.bin"));
        fetch_if_missing(ctx, &key.uri, &origin_url, &headers, None, &dest).await?;
    }

    let existing_bytes = sum_existing_segments(staging_dir, prefix, media.segments.len()).await;
    let done_count = count_existing_segments(staging_dir, prefix, media.segments.len()).await;
    if prefix == "seg" {
        file.done.store(existing_bytes, Ordering::Relaxed);
    } else {
        file.done.fetch_add(existing_bytes, Ordering::Relaxed);
    }

    let pending: Vec<_> = futures_util::stream::iter(0..media.segments.len())
        .filter(|idx| {
            let dest = segment_path(staging_dir, prefix, *idx);
            async move { !is_non_empty_file(&dest).await }
        })
        .collect()
        .await;
    if pending.is_empty() {
        return Ok(());
    }

    let shared_bytes = Arc::new(AtomicU64::new(file.done.load(Ordering::Relaxed)));
    let shared_done = Arc::new(AtomicUsize::new(done_count));
    let queue = Arc::new(Mutex::new(pending.into_iter()));
    let worker_cancel = ctx.cancel.child_token();
    let first_error: Arc<Mutex<Option<Failure>>> = Arc::new(Mutex::new(None));
    let concurrency = usize::from(ctx.workers.segments_per_file.clamp(1, WORKER_CAP as u8));

    let mut handles = Vec::with_capacity(concurrency);
    for _ in 0..concurrency {
        let http = ctx.http.clone();
        let idle = ctx.idle_timeout;
        let limiter = Arc::clone(&ctx.limiter);
        let cancel = worker_cancel.clone();
        let file = Arc::clone(file);
        let staging = staging_dir.to_path_buf();
        let pfx = prefix.to_owned();
        let segs = media.segments.clone();
        let origin = origin_url.clone();
        let hdrs = headers.clone();
        let queue = Arc::clone(&queue);
        let shared_bytes = Arc::clone(&shared_bytes);
        let shared_done = Arc::clone(&shared_done);
        let first_error = Arc::clone(&first_error);
        handles.push(tokio::spawn(async move {
            loop {
                if cancel.is_cancelled() {
                    break;
                }
                let next_idx = { queue.lock().await.next() };
                let Some(idx) = next_idx else {
                    break;
                };
                let seg = &segs[idx];
                let dest = segment_path(&staging, &pfx, idx);
                let result = fetch_segment_with_retries(
                    &http,
                    idle,
                    &limiter,
                    &cancel,
                    &seg.uri,
                    &origin,
                    &hdrs,
                    seg.byte_range,
                    &dest,
                )
                .await;
                match result {
                    Ok(bytes) => {
                        let total_bytes = shared_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
                        let finished = shared_done.fetch_add(1, Ordering::Relaxed) + 1;
                        file.done.store(total_bytes, Ordering::Relaxed);
                        if finished > 0 && total_all_segments > 0 {
                            let avg = total_bytes / (finished as u64);
                            file.size
                                .store(avg.saturating_mul(total_all_segments as u64), Ordering::Relaxed);
                        }
                    }
                    Err(failure) => {
                        let mut guard = first_error.lock().await;
                        if guard.is_none() {
                            *guard = Some(failure);
                        }
                        worker_cancel_now(&cancel);
                        break;
                    }
                }
            }
        }));
    }

    for handle in handles {
        let _ = handle.await;
    }
    if ctx.cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    if let Some(err) = first_error.lock().await.take() {
        return Err(err);
    }
    Ok(())
}

pub fn segment_path(staging_dir: &Path, prefix: &str, idx: usize) -> PathBuf {
    staging_dir.join(format!("{prefix}_{idx:06}.bin"))
}

fn worker_cancel_now(token: &CancellationToken) {
    token.cancel();
}

async fn fetch_if_missing(
    ctx: &Transfer<'_>,
    uri: &str,
    origin_url: &str,
    headers: &[flasharr_core::domain::locator::StreamHeader],
    byte_range: Option<ByteRange>,
    dest: &Path,
) -> Result<(), Failure> {
    if is_non_empty_file(dest).await {
        return Ok(());
    }
    let _ = fetch_segment_with_retries(
        ctx.http,
        ctx.idle_timeout,
        &ctx.limiter,
        ctx.cancel,
        uri,
        origin_url,
        headers,
        byte_range,
        dest,
    )
    .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn fetch_segment_with_retries(
    http: &reqwest::Client,
    idle_timeout: Duration,
    limiter: &Arc<crate::limits::SpeedLimiter>,
    cancel: &CancellationToken,
    uri: &str,
    origin_url: &str,
    headers: &[flasharr_core::domain::locator::StreamHeader],
    byte_range: Option<ByteRange>,
    dest: &Path,
) -> Result<u64, Failure> {
    let mut attempt = 0u32;
    loop {
        match fetch_one_atomic(
            http,
            idle_timeout,
            limiter,
            cancel,
            uri,
            origin_url,
            headers,
            byte_range,
            dest,
        )
        .await
        {
            Ok(n) => return Ok(n),
            Err(Failure::Cancelled) => return Err(Failure::Cancelled),
            Err(err) if attempt < SEGMENT_RETRIES && is_quick_retryable(&err) => {
                attempt += 1;
                let backoff = Duration::from_millis(500 * u64::from(attempt));
                tokio::select! {
                    () = cancel.cancelled() => return Err(Failure::Cancelled),
                    () = tokio::time::sleep(backoff) => {}
                }
            }
            Err(err) => return Err(err),
        }
    }
}

fn is_quick_retryable(failure: &Failure) -> bool {
    matches!(
        failure,
        Failure::Timeout
            | Failure::Idle
            | Failure::BodyInterrupted
            | Failure::ConnectionReset
            | Failure::Connect
            | Failure::Status { code: 500..=599, .. }
    )
}

#[allow(clippy::too_many_arguments)]
async fn fetch_one_atomic(
    http: &reqwest::Client,
    idle_timeout: Duration,
    limiter: &Arc<crate::limits::SpeedLimiter>,
    cancel: &CancellationToken,
    uri: &str,
    origin_url: &str,
    headers: &[flasharr_core::domain::locator::StreamHeader],
    byte_range: Option<ByteRange>,
    dest: &Path,
) -> Result<u64, Failure> {
    let mut req = apply_link_headers(http.get(uri), uri, origin_url, headers);
    if let Some(br) = byte_range {
        req = req.header(header::RANGE, format!("bytes={}-{}", br.start, br.end));
    }
    let resp = tokio::select! {
        () = cancel.cancelled() => return Err(Failure::Cancelled),
        sent = tokio::time::timeout(idle_timeout, req.send()) => match sent {
            Err(_) => return Err(Failure::Timeout),
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(classify(&e)),
        }
    };
    let status = resp.status();
    if !status.is_success() {
        return Err(Failure::Status {
            code: status.as_u16(),
            retry_after: retry_after(&resp),
        });
    }

    let tmp = dest.with_extension("bin.tmp");
    let mut out = fs::File::create(&tmp)
        .await
        .map_err(|e| local(&e, &tmp, "create HLS segment"))?;
    let mut body = resp.bytes_stream();
    let mut written = 0u64;
    let res = loop {
        let next = tokio::select! {
            () = cancel.cancelled() => break Err(Failure::Cancelled),
            chunk = tokio::time::timeout(idle_timeout, body.next()) => chunk,
        };
        let chunk = match next {
            Err(_) => break Err(Failure::Idle),
            Ok(None) => break Ok(()),
            Ok(Some(Err(e))) => break Err(classify(&e)),
            Ok(Some(Ok(c))) => c,
        };
        tokio::select! {
            () = cancel.cancelled() => break Err(Failure::Cancelled),
            () = limiter.take(chunk.len() as u64) => {}
        }
        if let Err(e) = out.write_all(&chunk).await {
            break Err(local(&e, &tmp, "write HLS segment"));
        }
        written += chunk.len() as u64;
    };
    if let Err(err) = res {
        let _ = fs::remove_file(&tmp).await;
        return Err(err);
    }
    out.flush()
        .await
        .map_err(|e| local(&e, &tmp, "flush HLS segment"))?;
    drop(out);
    fs::rename(&tmp, dest)
        .await
        .map_err(|e| local(&e, dest, "finalize HLS segment"))?;
    Ok(written)
}

async fn read_bounded_body(
    ctx: &Transfer<'_>,
    resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, Failure> {
    let mut out = Vec::new();
    let mut body = resp.bytes_stream();
    loop {
        let next = tokio::select! {
            () = ctx.cancel.cancelled() => return Err(Failure::Cancelled),
            chunk = tokio::time::timeout(ctx.idle_timeout, body.next()) => chunk,
        };
        match next {
            Err(_) => return Err(Failure::Timeout),
            Ok(None) => return Ok(out),
            Ok(Some(Err(e))) => return Err(classify(&e)),
            Ok(Some(Ok(c))) => {
                if out.len().saturating_add(c.len()) > max_bytes {
                    return Err(Failure::BadContent {
                        reason: "HLS playlist exceeds maximum allowed size.".to_owned(),
                    });
                }
                out.extend_from_slice(&c);
            }
        }
    }
}

async fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, bytes)
        .await
        .map_err(|e| local(&e, &tmp, "write HLS state"))?;
    fs::rename(&tmp, dest)
        .await
        .map_err(|e| local(&e, dest, "finalize HLS state"))
}

async fn is_non_empty_file(path: &Path) -> bool {
    fs::metadata(path)
        .await
        .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

async fn sum_existing_segments(staging_dir: &Path, prefix: &str, count: usize) -> u64 {
    let mut total = 0u64;
    for i in 0..count {
        if let Ok(meta) = fs::metadata(segment_path(staging_dir, prefix, i)).await {
            if meta.is_file() && meta.len() > 0 {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

async fn count_existing_segments(staging_dir: &Path, prefix: &str, count: usize) -> usize {
    let mut done = 0usize;
    for i in 0..count {
        if is_non_empty_file(&segment_path(staging_dir, prefix, i)).await {
            done += 1;
        }
    }
    done
}
