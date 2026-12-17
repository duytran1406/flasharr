//! External watchlist fetcher ("Outside Lists": `TMDB`, `Trakt`, `MDBList` — ADR 0020 P0.5).
//!
//! Fetches public or API-backed watchlists through [`crate::common::net_guard::fetch_checked`]
//! (or direct HTTPS for `api.themoviedb.org` when a TMDB API key is supplied) and
//! normalizes entries into `(ExternalIds, title, year, MediaKind)` items ready for
//! `EmbeddedLibraryManager::add`.

use std::time::Duration;

use flasharr_core::{
    app::settings::OutsideListKind,
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
};
use reqwest::Url;
use serde_json::Value;

use crate::common::{
    http::{build_client, transport_error, HttpProfile, RedirectRule},
    net_guard::{fetch_checked, FetchPolicy},
};

const MAX_LIST_BYTES: u64 = 2 * 1024 * 1024;

/// Normalized title parsed from a TMDB, Trakt, or MDBList watchlist response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchlistCandidate {
    pub media: MediaRef,
}

/// Fetches an external watchlist and filters entries matching `expected_kind`.
pub async fn fetch_outside_list(
    kind: OutsideListKind,
    list_ref: &str,
    expected_kind: MediaKind,
    tmdb_api_key: Option<&str>,
    list_api_key: Option<&str>,
) -> Result<Vec<WatchlistCandidate>, CoreError> {
    let trimmed = list_ref.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid("Watchlist reference must not be empty."));
    }
    let bytes = match kind {
        OutsideListKind::TmdbList => fetch_tmdb_list_bytes(trimmed, tmdb_api_key).await?,
        OutsideListKind::TraktList => fetch_trakt_list_bytes(trimmed, list_api_key).await?,
        OutsideListKind::Mdblist => fetch_mdblist_bytes(trimmed, list_api_key).await?,
    };
    parse_watchlist_json(kind, &bytes, expected_kind)
}

fn is_tmdb_web_list_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && lower.contains("themoviedb.org/list/")
}

async fn fetch_tmdb_list_bytes(
    list_ref: &str,
    tmdb_api_key: Option<&str>,
) -> Result<Vec<u8>, CoreError> {
    if (list_ref.starts_with("http://") || list_ref.starts_with("https://"))
        && !is_tmdb_web_list_url(list_ref)
    {
        // Direct JSON URL (e.g. test server or public JSON export URL).
        let policy = FetchPolicy {
            max_bytes: MAX_LIST_BYTES,
            content_types: &[],
            allow_cross_origin: true,
            allow_private_origin: None,
            api_key: None,
        };
        return Ok(fetch_checked(list_ref, &policy).await?.bytes);
    }
    let api_key = tmdb_api_key
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .ok_or_else(|| {
            CoreError::unavailable(
                "TMDB list sync requires a configured TMDB API key in Settings -> Metadata Providers.",
            )
        })?;
    let list_id = extract_tmdb_list_id(list_ref)?;
    let client = build_client(&HttpProfile {
        name: "tmdb-list",
        timeout: Duration::from_secs(12),
        connect_timeout: Duration::from_secs(6),
        user_agent: "flasharr",
        redirects: RedirectRule::Never,
    })?;
    let mut url = Url::parse(&format!("https://api.themoviedb.org/3/list/{list_id}"))
        .map_err(|_| CoreError::invalid("Invalid TMDB list ID."))?;
    url.query_pairs_mut().append_pair("api_key", api_key);
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| transport_error("TMDB List", "fetch list", &e))?;
    if !resp.status().is_success() {
        return Err(CoreError::unavailable(format!(
            "TMDB list answered HTTP {}.",
            resp.status().as_u16()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| transport_error("TMDB List", "read list body", &e))?;
    Ok(bytes.to_vec())
}

async fn fetch_trakt_list_bytes(
    list_ref: &str,
    trakt_client_id: Option<&str>,
) -> Result<Vec<u8>, CoreError> {
    let url = normalize_trakt_url(list_ref)?;
    let clean_client_id = trakt_client_id.map(str::trim).filter(|c| !c.is_empty());
    if url
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("api.trakt.tv"))
        && clean_client_id.is_none()
    {
        return Err(CoreError::auth(
            "Trakt list sync requires a Trakt Client ID (create an app at trakt.tv/oauth/applications and enter its Client ID).",
        ));
    }
    if let Some(client_id) = clean_client_id {
        let client = build_client(&HttpProfile {
            name: "trakt-list",
            timeout: Duration::from_secs(12),
            connect_timeout: Duration::from_secs(6),
            user_agent: "flasharr",
            redirects: RedirectRule::Never,
        })?;
        let resp = client
            .get(url)
            .header("trakt-api-version", "2")
            .header("trakt-api-key", client_id)
            .send()
            .await
            .map_err(|e| transport_error("Trakt", "fetch list", &e))?;
        if !resp.status().is_success() {
            return Err(CoreError::unavailable(format!(
                "Trakt answered HTTP {}.",
                resp.status().as_u16()
            )));
        }
        return Ok(resp
            .bytes()
            .await
            .map_err(|e| transport_error("Trakt", "read body", &e))?
            .to_vec());
    }
    let policy = FetchPolicy {
        max_bytes: MAX_LIST_BYTES,
        content_types: &[],
        allow_cross_origin: true,
        allow_private_origin: None,
        api_key: None,
    };
    Ok(fetch_checked(url.as_str(), &policy).await?.bytes)
}

async fn fetch_mdblist_bytes(list_ref: &str, api_key: Option<&str>) -> Result<Vec<u8>, CoreError> {
    let base_url = if list_ref.starts_with("http://") || list_ref.starts_with("https://") {
        let trimmed = list_ref.trim_end_matches('/');
        if trimmed.contains("mdblist.com/lists/") && !trimmed.ends_with("/json") {
            format!("{trimmed}/json")
        } else {
            list_ref.to_owned()
        }
    } else {
        let clean = list_ref.trim_matches('/');
        format!("https://mdblist.com/lists/{clean}/json")
    };
    let mut parsed =
        Url::parse(&base_url).map_err(|_| CoreError::invalid("Invalid MDBList URL."))?;
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        let already_has_key = parsed
            .query_pairs()
            .any(|(k, _)| k.eq_ignore_ascii_case("apikey"));
        if !already_has_key {
            parsed.query_pairs_mut().append_pair("apikey", key);
        }
    }
    let policy = FetchPolicy {
        max_bytes: MAX_LIST_BYTES,
        content_types: &[],
        allow_cross_origin: true,
        allow_private_origin: None,
        api_key: None,
    };
    Ok(fetch_checked(parsed.as_str(), &policy).await?.bytes)
}

fn extract_tmdb_list_id(raw: &str) -> Result<String, CoreError> {
    let without_query = raw.split(['?', '#']).next().unwrap_or(raw);
    let id_part = without_query
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(without_query)
        .split('-')
        .next()
        .unwrap_or(without_query)
        .trim();
    if id_part.is_empty() || !id_part.chars().all(|c| c.is_ascii_digit()) {
        return Err(CoreError::invalid(
            "TMDB list reference must be a numeric list ID or themoviedb.org/list/<id> URL.",
        ));
    }
    Ok(id_part.to_owned())
}

fn normalize_trakt_url(raw: &str) -> Result<Url, CoreError> {
    if raw.starts_with("http://") || raw.starts_with("https://") {
        let parsed = Url::parse(raw).map_err(|_| CoreError::invalid("Invalid Trakt URL."))?;
        if parsed.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("trakt.tv") || h.eq_ignore_ascii_case("www.trakt.tv")
        }) {
            return normalize_trakt_path(parsed.path());
        }
        return Ok(parsed);
    }
    normalize_trakt_path(raw)
}

fn normalize_trakt_path(path: &str) -> Result<Url, CoreError> {
    let clean = path.split(['?', '#']).next().unwrap_or(path);
    let parts: Vec<&str> = clean
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let stripped = if parts.first().copied() == Some("users") {
        &parts[1..]
    } else {
        parts.as_slice()
    };
    let api_url = match stripped {
        [user, "watchlist"] => format!("https://api.trakt.tv/users/{user}/watchlist"),
        [user, "lists", slug, "items"] | [user, "lists", slug] | [user, slug] => {
            format!("https://api.trakt.tv/users/{user}/lists/{slug}/items")
        }
        _ => {
            return Err(CoreError::invalid(
                "Trakt reference must be 'user/watchlist', 'user/lists/slug', 'users/user/lists/slug', or a trakt.tv list URL.",
            ))
        }
    };
    Url::parse(&api_url).map_err(|_| CoreError::invalid("Invalid Trakt list path."))
}

/// Parses TMDB (`/3/list/{id}` `{ items: [...] }`), Trakt (`[{ movie: {...} }, { show: {...} }]`),
/// and MDBList (`[{ title, year, id/tmdb_id, imdb_id, tvdb_id, mediatype }]`) JSON payloads.
pub fn parse_watchlist_json(
    _kind: OutsideListKind,
    raw_bytes: &[u8],
    expected_kind: MediaKind,
) -> Result<Vec<WatchlistCandidate>, CoreError> {
    let doc: Value = serde_json::from_slice(raw_bytes)
        .map_err(|_| CoreError::invalid("Watchlist response was not valid JSON."))?;
    let entries: &[Value] = if let Some(arr) = doc.as_array() {
        arr
    } else if let Some(items) = doc.get("items").and_then(Value::as_array) {
        items
    } else if let Some(results) = doc.get("results").and_then(Value::as_array) {
        results
    } else {
        return Err(CoreError::invalid(
            "Watchlist JSON contained no items/results array.",
        ));
    };

    let mut out = Vec::new();
    for entry in entries {
        if let Some(cand) = extract_candidate(entry, expected_kind) {
            out.push(cand);
        }
    }
    Ok(out)
}

fn extract_candidate(entry: &Value, expected_kind: MediaKind) -> Option<WatchlistCandidate> {
    // 1) Trakt nested envelope: `{ "type": "movie", "movie": { "title", "year", "ids": { "tmdb", "imdb", "tvdb" } } }`
    if let Some(movie_obj) = entry.get("movie").filter(|v| v.is_object()) {
        if expected_kind != MediaKind::Movie {
            return None;
        }
        return parse_trakt_inner(movie_obj, MediaKind::Movie);
    }
    if let Some(show_obj) = entry.get("show").filter(|v| v.is_object()) {
        if expected_kind != MediaKind::Series {
            return None;
        }
        return parse_trakt_inner(show_obj, MediaKind::Series);
    }

    // 2) Flat TMDB / MDBList item:
    let detected_kind = entry
        .get("media_type")
        .or_else(|| entry.get("mediatype"))
        .and_then(Value::as_str)
        .map(|s| match s.to_ascii_lowercase().as_str() {
            "tv" | "show" | "series" => MediaKind::Series,
            _ => MediaKind::Movie,
        });
    if let Some(k) = detected_kind {
        if k != expected_kind {
            return None;
        }
    }

    let title = entry
        .get("title")
        .or_else(|| entry.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_owned();

    let year = entry
        .get("year")
        .and_then(Value::as_u64)
        .and_then(|y| u16::try_from(y).ok())
        .or_else(|| {
            entry
                .get("release_date")
                .or_else(|| entry.get("first_air_date"))
                .and_then(Value::as_str)
                .and_then(|d| d.get(..4))
                .and_then(|y| y.parse::<u16>().ok())
        });

    let tmdb = entry
        .get("tmdb_id")
        .or_else(|| entry.get("tmdbid"))
        .or_else(|| entry.get("id"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let tvdb = entry
        .get("tvdb_id")
        .or_else(|| entry.get("tvdbid"))
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let imdb = entry
        .get("imdb_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if tmdb.is_none() && tvdb.is_none() && imdb.is_none() {
        return None;
    }

    Some(WatchlistCandidate {
        media: MediaRef {
            kind: expected_kind,
            ids: ExternalIds { tmdb, tvdb, imdb },
            title,
            year,
        },
    })
}

fn parse_trakt_inner(inner: &Value, kind: MediaKind) -> Option<WatchlistCandidate> {
    let title = inner.get("title")?.as_str()?.trim().to_owned();
    if title.is_empty() {
        return None;
    }
    let year = inner
        .get("year")
        .and_then(Value::as_u64)
        .and_then(|y| u16::try_from(y).ok());
    let ids = inner.get("ids")?;
    let tmdb = ids
        .get("tmdb")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let tvdb = ids
        .get("tvdb")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok());
    let imdb = ids
        .get("imdb")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if tmdb.is_none() && tvdb.is_none() && imdb.is_none() {
        return None;
    }
    Some(WatchlistCandidate {
        media: MediaRef {
            kind,
            ids: ExternalIds { tmdb, tvdb, imdb },
            title,
            year,
        },
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn parses_tmdb_trakt_and_mdblist_payloads() {
        let tmdb_json = br#"{
            "items": [
                { "id": 693134, "media_type": "movie", "title": "Dune: Part Two", "release_date": "2024-02-27" },
                { "id": 95396, "media_type": "tv", "name": "Severance", "first_air_date": "2022-02-17" }
            ]
        }"#;
        let movies =
            parse_watchlist_json(OutsideListKind::TmdbList, tmdb_json, MediaKind::Movie).unwrap();
        assert_eq!(movies.len(), 1);
        assert_eq!(movies[0].media.ids.tmdb, Some(693134));
        assert_eq!(movies[0].media.year, Some(2024));

        let trakt_json = br#"[
            { "type": "show", "show": { "title": "Severance", "year": 2022, "ids": { "tmdb": 95396, "tvdb": 371980, "imdb": "tt11280740" } } }
        ]"#;
        let shows = parse_watchlist_json(OutsideListKind::TraktList, trakt_json, MediaKind::Series)
            .unwrap();
        assert_eq!(shows.len(), 1);
        assert_eq!(shows[0].media.ids.tvdb, Some(371980));

        let mdblist_json = br#"[
            { "title": "Inception", "year": 2010, "mediatype": "movie", "tmdbid": 27205, "imdb_id": "tt1375666" }
        ]"#;
        let mdb =
            parse_watchlist_json(OutsideListKind::Mdblist, mdblist_json, MediaKind::Movie).unwrap();
        assert_eq!(mdb.len(), 1);
        assert_eq!(mdb[0].media.ids.tmdb, Some(27205));
    }

    #[test]
    fn normalizes_trakt_and_tmdb_web_urls_and_user_paths() {
        assert_eq!(
            extract_tmdb_list_id("https://www.themoviedb.org/list/8291401-sci-fi?language=en-US")
                .unwrap(),
            "8291401"
        );
        assert!(is_tmdb_web_list_url(
            "https://www.themoviedb.org/list/8291401-sci-fi"
        ));
        assert!(!is_tmdb_web_list_url("http://127.0.0.1:8080/mock.json"));

        assert_eq!(
            normalize_trakt_url("users/demo/lists/cyberpunk")
                .unwrap()
                .as_str(),
            "https://api.trakt.tv/users/demo/lists/cyberpunk/items"
        );
        assert_eq!(
            normalize_trakt_url("https://trakt.tv/users/alice/lists/sci-fi?sort=rank,asc")
                .unwrap()
                .as_str(),
            "https://api.trakt.tv/users/alice/lists/sci-fi/items"
        );
        assert_eq!(
            normalize_trakt_url("https://www.trakt.tv/users/alice/watchlist")
                .unwrap()
                .as_str(),
            "https://api.trakt.tv/users/alice/watchlist"
        );
    }
}
