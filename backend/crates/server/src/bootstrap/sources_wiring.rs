//! Adapters wiring [`SourceLookupService`] to Flasharr's embedded library and MediaProbe.

use std::{path::Path, sync::Arc};

use async_trait::async_trait;
use flasharr_core::{
    app::sources::{EgressInfoProvider, LocalSourceProvider},
    domain::{
        media::MediaKind,
        media_probe::probe_path,
        source_contract::{
            IpAffinity, LocalSubtitleRef, SourceDescriptor, SourceLookupQuery, SourceTier,
        },
    },
};
use flasharr_providers::common::http::{egress_tag, EgressRoute};
use flasharr_store::SqliteEmbeddedLibraryRepo;

/// Reports Flasharr's current non-sensitive direct egress tag.
pub struct EnvEgressInfo;

impl EgressInfoProvider for EnvEgressInfo {
    fn egress_tag(&self) -> String {
        egress_tag(&EgressRoute::Direct)
    }
}

/// Reads verified local media files from [`SqliteEmbeddedLibraryRepo`] and runs
/// pure-Rust [`probe_path`] on a blocking thread when files exist on disk.
pub struct EmbeddedLocalSourceProvider {
    repo: Arc<SqliteEmbeddedLibraryRepo>,
}

impl EmbeddedLocalSourceProvider {
    pub fn new(repo: Arc<SqliteEmbeddedLibraryRepo>) -> Self {
        Self { repo }
    }
}

#[async_trait]
impl LocalSourceProvider for EmbeddedLocalSourceProvider {
    async fn find_local(&self, query: &SourceLookupQuery) -> Vec<SourceDescriptor> {
        match query.kind {
            MediaKind::Movie => self.find_local_movie(query).await,
            MediaKind::Series => self.find_local_episode(query).await,
        }
    }
}

impl EmbeddedLocalSourceProvider {
    async fn find_local_movie(&self, query: &SourceLookupQuery) -> Vec<SourceDescriptor> {
        let Some(tmdb_id) = query.tmdb_id else {
            return Vec::new();
        };
        let Ok(Some(movie)) = self.repo.movie_by_tmdb_id(tmdb_id).await else {
            return Vec::new();
        };
        let Ok(files) = self.repo.files_for_movie(movie.id).await else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for file in files {
            let desc = build_local_descriptor(
                format!("local-movie-{}", file.id),
                movie.title.clone(),
                file.absolute_path,
                None,
            )
            .await;
            out.push(desc);
        }
        out
    }

    async fn find_local_episode(&self, query: &SourceLookupQuery) -> Vec<SourceDescriptor> {
        let (Some(season), Some(episode)) = (query.season, query.episode) else {
            return Vec::new();
        };
        let Ok(Some(series)) = self
            .repo
            .series_by_tvdb_or_tmdb(query.tvdb_id, query.tmdb_id)
            .await
        else {
            return Vec::new();
        };
        let Ok(episodes) = self.repo.episodes_for_series(series.id).await else {
            return Vec::new();
        };
        let Some(ep) = episodes
            .into_iter()
            .find(|e| e.season_number == season && e.episode_number == episode)
        else {
            return Vec::new();
        };
        let Some(file_path) = ep.file_path else {
            return Vec::new();
        };
        let title = format!("{} S{:02}E{:02}", series.title, season, episode);
        let desc =
            build_local_descriptor(format!("local-ep-{}", ep.id), title, file_path, None).await;
        vec![desc]
    }
}

async fn build_local_descriptor(
    id: String,
    title: String,
    file_path: String,
    subtitles: Option<Vec<LocalSubtitleRef>>,
) -> SourceDescriptor {
    let path_clone = file_path.clone();
    let (size_bytes, probe) = tokio::task::spawn_blocking(move || {
        let p = Path::new(&path_clone);
        let size = std::fs::metadata(p).ok().map(|m| m.len());
        let probed = if p.is_file() {
            probe_path(p).ok()
        } else {
            None
        };
        (size, probed)
    })
    .await
    .unwrap_or((None, None));

    let file_name = Path::new(&file_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let (resolution, codec, hdr, audio_languages) = match probe.as_ref() {
        Some(rep) => {
            let v = rep.video_tracks.first();
            let res = v.map(|t| format!("{}p", t.height));
            let c = v.map(|t| t.codec.clone());
            let h = v.and_then(|t| t.hdr_hint.clone());
            let langs: Vec<String> = rep
                .audio_tracks
                .iter()
                .filter_map(|a| a.language.clone())
                .collect();
            (res, c, h, langs)
        }
        None => (None, None, None, Vec::new()),
    };

    SourceDescriptor {
        id,
        tier: SourceTier::Local,
        provider: "library".to_owned(),
        title,
        file_name,
        size_bytes,
        resolution,
        codec,
        hdr,
        audio_languages,
        is_hls: false,
        is_dash: false,
        ip_affinity: IpAffinity::None,
        ip_bound: false,
        local_path: Some(file_path),
        media_probe: probe,
        subtitles: subtitles.unwrap_or_default(),
        materialize_id: None,
        score: 10_000,
    }
}
