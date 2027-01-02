//! Parallel, resumable HLS (`.m3u8`) downloader with lossless `ffmpeg` MKV remux.

pub mod download;
pub mod playlist;
pub mod remux;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use tokio::fs;

use crate::{
    job::FileTarget,
    resume::{self, local},
    retry::Failure,
    transfer::Transfer,
};

use self::{
    download::{download_track, fetch_playlist, prepare_staging, StagingState},
    playlist::{MediaPlaylist, Playlist},
    remux::{remux_to_mkv, write_local_playlist},
};

/// Directory holding temporary downloaded HLS segments for `path`.
pub fn staging_dir_for(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".hls_parts");
    path.with_file_name(name)
}

/// Downloads an HLS VOD stream into `<file>.hls_parts/`, remuxes losslessly to
/// `<file>.part` (Matroska), validates via [`resume::finalize`], and cleans up
/// the staging directory on success.
pub async fn attempt(ctx: &Transfer<'_>, file: &Arc<FileTarget>) -> Result<(), Failure> {
    if resume::already_complete(file, None).await? {
        return Ok(());
    }
    if let Some(parent) = file.path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| local(&e, &file.path, "create the folder"))?;
    }

    let link = file.link();
    let origin_url = link.url.expose().to_owned();
    let (video_media, audio_media) =
        resolve_playlists(ctx, &origin_url, &origin_url, &link.headers).await?;

    let staging_dir = staging_dir_for(&file.path);
    let audio_count = audio_media.as_ref().map_or(0, |a| a.segments.len());
    let state = StagingState {
        segment_count: video_media.segments.len(),
        audio_segment_count: audio_count,
        has_map: !video_media.maps.is_empty(),
    };
    prepare_staging(&staging_dir, &state).await?;

    let total_all = video_media.segments.len().saturating_add(audio_count);
    download_track(ctx, file, &staging_dir, "seg", &video_media, total_all).await?;
    write_local_playlist(&staging_dir, "playlist.m3u8", "seg", &video_media).await?;

    let audio_playlist = if let Some(ref audio) = audio_media {
        download_track(ctx, file, &staging_dir, "aud", audio, total_all).await?;
        write_local_playlist(&staging_dir, "audio_playlist.m3u8", "aud", audio).await?;
        Some("audio_playlist.m3u8")
    } else {
        None
    };

    let part_path = file.part_path();
    let size = remux_to_mkv(
        &staging_dir,
        "playlist.m3u8",
        audio_playlist,
        &part_path,
        ctx.cancel,
    )
    .await?;
    resume::finalize(file, size).await?;
    let _ = fs::remove_dir_all(&staging_dir).await;
    Ok(())
}

async fn resolve_playlists(
    ctx: &Transfer<'_>,
    url: &str,
    origin_url: &str,
    headers: &[flasharr_core::domain::locator::StreamHeader],
) -> Result<(MediaPlaylist, Option<MediaPlaylist>), Failure> {
    let (final_url, body) = fetch_playlist(ctx, url, origin_url, headers).await?;
    match playlist::parse(&body, &final_url)? {
        Playlist::Media(media) => Ok((media, None)),
        Playlist::Master(master) => {
            let (variant, audio_opt) = master.pick_best().ok_or_else(|| Failure::BadContent {
                reason: "HLS master playlist has no selectable variant.".to_owned(),
            })?;
            let (v_url, v_body) = fetch_playlist(ctx, &variant.uri, origin_url, headers).await?;
            let video = match playlist::parse(&v_body, &v_url)? {
                Playlist::Media(m) => m,
                Playlist::Master(_) => {
                    return Err(Failure::BadContent {
                        reason: "Nested HLS master playlists are not supported.".to_owned(),
                    });
                }
            };
            let audio = match audio_opt {
                Some(a) => {
                    let (a_url, a_body) = fetch_playlist(ctx, &a.uri, origin_url, headers).await?;
                    match playlist::parse(&a_body, &a_url)? {
                        Playlist::Media(m) => Some(m),
                        Playlist::Master(_) => None,
                    }
                }
                None => None,
            };
            Ok((video, audio))
        }
    }
}
