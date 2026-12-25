//! Bridge implementing [`flasharr_core::ports::subtitles::SubtitleProvider`] for
//! [`SubtitleAdapter`], [`OpenSubtitlesClient`], [`SubdlClient`], [`PodnapisiClient`],
//! and [`BazarrClient`].

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::PluginInstance,
    domain::CoreError,
    ports::subtitles::{
        SubtitleCandidate as PortCandidate, SubtitlePayload as PortPayload, SubtitleProvider,
        SubtitleQuery as PortQuery, SUBTITLE_PROVIDER_EXTENSION,
    },
};

use super::{
    bazarr::{self, BazarrClient},
    descriptors::{subtitle_adapter_from_instance, SubtitleAdapter},
    models::{
        SubtitleCandidate as ProviderCandidate, SubtitlePayload as ProviderPayload,
        SubtitleQuery as ProviderQuery,
    },
    opensubtitles::{self, OpenSubtitlesClient},
    podnapisi::{self, PodnapisiClient},
    subdl::{self, SubdlClient},
};

fn to_provider_query(query: &PortQuery) -> ProviderQuery {
    ProviderQuery {
        media: query.media.clone(),
        title: query.title.clone(),
        year: query.year,
        imdb_id: query.imdb_id.clone(),
        tmdb_id: query.tmdb_id,
        season: query.season,
        episode: query.episode,
        release_name: query.release_name.clone(),
        file_size_bytes: query.file_size_bytes,
        languages: query.languages.clone(),
        include_hearing_impaired: query.include_hearing_impaired,
    }
}

fn to_port_candidate(cand: ProviderCandidate) -> PortCandidate {
    PortCandidate {
        provider: cand.provider,
        download_id: cand.download_id,
        language: cand.language,
        release_name: cand.release_name,
        format: cand.format,
        hearing_impaired: cand.hearing_impaired,
        forced: cand.forced,
        download_count: cand.download_count,
        hash_matched: cand.hash_matched,
    }
}

fn to_port_payload(payload: ProviderPayload) -> PortPayload {
    PortPayload {
        format: payload.format,
        bytes: payload.bytes,
    }
}

#[async_trait]
impl SubtitleProvider for SubtitleAdapter {
    fn id(&self) -> &str {
        SubtitleAdapter::id(self)
    }

    async fn search(&self, query: &PortQuery) -> Result<Vec<PortCandidate>, CoreError> {
        let pq = to_provider_query(query);
        let rows = SubtitleAdapter::search(self, &pq).await?;
        Ok(rows.into_iter().map(to_port_candidate).collect())
    }

    async fn download(&self, download_id: &str) -> Result<PortPayload, CoreError> {
        SubtitleAdapter::download(self, download_id)
            .await
            .map(to_port_payload)
    }
}

#[async_trait]
impl SubtitleProvider for OpenSubtitlesClient {
    fn id(&self) -> &str {
        opensubtitles::PLUGIN
    }

    async fn search(&self, query: &PortQuery) -> Result<Vec<PortCandidate>, CoreError> {
        let pq = to_provider_query(query);
        let rows = OpenSubtitlesClient::search(self, &pq).await?;
        Ok(rows.into_iter().map(to_port_candidate).collect())
    }

    async fn download(&self, download_id: &str) -> Result<PortPayload, CoreError> {
        OpenSubtitlesClient::download(self, download_id)
            .await
            .map(to_port_payload)
    }
}

#[async_trait]
impl SubtitleProvider for SubdlClient {
    fn id(&self) -> &str {
        subdl::PLUGIN
    }

    async fn search(&self, query: &PortQuery) -> Result<Vec<PortCandidate>, CoreError> {
        let pq = to_provider_query(query);
        let rows = SubdlClient::search(self, &pq).await?;
        Ok(rows.into_iter().map(to_port_candidate).collect())
    }

    async fn download(&self, download_id: &str) -> Result<PortPayload, CoreError> {
        SubdlClient::download(self, download_id)
            .await
            .map(to_port_payload)
    }
}

#[async_trait]
impl SubtitleProvider for PodnapisiClient {
    fn id(&self) -> &str {
        podnapisi::PLUGIN
    }

    async fn search(&self, query: &PortQuery) -> Result<Vec<PortCandidate>, CoreError> {
        let pq = to_provider_query(query);
        let rows = PodnapisiClient::search(self, &pq).await?;
        Ok(rows.into_iter().map(to_port_candidate).collect())
    }

    async fn download(&self, download_id: &str) -> Result<PortPayload, CoreError> {
        PodnapisiClient::download(self, download_id)
            .await
            .map(to_port_payload)
    }
}

#[async_trait]
impl SubtitleProvider for BazarrClient {
    fn id(&self) -> &str {
        bazarr::PLUGIN
    }

    async fn search(&self, query: &PortQuery) -> Result<Vec<PortCandidate>, CoreError> {
        let pq = to_provider_query(query);
        let rows = BazarrClient::search(self, &pq).await?;
        Ok(rows.into_iter().map(to_port_candidate).collect())
    }

    async fn download(&self, download_id: &str) -> Result<PortPayload, CoreError> {
        BazarrClient::download(self, download_id)
            .await
            .map(to_port_payload)
    }
}

/// Extracts an `Arc<dyn SubtitleProvider>` from `instance.extensions["subtitle_provider"]`.
pub fn subtitle_provider_from_instance(
    instance: &PluginInstance,
) -> Option<Arc<dyn SubtitleProvider>> {
    if let Some(adapter) = subtitle_adapter_from_instance(instance) {
        return Some(adapter as Arc<dyn SubtitleProvider>);
    }
    let any_arc = instance.extensions.get(SUBTITLE_PROVIDER_EXTENSION)?;
    Arc::clone(any_arc)
        .downcast::<Arc<dyn SubtitleProvider>>()
        .ok()
        .map(|boxed| Arc::clone(&*boxed))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::collections::HashMap;

    use axum::{routing::get, Router};
    use flasharr_core::{
        app::{
            embedded_arr::{
                CatalogFile, CatalogMediaKind, CatalogMovie, EmbeddedCatalogStore,
                FakeEmbeddedCatalogStore,
            },
            plugins::InstanceConfig,
            subtitles::{EnsureSubtitlesOptions, SubtitleSatisfied, SubtitleService},
        },
        domain::{
            media_probe::{ContainerFormat, MediaProbeReport, SubtitleTrackInfo},
            time::Timestamp,
        },
        ports::{subtitles::testing_fakes::FakeSidecarWriter, LibraryKind},
        testing::{FakeClock, FakeFileOps},
    };
    use serde_json::{json, Map};

    use super::*;
    use crate::subtitles::podnapisi_descriptor;

    #[tokio::test]
    async fn subtitle_service_drives_podnapisi_adapter_via_subtitle_provider_port() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
            <results>
                <subtitle>
                    <pid>pod-en-1</pid>
                    <title>Inception</title>
                    <year>2010</year>
                    <release>Inception.2010.1080p.BluRay.x264-SPARKS</release>
                    <languageName>English</languageName>
                    <flags></flags>
                    <downloads>420</downloads>
                </subtitle>
            </results>"#;
        let srt = "1\n00:00:01,000 --> 00:00:03,000\nDream within a dream.\n";
        let app = Router::new()
            .route("/subtitles/search/old", get(move || async move { xml }))
            .route(
                "/subtitles/pod-en-1/download",
                get(move || async move { srt }),
            );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let mut settings = Map::new();
        settings.insert("url".to_owned(), json!(base_url));
        let inst = podnapisi_descriptor()
            .factory
            .build(&InstanceConfig {
                id: "pod-1".to_owned(),
                name: "Podnapisi".to_owned(),
                settings,
                secrets: HashMap::new(),
            })
            .unwrap();
        let provider = subtitle_provider_from_instance(&inst).unwrap();
        assert_eq!(provider.id(), "podnapisi");

        let catalog = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let rf = catalog
            .add_root_folder(LibraryKind::Radarr, "/movies", 1_000)
            .await
            .unwrap();
        let movie = catalog
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 27_205,
                    title: "Inception".to_owned(),
                    title_folded: "inception".to_owned(),
                    year: Some(2010),
                    status: "released".to_owned(),
                    minimum_availability: "released".to_owned(),
                    root_folder_id: rf.id,
                    folder_path: "/movies/Inception (2010)".to_owned(),
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogMovie::default()
                },
                1_000,
            )
            .await
            .unwrap();
        let probe = MediaProbeReport {
            container: ContainerFormat::Matroska,
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
            subtitle_tracks: vec![SubtitleTrackInfo {
                codec: "SRT".to_owned(),
                language: Some("vie".to_owned()),
                title: Some("Vietnamese".to_owned()),
                forced: false,
                hearing_impaired: false,
            }],
        };
        let swap = catalog
            .register_movie_file(
                movie.id,
                &CatalogFile {
                    kind: CatalogMediaKind::Movie,
                    relative_path: "Inception (2010).mkv".to_owned(),
                    absolute_path: "/movies/Inception (2010)/Inception (2010).mkv".to_owned(),
                    size_bytes: 2_000_000_000,
                    quality_name: "BluRay-1080p".to_owned(),
                    quality_score: 130,
                    probed_json: serde_json::to_string(&probe).unwrap(),
                    ..CatalogFile::default()
                },
                true,
                1_000,
            )
            .await
            .unwrap();

        let fs = Arc::new(FakeFileOps::new());
        fs.add_file(
            "/movies/Inception (2010)/Inception (2010).mkv",
            2_000_000_000,
        );
        let writer = Arc::new(FakeSidecarWriter::for_fake_fs(Arc::clone(&fs)));
        let clock = Arc::new(FakeClock::new(Timestamp(1_700_000_000_000)));

        let service = SubtitleService::new(catalog, fs, vec![provider], clock)
            .with_sidecar_writer(Arc::clone(&writer) as _);
        let report = service
            .ensure_subtitles_for_file(swap.stored.id, &EnsureSubtitlesOptions::default())
            .await
            .unwrap();

        assert_eq!(report.outcomes.len(), 2);
        assert!(matches!(
            &report.outcomes[0],
            SubtitleSatisfied::AlreadyEmbedded { language } if language == "vi"
        ));
        assert!(matches!(
            &report.outcomes[1],
            SubtitleSatisfied::Downloaded { language, provider, .. }
            if language == "en" && provider == "podnapisi"
        ));
    }
}
