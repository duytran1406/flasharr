//! SABnzbd add handlers (emulation.md E48-E54, plus addurl).

use axum::extract::{Multipart, State};
use axum::http::StatusCode;
use axum::Json;
use flasharr_core::app::acquisition::{CreateOutcome, NewAcquisition};
use flasharr_core::domain::acquisition::Origin;
use flasharr_core::domain::locator::{Locator, SensitiveUrl, TorrentSource};
use flasharr_core::domain::CoreError;
use serde_json::json;
use tracing::warn;

use crate::emulation::newznab::nzb::{FakeNzb, NzbSource};
use crate::http::state::AppState;

use super::params::SabParams;

/// addfile mode: decodes the fake NZB and creates an acquisition (E48-E52).
///
/// The fake NZB (E42-E44) carries the Fshare URL or torrent hash plus media ids.
/// Decoding uses the same `FakeNzb::decode` the download endpoint encodes with,
/// so the round trip is lossless.
pub async fn add_file(
    state: State<AppState>,
    params: SabParams,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<serde_json::Value>)> {
    let nzb_content = match read_nzb(&mut multipart).await {
        Ok(content) => content,
        Err(e) => {
            warn!("addfile: failed to read NZB: {e}");
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({"status": false, "error": "addfile requires multipart data"})),
            ));
        }
    };

    let nzb = FakeNzb::decode(&nzb_content).ok_or_else(|| {
        warn!("addfile: fake NZB decode failed");
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"status": false, "error": "invalid NZB"})),
        )
    })?;

    let origin = determine_origin(&nzb, &params);
    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": false, "error": "acquisitions unavailable"})),
        )
    })?;

    let locator = locator_from_nzb(&nzb).ok_or_else(|| {
        warn!("addfile: NZB has no usable locator");
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"status": false, "error": "invalid NZB"})),
        )
    })?;

    let request = NewAcquisition {
        locator,
        origin,
        title: nzb.title.clone().or(params.nzbname.clone()),
        media: media_from_nzb(&nzb),
        target: target_from_nzb(&nzb),
        cache_hint: None,
    };

    match service.create(request).await {
        Ok(CreateOutcome::Created(acq)) => Ok((
            StatusCode::OK,
            Json(json!({"status": true, "nzo_ids": [acq.id.as_str()]})),
        )),
        Ok(CreateOutcome::Duplicate(dup)) => Ok((
            StatusCode::OK,
            Json(json!({"status": true, "nzo_ids": [dup.id.as_str()]})),
        )),
        Err(e) => {
            warn!("addfile acquisition failed: {e}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"status": false, "error": e.message()})),
            ))
        }
    }
}

/// addurl mode: queues a URL (E54).
pub async fn add_url(
    state: State<AppState>,
    params: SabParams,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, Json<serde_json::Value>)> {
    let url = params.name.as_deref().unwrap_or("");
    if url.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"status": false, "error": "name (URL) required"})),
        ));
    }

    // E54 fix: category starting with "tv" is rejected
    if let Some(cat) = &params.cat {
        if cat.to_lowercase().starts_with("tv") {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({"status": false, "error": "tv category not allowed for addurl"})),
            ));
        }
    }

    // E54 fix: validate that the URL is an Fshare URL (the spec says unvalidated is a bug)
    // For now, just check it's not a fake-NZB link
    if url.contains("/newznab/") || url.contains("/download") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"status": false, "error": "invalid URL"})),
        ));
    }

    let service = state.acquisitions().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": false, "error": "acquisitions unavailable"})),
        )
    })?;

    let locator = service.locator_for_url(url).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"status": false, "error": "unsupported link"})),
        )
    })?;

    let request = NewAcquisition {
        locator,
        origin: Origin::Radarr,
        title: params.nzbname.clone(),
        media: None,
        target: None,
        cache_hint: None,
    };

    match service.create(request).await {
        Ok(CreateOutcome::Created(acq)) => Ok((
            StatusCode::OK,
            Json(json!({"status": true, "nzo_ids": [acq.id.as_str()]})),
        )),
        Ok(CreateOutcome::Duplicate(dup)) => Ok((
            StatusCode::OK,
            Json(json!({"status": true, "nzo_ids": [dup.id.as_str()]})),
        )),
        Err(e) => {
            warn!("addurl failed: {e}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"status": false, "error": e.message()})),
            ))
        }
    }
}

// ---- Helpers ----

async fn read_nzb(multipart: &mut Multipart) -> Result<String, CoreError> {
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| CoreError::invalid(format!("multipart read error: {e}")))?
    {
        let name = field.name().unwrap_or("");
        if name == "name" || name == "nzbfile" {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| CoreError::invalid(format!("field read error: {e}")))?;
            return String::from_utf8(bytes.to_vec())
                .map_err(|_| CoreError::invalid("NZB is not UTF-8"));
        }
    }
    Err(CoreError::invalid("no nzbfile or name field"))
}

/// Builds a `Locator` from the decoded NZB (E51).
fn locator_from_nzb(nzb: &FakeNzb) -> Option<Locator> {
    match &nzb.source {
        NzbSource::Fshare(url) => Some(Locator::HostedFile {
            url: SensitiveUrl::new(url),
        }),
        NzbSource::Torrent(hash) => {
            let dn = nzb.title.as_deref().unwrap_or("");
            let mut uri = format!(
                "magnet:?xt=urn:btih:{hash}&dn={}",
                crate::emulation::newznab::search::url_encode(dn)
            );
            // B-EMU-20: the trackers the indexer search carried, so the
            // download client gets the candidate's own trackers, not none.
            for tracker in &nzb.trackers {
                uri.push_str("&tr=");
                uri.push_str(&crate::emulation::newznab::search::url_encode(tracker));
            }
            Some(Locator::Torrent {
                info_hash: Some(flasharr_core::domain::info_hash::InfoHash::parse(hash).ok()?),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(uri),
                },
            })
        }
    }
}

/// Builds a `MediaRef` from the NZB's ids and title (E49-E50).
fn media_from_nzb(nzb: &FakeNzb) -> Option<flasharr_core::domain::media::MediaRef> {
    use flasharr_core::domain::media::{ExternalIds, MediaKind, MediaRef};
    let tmdb: Option<u32> = nzb.tmdb_id.as_deref().and_then(|s| s.parse().ok());
    let tvdb: Option<u32> = nzb.tvdb_id.as_deref().and_then(|s| s.parse().ok());
    if tmdb.is_none() && tvdb.is_none() {
        return None;
    }
    let kind = if nzb.season.is_some()
        || nzb
            .media_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("tv"))
    {
        MediaKind::Series
    } else {
        MediaKind::Movie
    };
    Some(MediaRef {
        kind,
        ids: ExternalIds {
            tmdb,
            tvdb,
            imdb: None,
        },
        title: nzb.title.clone().unwrap_or_default(),
        year: None,
    })
}

/// Builds a `Target` from the NZB's season/episode (E49).
fn target_from_nzb(nzb: &FakeNzb) -> Option<flasharr_core::domain::media::Target> {
    use flasharr_core::domain::media::Target;
    match (nzb.season, nzb.episode) {
        (Some(season), Some(episode)) => Some(Target::Episode { season, episode }),
        (Some(season), None) => Some(Target::Season { season }),
        (None, None)
            if nzb
                .media_type
                .as_deref()
                .is_none_or(|kind| kind.eq_ignore_ascii_case("movie")) =>
        {
            Some(Target::Movie)
        }
        _ => None,
    }
}

/// Origin: TV content = Sonarr, movies = Radarr (E49/E51).
fn determine_origin(nzb: &FakeNzb, params: &SabParams) -> Origin {
    let media_type = nzb
        .media_type
        .as_deref()
        .or(params.cat.as_deref())
        .unwrap_or("");
    if media_type.eq_ignore_ascii_case("tv") || nzb.season.is_some() {
        Origin::Sonarr
    } else {
        Origin::Radarr
    }
}
