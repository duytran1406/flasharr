//! [`SearchSource`] for one TorBox account's existing cloud torrents
//! (`GET /v1/api/torrents/mylist`).
//!
//! Matches torrents already present in the user's TorBox library (including
//! season packs and movies with verified inner file manifests) so Smart Search
//! surfaces them immediately with full episode coverage, just like DebridUI.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::{ProviderId, SourceId},
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        media::Target,
        release::{
            analyze_pack_files, episode_candidate_valid, movie_candidate_valid,
            season_candidate_valid, smart_parse, title_match::calculate_unified_similarity,
            CacheState,
        },
        CoreError,
    },
    ports::{RawCandidate, SearchCaps, SearchQuery, SearchSource},
};

use super::client::TorBoxClient;

/// Searches one TorBox account's `mylist` for matching cached/downloaded batches.
pub struct TorBoxSearchSource {
    source_id: SourceId,
    provider_id: ProviderId,
    label: String,
    client: Arc<TorBoxClient>,
}

impl TorBoxSearchSource {
    pub fn new(
        source_id: SourceId,
        provider_id: ProviderId,
        label: String,
        client: Arc<TorBoxClient>,
    ) -> Self {
        Self {
            source_id,
            provider_id,
            label,
            client,
        }
    }
}

fn title_matches_query(query: &SearchQuery, candidate_name: &str) -> bool {
    calculate_unified_similarity(&query.media.title, candidate_name, &query.aliases).is_valid
}

#[async_trait]
impl SearchSource for TorBoxSearchSource {
    fn id(&self) -> SourceId {
        self.source_id.clone()
    }

    fn label(&self) -> String {
        self.label.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: true,
            season_packs: true,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        let reg = crate::common::circuit_breaker::ProviderTelemetryRegistry::global();
        if reg.is_provider_cooling("torbox") {
            return Err(CoreError::unavailable(
                "TorBox: temporarily cooling down after repeated errors",
            ));
        }
        let started = std::time::Instant::now();
        let torrents = match self.client.list_torrents().await {
            Ok(val) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                reg.record_provider_outcome("torbox", ms, val.len().max(1), None, false, false);
                val
            }
            Err(err) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let msg = err.message();
                let status = if msg.contains("429") {
                    Some(429)
                } else if msg.contains("401") {
                    Some(401)
                } else if msg.contains("403") {
                    Some(403)
                } else {
                    None
                };
                let is_to = msg.contains("timed out");
                reg.record_provider_outcome(
                    "torbox",
                    ms,
                    0,
                    status,
                    is_to,
                    status.is_none() && !is_to,
                );
                return Err(err);
            }
        };
        let mut results = Vec::new();
        for torrent in torrents {
            if torrent.terminal_error().is_some() {
                continue;
            }
            let Ok(info_hash) = InfoHash::parse(&torrent.hash) else {
                continue;
            };
            let name = torrent.name.trim();
            if name.is_empty() {
                continue;
            }
            let raw_files: Vec<(Option<u64>, String, Option<String>, u64)> = torrent
                .files
                .iter()
                .map(|f| (Some(f.id), f.name.clone(), f.short_name.clone(), f.size))
                .collect();
            let files = analyze_pack_files(name, &raw_files);

            let matches = match query.target {
                Target::Movie => {
                    let file_year = smart_parse(name).year;
                    let target_year = query.media.year.map(u32::from).or(file_year);
                    movie_candidate_valid(
                        &query.media.title,
                        name,
                        file_year,
                        target_year,
                        &query.aliases,
                    )
                }
                Target::Season { season } => {
                    season_candidate_valid(&query.media.title, name, season, &query.aliases)
                        || (title_matches_query(query, name)
                            && files.iter().any(|f| f.season == Some(season)))
                }
                Target::Episode { season, episode } => episode_candidate_valid(
                    &query.media.title,
                    name,
                    season,
                    episode,
                    &query.aliases,
                ),
            };
            if !matches {
                continue;
            }

            let file_sum: u64 = torrent.files.iter().map(|f| f.size).sum();
            let size_bytes = (torrent.size > 0)
                .then_some(torrent.size)
                .or_else(|| (file_sum > 0).then_some(file_sum));
            let cache_hint =
                (torrent.is_ready() || torrent.download_present).then(|| CacheState::Cached {
                    provider: self.provider_id.clone(),
                });
            let magnet = format!("magnet:?xt=urn:btih:{info_hash}");
            results.push(RawCandidate {
                name: name.to_owned(),
                file_name: None,
                size_bytes,
                locator: Locator::Torrent {
                    info_hash: Some(info_hash.clone()),
                    source: TorrentSource::Magnet {
                        uri: SensitiveUrl::new(magnet),
                    },
                },
                info_hash: Some(info_hash),
                seeders: None,
                origin_label: Some(self.label.clone()),
                cache_hint,
                files,
            });
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, response::IntoResponse, routing::get, Router};
    use flasharr_core::{
        domain::media::{ExternalIds, MediaKind, MediaRef},
        ports::Secret,
    };
    use tokio::net::TcpListener;

    async fn serve(router: Router) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        base
    }

    #[tokio::test]
    async fn mylist_returns_spidey_season_packs_with_verified_inner_files() {
        let payload = serde_json::json!({
            "success": true,
            "data": [
                {
                    "id": 1001,
                    "hash": "2a614c42af1a7809cc73a60c1e267a75b3bd671c",
                    "name": "Marvels Spidey And His Amazing Friends S01 1080p HULU WEBRip DDP5 1 x264-LAZY",
                    "size": 25512000000u64,
                    "download_state": "cached",
                    "download_finished": true,
                    "download_present": true,
                    "files": [
                        {
                            "id": 0,
                            "name": "Marvels.Spidey.S01/Marvels.Spidey.S01E01.1080p.mkv",
                            "short_name": "Marvels.Spidey.S01E01.1080p.mkv",
                            "size": 950000000u64
                        },
                        {
                            "id": 1,
                            "name": "Marvels.Spidey.S01/Marvels.Spidey.S01E02.1080p.mkv",
                            "short_name": "Marvels.Spidey.S01E02.1080p.mkv",
                            "size": 920000000u64
                        },
                        {
                            "id": 2,
                            "name": "Marvels.Spidey.S01/sample.mkv",
                            "size": 5000000u64
                        }
                    ]
                },
                {
                    "id": 1002,
                    "hash": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "name": "Marvels Spidey And His Amazing Friends S02 720p HULU WEBRip DDP5 1 x264-LAZY",
                    "size": 12000000000u64,
                    "download_state": "cached",
                    "download_finished": true,
                    "download_present": true,
                    "files": [
                        {
                            "id": 0,
                            "name": "Marvels.Spidey.S02/Marvels.Spidey.S02E01.720p.mkv",
                            "short_name": "Marvels.Spidey.S02E01.720p.mkv",
                            "size": 450000000u64
                        }
                    ]
                }
            ]
        });
        let router =
            Router::new().route(
                "/torrents/mylist",
                get(move || {
                    let body = payload.to_string();
                    async move {
                        ([("content-type", "application/json")], Body::from(body)).into_response()
                    }
                }),
            );
        let base = serve(router).await;
        let client = Arc::new(TorBoxClient::with_base(&base, Secret::new("KEYTEST")).unwrap());
        let source = TorBoxSearchSource::new(
            SourceId::new("torbox-1").unwrap(),
            ProviderId::new("torbox-1").unwrap(),
            "TorBox".to_owned(),
            client,
        );
        let query = SearchQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: Some(127635),
                    tvdb: Some(404491),
                    imdb: None,
                },
                title: "Spidey and His Amazing Friends".to_owned(),
                year: Some(2021),
            },
            target: Target::Season { season: 1 },
            aliases: vec!["Marvel's Spidey and His Amazing Friends".to_owned()],
        };
        let found = source.search(&query).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].info_hash.as_ref().unwrap().to_string(),
            "2a614c42af1a7809cc73a60c1e267a75b3bd671c"
        );
        assert_eq!(found[0].files.len(), 2, "sample.mkv must be filtered out");
        assert_eq!(found[0].files[0].file_id, Some(0));
        assert_eq!(found[0].files[0].season, Some(1));
        assert_eq!(found[0].files[0].episodes, vec![1]);
        assert_eq!(found[0].files[1].episodes, vec![2]);
        assert!(matches!(
            found[0].cache_hint,
            Some(CacheState::Cached { .. })
        ));
    }
}
