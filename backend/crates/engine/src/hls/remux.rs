//! Lossless local `ffmpeg -c copy` remux of downloaded HLS segments to MKV.

use std::{fmt::Write as _, io, path::Path};

use tokio::{fs, process::Command};
use tokio_util::sync::CancellationToken;

use crate::{resume::local, retry::Failure};

use super::playlist::MediaPlaylist;

/// Rewrites a local `m3u8` referencing only local relative filenames inside
/// `staging_dir` so `ffmpeg` never touches the network during remux.
pub async fn write_local_playlist(
    staging_dir: &Path,
    playlist_name: &str,
    prefix: &str,
    media: &MediaPlaylist,
) -> Result<(), Failure> {
    let mut out = String::new();
    let _ = writeln!(out, "#EXTM3U");
    let _ = writeln!(out, "#EXT-X-VERSION:6");
    let _ = writeln!(out, "#EXT-X-TARGETDURATION:{}", media.target_duration);
    let _ = writeln!(out, "#EXT-X-MEDIA-SEQUENCE:{}", media.media_sequence);
    let _ = writeln!(out, "#EXT-X-PLAYLIST-TYPE:VOD");

    let mut active_map: Option<usize> = None;
    let mut active_key: Option<usize> = None;
    for seg in &media.segments {
        if seg.discontinuity {
            let _ = writeln!(out, "#EXT-X-DISCONTINUITY");
        }
        if seg.map_index != active_map {
            if let Some(m) = seg.map_index {
                let _ = writeln!(out, "#EXT-X-MAP:URI=\"{prefix}_init_{m}.bin\"");
            }
            active_map = seg.map_index;
        }
        if seg.key_index != active_key {
            match seg.key_index {
                Some(k) => {
                    let iv_part = media
                        .keys
                        .get(k)
                        .and_then(|key| key.iv.as_deref())
                        .map(|iv| format!(",IV={iv}"))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "#EXT-X-KEY:METHOD=AES-128,URI=\"{prefix}_key_{k}.bin\"{iv_part}"
                    );
                }
                None => {
                    let _ = writeln!(out, "#EXT-X-KEY:METHOD=NONE");
                }
            }
            active_key = seg.key_index;
        }
        let _ = writeln!(out, "#EXTINF:{:.3},", seg.duration);
        let _ = writeln!(out, "{prefix}_{:06}.bin", seg.index);
    }
    let _ = writeln!(out, "#EXT-X-ENDLIST");

    let path = staging_dir.join(playlist_name);
    fs::write(&path, out.as_bytes())
        .await
        .map_err(|e| local(&e, &path, "write local HLS playlist"))
}

/// Runs `ffmpeg -c copy` inside `staging_dir` to produce `part_path` (Matroska).
pub async fn remux_to_mkv(
    staging_dir: &Path,
    video_playlist: &str,
    audio_playlist: Option<&str>,
    part_path: &Path,
    cancel: &CancellationToken,
) -> Result<u64, Failure> {
    let abs_out = if part_path.is_absolute() {
        part_path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| local(&e, part_path, "resolve HLS output path"))?
            .join(part_path)
    };
    let mut cmd = Command::new("ffmpeg");
    cmd.current_dir(staging_dir)
        .kill_on_drop(true)
        .arg("-y")
        .arg("-nostdin")
        .arg("-loglevel")
        .arg("error")
        .arg("-protocol_whitelist")
        .arg("file,crypto")
        .arg("-allowed_extensions")
        .arg("ALL")
        .arg("-i")
        .arg(video_playlist);
    if let Some(audio) = audio_playlist {
        cmd.arg("-protocol_whitelist")
            .arg("file,crypto")
            .arg("-allowed_extensions")
            .arg("ALL")
            .arg("-i")
            .arg(audio)
            .arg("-map")
            .arg("0:v:0?")
            .arg("-map")
            .arg("1:a:0?");
    }
    cmd.arg("-c")
        .arg("copy")
        .arg("-f")
        .arg("matroska")
        .arg(&abs_out);

    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            Failure::BadContent {
                reason: "ffmpeg is required to remux HLS streams but was not found on PATH."
                    .to_owned(),
            }
        } else {
            local(&e, &abs_out, "spawn ffmpeg remux")
        }
    })?;

    let status = tokio::select! {
        () = cancel.cancelled() => {
            let _ = child.kill().await;
            return Err(Failure::Cancelled);
        }
        res = child.wait() => res.map_err(|e| local(&e, &abs_out, "wait for ffmpeg remux"))?,
    };
    if !status.success() {
        return Err(Failure::BadContent {
            reason: format!("ffmpeg failed to remux HLS stream (exit {status})."),
        });
    }
    let meta = fs::metadata(&abs_out)
        .await
        .map_err(|e| local(&e, &abs_out, "read remuxed MKV"))?;
    Ok(meta.len())
}
