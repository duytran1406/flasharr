//! Bazarr-lite subtitle orchestration service, embedded-track / sidecar detector,
//! and UTF-8 BOM/encoding normalizer (`KR3.3`, `ADR-0020`).

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    app::embedded_arr::{
        importer::parse_episode_numbers, CatalogEpisode, CatalogFile, CatalogMediaKind,
        EmbeddedCatalogStore,
    },
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        media_probe::{self, MediaProbeReport},
        CoreError,
    },
    ports::{
        subtitles::{
            normalize_subtitle_format, normalize_subtitle_lang, normalize_subtitle_languages,
            CatalogSubtitleRecord, InMemorySubtitleCatalogStore, SidecarWriter,
            StagingSidecarWriter, SubtitleCandidate, SubtitleCatalogStore, SubtitleLang,
            SubtitlePayload, SubtitleProvider, SubtitleQuery,
        },
        Clock, FileOps,
    },
};

use super::scorer::{rank_candidates, score_candidate, ScoredSubtitleCandidate};

/// Maximum accepted decompressed subtitle text size (`10 MiB`).
pub const MAX_SUBTITLE_BYTES: usize = 10 * 1024 * 1024;

/// Maximum ranked candidates tried per language when an upstream download fails validation.
const MAX_DOWNLOAD_ATTEMPTS_PER_LANG: usize = 5;

const SIDECAR_SEARCH_EXTS: [&str; 4] = ["srt", "ass", "ssa", "vtt"];

/// Validated, BOM-stripped, Unix-newline UTF-8 subtitle text ready to write to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedSubtitle {
    /// Canonical verified format (`"srt"`, `"ass"`, `"ssa"`, or `"vtt"`).
    pub format: String,
    /// Clean UTF-8 subtitle document without leading BOM and with `\n` line endings.
    pub text: String,
}

/// Per-language outcome reported by [`SubtitleService::ensure_subtitles_for_file`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SubtitleSatisfied {
    /// Video container already embeds a subtitle stream for `language`.
    AlreadyEmbedded { language: String },
    /// An on-disk sidecar file (`<video_stem>.<lang>.<ext>`) already exists.
    AlreadySidecar {
        language: String,
        path: PathBuf,
        format: String,
    },
    /// Downloaded from an external provider, validated, normalized to UTF-8, and saved.
    Downloaded {
        language: String,
        path: PathBuf,
        format: String,
        provider: String,
        score: i32,
        record_id: i64,
    },
    /// No valid candidate could be found or downloaded for `language`.
    Missing { language: String },
}

impl SubtitleSatisfied {
    /// Target normalized ISO language code (`"vi"`, `"en"`, ...).
    pub fn language(&self) -> &str {
        match self {
            Self::AlreadyEmbedded { language }
            | Self::AlreadySidecar { language, .. }
            | Self::Downloaded { language, .. }
            | Self::Missing { language } => language,
        }
    }

    /// True when the target language is present (embedded, pre-existing sidecar, or newly downloaded).
    pub fn is_satisfied(&self) -> bool {
        !matches!(self, Self::Missing { .. })
    }
}

/// Options controlling [`SubtitleService::ensure_subtitles_for_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnsureSubtitlesOptions {
    /// Requested language codes; defaults to `["vi", "en"]` when empty.
    pub languages: Vec<String>,
    /// Whether SDH / hearing-impaired subtitles are preferred/included.
    pub include_hearing_impaired: bool,
    /// When `true`, searches and overwrites sidecars even if embedded or sidecar tracks exist.
    pub force: bool,
    /// Optional pre-probed container report (avoids re-parsing `probed_json` or disk).
    pub probe_override: Option<MediaProbeReport>,
}

/// Summary returned by [`SubtitleService::ensure_subtitles_for_file`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnsureSubtitlesReport {
    pub file_id: i64,
    pub video_path: PathBuf,
    pub outcomes: Vec<SubtitleSatisfied>,
    pub errors: Vec<String>,
}

/// Bazarr-lite application service coordinating embedded-track verification,
/// multi-provider subtitle search, deterministic scoring, UTF-8 normalization,
/// and atomic sidecar placement.
pub struct SubtitleService {
    catalog: Arc<dyn EmbeddedCatalogStore>,
    subtitle_store: Arc<dyn SubtitleCatalogStore>,
    files: Arc<dyn FileOps>,
    sidecar_writer: Arc<dyn SidecarWriter>,
    providers: Vec<Arc<dyn SubtitleProvider>>,
    clock: Arc<dyn Clock>,
    default_languages: Vec<String>,
    default_include_hi: bool,
}

impl SubtitleService {
    /// Creates a [`SubtitleService`] with default `["vi", "en"]` target languages,
    /// [`StagingSidecarWriter`], and [`InMemorySubtitleCatalogStore`].
    pub fn new(
        catalog: Arc<dyn EmbeddedCatalogStore>,
        files: Arc<dyn FileOps>,
        providers: Vec<Arc<dyn SubtitleProvider>>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            catalog,
            subtitle_store: Arc::new(InMemorySubtitleCatalogStore::new()),
            files,
            sidecar_writer: Arc::new(StagingSidecarWriter),
            providers,
            clock,
            default_languages: SubtitleLang::default_codes(),
            default_include_hi: false,
        }
    }

    /// Attaches a persistent [`SubtitleCatalogStore`] (backed by SQLite `library_subtitles`).
    pub fn with_subtitle_store(mut self, store: Arc<dyn SubtitleCatalogStore>) -> Self {
        self.subtitle_store = store;
        self
    }

    /// Attaches a custom [`SidecarWriter`] (e.g. an in-memory test writer).
    pub fn with_sidecar_writer(mut self, writer: Arc<dyn SidecarWriter>) -> Self {
        self.sidecar_writer = writer;
        self
    }

    /// Overrides default automated target languages when `options.languages` is empty.
    pub fn with_default_languages(mut self, languages: Vec<String>) -> Self {
        let normalized = normalize_subtitle_languages(&languages);
        if !normalized.is_empty() {
            self.default_languages = normalized;
        }
        self
    }

    /// Sets the default hearing-impaired flag.
    pub fn with_include_hearing_impaired(mut self, include_hi: bool) -> Self {
        self.default_include_hi = include_hi;
        self
    }

    /// Lists all registered embedded and sidecar subtitles for `file_id`.
    pub async fn list_subtitles_for_file(
        &self,
        file_id: i64,
    ) -> Result<Vec<CatalogSubtitleRecord>, CoreError> {
        let _ = self.require_file(file_id).await?;
        self.subtitle_store.list_subtitles_for_file(file_id).await
    }

    /// Builds a [`SubtitleQuery`] from catalog metadata for `file_id`.
    pub async fn build_query_for_file(
        &self,
        file_id: i64,
        languages: &[String],
        include_hearing_impaired: bool,
    ) -> Result<(CatalogFile, SubtitleQuery), CoreError> {
        let file = self.require_file(file_id).await?;
        let langs = self.resolve_target_languages(languages);
        let query = match file.kind {
            CatalogMediaKind::Movie => {
                self.build_movie_query(&file, langs, include_hearing_impaired)
                    .await?
            }
            CatalogMediaKind::Episode => {
                self.build_episode_query(&file, langs, include_hearing_impaired)
                    .await?
            }
        };
        Ok((file, query))
    }

    /// Automated post-import workflow: checks `MediaProbeReport` embedded tracks and
    /// existing on-disk sidecars first (skipping external network calls when satisfied
    /// and `force == false`), then searches, scores, validates, normalizes, and writes
    /// missing sidecars (`<video_stem>.<lang>.<ext>`).
    pub async fn ensure_subtitles_for_file(
        &self,
        file_id: i64,
        options: &EnsureSubtitlesOptions,
    ) -> Result<EnsureSubtitlesReport, CoreError> {
        let file = self.require_file(file_id).await?;
        let video_path = PathBuf::from(&file.absolute_path);
        let target_langs = self.resolve_target_languages(&options.languages);
        let include_hi = options.include_hearing_impaired || self.default_include_hi;
        let probe = resolve_media_probe(&file, options.probe_override.as_ref());
        let now_ms = self.clock.now().millis();

        let mut report = EnsureSubtitlesReport {
            file_id,
            video_path: video_path.clone(),
            outcomes: Vec::with_capacity(target_langs.len()),
            errors: Vec::new(),
        };
        let mut needed_langs = Vec::new();
        let mut pre_outcomes: Vec<(String, Option<SubtitleSatisfied>)> =
            Vec::with_capacity(target_langs.len());

        for lang in &target_langs {
            let satisfied = if options.force {
                None
            } else {
                self.check_existing_satisfaction(&file, &video_path, lang, probe.as_ref(), now_ms)
                    .await?
            };
            if satisfied.is_none() {
                needed_langs.push(lang.clone());
            }
            pre_outcomes.push((lang.clone(), satisfied));
        }

        if needed_langs.is_empty() {
            for (_, outcome) in pre_outcomes {
                if let Some(done) = outcome {
                    report.outcomes.push(done);
                }
            }
            return Ok(report);
        }

        let primary_providers: Vec<Arc<dyn SubtitleProvider>> = self
            .providers
            .iter()
            .filter(|p| !p.is_fallback())
            .cloned()
            .collect();
        let fallback_providers: Vec<Arc<dyn SubtitleProvider>> = self
            .providers
            .iter()
            .filter(|p| p.is_fallback())
            .cloned()
            .collect();

        let (_, query) = self
            .build_query_for_file(file_id, &needed_langs, include_hi)
            .await?;
        let (raw_candidates, search_errors) = self
            .collect_provider_candidates_from(&primary_providers, &query)
            .await;
        report.errors.extend(search_errors);
        let ranked = rank_candidates(&query, &raw_candidates);

        let mut still_missing_indices: Vec<(usize, String)> = Vec::new();
        for (lang, pre) in pre_outcomes {
            if let Some(done) = pre {
                report.outcomes.push(done);
                continue;
            }
            let outcome = self
                .download_best_for_language(&file, &video_path, &lang, &ranked, &mut report.errors)
                .await?;
            if matches!(outcome, SubtitleSatisfied::Missing { .. }) {
                still_missing_indices.push((report.outcomes.len(), lang));
            }
            report.outcomes.push(outcome);
        }

        if !still_missing_indices.is_empty() && !fallback_providers.is_empty() {
            let missing_langs: Vec<String> = still_missing_indices
                .iter()
                .map(|(_, l)| l.clone())
                .collect();
            let mut fb_query = query.clone();
            fb_query.languages = missing_langs;
            let (fb_raw, fb_errors) = self
                .collect_provider_candidates_from(&fallback_providers, &fb_query)
                .await;
            report.errors.extend(fb_errors);
            let fb_ranked = rank_candidates(&fb_query, &fb_raw);
            for (idx, lang) in still_missing_indices {
                let fb_outcome = self
                    .download_best_for_language(
                        &file,
                        &video_path,
                        &lang,
                        &fb_ranked,
                        &mut report.errors,
                    )
                    .await?;
                if !matches!(fb_outcome, SubtitleSatisfied::Missing { .. }) {
                    report.outcomes[idx] = fb_outcome;
                }
            }
        }

        Ok(report)
    }

    /// Interactive UI modal search: queries all configured [`SubtitleProvider`]s and
    /// returns deterministically ranked [`ScoredSubtitleCandidate`]s.
    pub async fn search_candidates(
        &self,
        query: &SubtitleQuery,
    ) -> Result<Vec<ScoredSubtitleCandidate>, CoreError> {
        self.search_candidates_with_exclusions(query, &[]).await
    }

    /// Interactive UI modal search skipping any provider whose ID matches
    /// `exclude_providers` (case-insensitive).
    pub async fn search_candidates_with_exclusions(
        &self,
        query: &SubtitleQuery,
        exclude_providers: &[String],
    ) -> Result<Vec<ScoredSubtitleCandidate>, CoreError> {
        if self.providers.is_empty() {
            return Ok(Vec::new());
        }
        let mut normalized_query = query.clone();
        normalized_query.languages = self.resolve_target_languages(&query.languages);

        let mut all = Vec::new();
        let mut last_err: Option<CoreError> = None;
        let mut any_ok = false;
        let mut queried_any = false;

        for provider in &self.providers {
            let pid = provider.id().trim();
            if exclude_providers
                .iter()
                .any(|ex| ex.trim().eq_ignore_ascii_case(pid))
            {
                continue;
            }
            queried_any = true;
            match provider.search(&normalized_query).await {
                Ok(mut items) => {
                    any_ok = true;
                    for item in &mut items {
                        if item.provider.trim().is_empty() {
                            item.provider = provider.id().to_owned();
                        }
                    }
                    all.extend(items);
                }
                Err(err) => {
                    tracing::warn!(
                        provider = provider.id(),
                        error = %err,
                        "subtitle provider search failed"
                    );
                    last_err = Some(err);
                }
            }
        }
        if queried_any && !any_ok {
            if let Some(err) = last_err {
                return Err(err);
            }
        }
        Ok(rank_candidates(&normalized_query, &all))
    }

    /// Interactive UI modal convenience search using stored catalog metadata for `file_id`.
    pub async fn search_candidates_for_file(
        &self,
        file_id: i64,
        languages: &[String],
        include_hearing_impaired: bool,
    ) -> Result<Vec<ScoredSubtitleCandidate>, CoreError> {
        let (_, query) = self
            .build_query_for_file(file_id, languages, include_hearing_impaired)
            .await?;
        self.search_candidates(&query).await
    }

    /// Interactive UI modal download: downloads `candidate`, validates and normalizes
    /// its UTF-8 text, writes `<video_dir>/<video_stem>.<lang>.<ext>`, and registers
    /// the resulting [`CatalogSubtitleRecord`].
    pub async fn download_candidate(
        &self,
        file_id: i64,
        candidate: &SubtitleCandidate,
    ) -> Result<CatalogSubtitleRecord, CoreError> {
        let lang = normalize_subtitle_lang(&candidate.language).ok_or_else(|| {
            CoreError::invalid(format!(
                "Unsupported subtitle language '{}'.",
                candidate.language
            ))
        })?;
        let (file, query) = self
            .build_query_for_file(
                file_id,
                std::slice::from_ref(&lang),
                candidate.hearing_impaired,
            )
            .await?;

        let scored = score_candidate(&query, candidate).map_err(|veto| {
            CoreError::invalid(format!(
                "Subtitle candidate '{}' rejected by scorer: {veto:?}",
                candidate.release_name
            ))
        })?;

        let provider = self.find_provider(&candidate.provider)?;
        let payload = provider.download(&candidate.download_id).await?;
        let normalized =
            normalize_and_validate_subtitle(&payload, Some(&scored.normalized_format))?;
        let video_path = Path::new(&file.absolute_path);
        let target_path = sidecar_path_for(video_path, &lang, &normalized.format)?;

        self.sidecar_writer
            .write_sidecar(
                self.files.as_ref(),
                &target_path,
                normalized.text.as_bytes(),
            )
            .await?;

        let now_ms = self.clock.now().millis();
        self.subtitle_store
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: file.id,
                    language: lang,
                    format: normalized.format,
                    path: Some(target_path.to_string_lossy().into_owned()),
                    provider: Some(provider.id().to_owned()),
                    score: scored.score,
                    hearing_impaired: candidate.hearing_impaired,
                    forced: candidate.forced,
                    created_at: now_ms,
                },
                now_ms,
            )
            .await
    }

    async fn require_file(&self, file_id: i64) -> Result<CatalogFile, CoreError> {
        self.catalog
            .get_file(file_id)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Catalog file {file_id} not found.")))
    }

    fn resolve_target_languages(&self, requested: &[String]) -> Vec<String> {
        let norm = normalize_subtitle_languages(requested);
        if norm.is_empty() {
            self.default_languages.clone()
        } else {
            norm
        }
    }

    fn find_provider(&self, provider_id: &str) -> Result<&Arc<dyn SubtitleProvider>, CoreError> {
        self.providers
            .iter()
            .find(|p| p.id().eq_ignore_ascii_case(provider_id))
            .ok_or_else(|| {
                CoreError::not_found(format!(
                    "Subtitle provider '{provider_id}' is not registered."
                ))
            })
    }

    async fn check_existing_satisfaction(
        &self,
        file: &CatalogFile,
        video_path: &Path,
        lang: &str,
        probe: Option<&MediaProbeReport>,
        now_ms: i64,
    ) -> Result<Option<SubtitleSatisfied>, CoreError> {
        if let Some(report) = probe {
            if report.has_embedded_subtitle_lang(lang) {
                let (hi, forced) = embedded_track_flags(report, lang);
                let _ = self
                    .subtitle_store
                    .upsert_subtitle(
                        &CatalogSubtitleRecord {
                            id: 0,
                            file_id: file.id,
                            language: lang.to_owned(),
                            format: "embedded".to_owned(),
                            path: None,
                            provider: Some("embedded".to_owned()),
                            score: 100,
                            hearing_impaired: hi,
                            forced,
                            created_at: now_ms,
                        },
                        now_ms,
                    )
                    .await?;
                return Ok(Some(SubtitleSatisfied::AlreadyEmbedded {
                    language: lang.to_owned(),
                }));
            }
        }

        if let Some((path, format)) = self.find_existing_sidecar(video_path, lang).await? {
            let _ = self
                .subtitle_store
                .upsert_subtitle(
                    &CatalogSubtitleRecord {
                        id: 0,
                        file_id: file.id,
                        language: lang.to_owned(),
                        format: format.clone(),
                        path: Some(path.to_string_lossy().into_owned()),
                        provider: Some("disk".to_owned()),
                        score: 100,
                        hearing_impaired: false,
                        forced: false,
                        created_at: now_ms,
                    },
                    now_ms,
                )
                .await?;
            return Ok(Some(SubtitleSatisfied::AlreadySidecar {
                language: lang.to_owned(),
                path,
                format,
            }));
        }
        Ok(None)
    }

    async fn find_existing_sidecar(
        &self,
        video_path: &Path,
        lang: &str,
    ) -> Result<Option<(PathBuf, String)>, CoreError> {
        let mut lang_tags = vec![lang];
        if let Some(parsed) = SubtitleLang::parse(lang) {
            let iso3 = parsed.iso3();
            if !lang_tags.contains(&iso3) {
                lang_tags.push(iso3);
            }
        }
        let parent = video_path.parent().unwrap_or_else(|| Path::new("/"));
        let stem = video_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if stem.is_empty() {
            return Ok(None);
        }

        for tag in &lang_tags {
            for ext in SIDECAR_SEARCH_EXTS {
                let candidate = parent.join(format!("{stem}.{tag}.{ext}"));
                if self.files.exists(&candidate).await? {
                    return Ok(Some((candidate, ext.to_owned())));
                }
            }
        }

        if let Ok(entries) = self.files.list_files(parent).await {
            let stem_dot = format!("{}.", stem.to_lowercase());
            for (entry_path, _) in entries {
                if let Some((fmt, is_forced)) = match_tagged_sidecar(&entry_path, &stem_dot, lang) {
                    if !is_forced {
                        return Ok(Some((entry_path, fmt)));
                    }
                }
            }
        }
        Ok(None)
    }

    async fn collect_provider_candidates_from(
        &self,
        providers: &[Arc<dyn SubtitleProvider>],
        query: &SubtitleQuery,
    ) -> (Vec<SubtitleCandidate>, Vec<String>) {
        let mut all = Vec::new();
        let mut errors = Vec::new();
        for provider in providers {
            match provider.search(query).await {
                Ok(mut list) => {
                    for item in &mut list {
                        if item.provider.trim().is_empty() {
                            item.provider = provider.id().to_owned();
                        }
                    }
                    all.extend(list);
                }
                Err(err) => {
                    errors.push(format!("provider '{}' search failed: {err}", provider.id()));
                }
            }
        }
        (all, errors)
    }

    async fn download_best_for_language(
        &self,
        file: &CatalogFile,
        video_path: &Path,
        lang: &str,
        ranked: &[ScoredSubtitleCandidate],
        errors: &mut Vec<String>,
    ) -> Result<SubtitleSatisfied, CoreError> {
        let matching = ranked
            .iter()
            .filter(|c| c.normalized_language == lang)
            .take(MAX_DOWNLOAD_ATTEMPTS_PER_LANG);

        for scored in matching {
            if let Some(outcome) = self
                .try_fetch_and_persist_candidate(file, video_path, lang, scored, errors)
                .await?
            {
                return Ok(outcome);
            }
        }
        Ok(SubtitleSatisfied::Missing {
            language: lang.to_owned(),
        })
    }

    async fn try_fetch_and_persist_candidate(
        &self,
        file: &CatalogFile,
        video_path: &Path,
        lang: &str,
        scored: &ScoredSubtitleCandidate,
        errors: &mut Vec<String>,
    ) -> Result<Option<SubtitleSatisfied>, CoreError> {
        let Ok(provider) = self.find_provider(&scored.candidate.provider) else {
            errors.push(format!(
                "provider '{}' not registered",
                scored.candidate.provider
            ));
            return Ok(None);
        };
        let payload = match provider.download(&scored.candidate.download_id).await {
            Ok(p) => p,
            Err(err) => {
                errors.push(format!(
                    "provider '{}' download '{}' failed: {err}",
                    provider.id(),
                    scored.candidate.download_id
                ));
                return Ok(None);
            }
        };
        let normalized =
            match normalize_and_validate_subtitle(&payload, Some(&scored.normalized_format)) {
                Ok(n) => n,
                Err(err) => {
                    errors.push(format!(
                        "provider '{}' candidate '{}' rejected: {err}",
                        provider.id(),
                        scored.candidate.download_id
                    ));
                    return Ok(None);
                }
            };

        let outcome = self
            .persist_sidecar_and_record(file, video_path, lang, provider.id(), scored, normalized)
            .await?;
        Ok(Some(outcome))
    }

    async fn persist_sidecar_and_record(
        &self,
        file: &CatalogFile,
        video_path: &Path,
        lang: &str,
        provider_id: &str,
        scored: &ScoredSubtitleCandidate,
        normalized: NormalizedSubtitle,
    ) -> Result<SubtitleSatisfied, CoreError> {
        let target_path = sidecar_path_for(video_path, lang, &normalized.format)?;
        self.sidecar_writer
            .write_sidecar(
                self.files.as_ref(),
                &target_path,
                normalized.text.as_bytes(),
            )
            .await?;

        let now_ms = self.clock.now().millis();
        let saved = self
            .subtitle_store
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: file.id,
                    language: lang.to_owned(),
                    format: normalized.format.clone(),
                    path: Some(target_path.to_string_lossy().into_owned()),
                    provider: Some(provider_id.to_owned()),
                    score: scored.score,
                    hearing_impaired: scored.candidate.hearing_impaired,
                    forced: scored.candidate.forced,
                    created_at: now_ms,
                },
                now_ms,
            )
            .await?;

        Ok(SubtitleSatisfied::Downloaded {
            language: lang.to_owned(),
            path: target_path,
            format: normalized.format,
            provider: provider_id.to_owned(),
            score: scored.score,
            record_id: saved.id,
        })
    }

    async fn build_movie_query(
        &self,
        file: &CatalogFile,
        languages: Vec<String>,
        include_hearing_impaired: bool,
    ) -> Result<SubtitleQuery, CoreError> {
        let movie = match file.movie_id {
            Some(mid) => self.catalog.get_movie(mid).await?,
            None => None,
        };
        let title = movie
            .as_ref()
            .map(|m| m.title.clone())
            .unwrap_or_else(|| fallback_title_from_path(&file.absolute_path));
        let year = movie.as_ref().and_then(|m| m.year);
        let tmdb_id = movie.as_ref().map(|m| m.tmdb_id).filter(|&id| id > 0);
        let imdb_id = movie.as_ref().and_then(|m| m.imdb_id.clone());

        Ok(SubtitleQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: tmdb_id,
                    tvdb: None,
                    imdb: imdb_id.clone(),
                },
                title: title.clone(),
                year,
            },
            title,
            year,
            imdb_id,
            tmdb_id,
            season: None,
            episode: None,
            release_name: release_hint_for_file(file),
            file_size_bytes: u64::try_from(file.size_bytes).ok().filter(|&s| s > 0),
            languages,
            include_hearing_impaired,
            video_path: Some(file.absolute_path.clone()),
        })
    }

    async fn build_episode_query(
        &self,
        file: &CatalogFile,
        languages: Vec<String>,
        include_hearing_impaired: bool,
    ) -> Result<SubtitleQuery, CoreError> {
        let series = match file.series_id {
            Some(sid) => self.catalog.get_series(sid).await?,
            None => None,
        };
        let episodes: Vec<CatalogEpisode> = match file.series_id {
            Some(sid) => self.catalog.list_episodes(sid).await?,
            None => Vec::new(),
        };
        let linked = episodes
            .iter()
            .filter(|ep| ep.file_id == Some(file.id))
            .min_by_key(|ep| (ep.season_number, ep.episode_number));

        let (season, episode) = if let Some(ep) = linked {
            (Some(ep.season_number), Some(ep.episode_number))
        } else if let Some((s, eps)) = parse_episode_numbers(&file.absolute_path, None) {
            (Some(s), eps.first().copied())
        } else {
            (None, None)
        };

        let title = series
            .as_ref()
            .map(|s| s.title.clone())
            .unwrap_or_else(|| fallback_title_from_path(&file.absolute_path));
        let year = series.as_ref().and_then(|s| s.year);
        let tmdb_id = series.as_ref().and_then(|s| s.tmdb_id);
        let tvdb_id = series.as_ref().map(|s| s.tvdb_id).filter(|&id| id > 0);
        let imdb_id = series.as_ref().and_then(|s| s.imdb_id.clone());

        Ok(SubtitleQuery {
            media: MediaRef {
                kind: MediaKind::Series,
                ids: ExternalIds {
                    tmdb: tmdb_id,
                    tvdb: tvdb_id,
                    imdb: imdb_id.clone(),
                },
                title: title.clone(),
                year,
            },
            title,
            year,
            imdb_id,
            tmdb_id,
            season,
            episode,
            release_name: release_hint_for_file(file),
            file_size_bytes: u64::try_from(file.size_bytes).ok().filter(|&s| s > 0),
            languages,
            include_hearing_impaired,
            video_path: Some(file.absolute_path.clone()),
        })
    }
}

/// Computes `<video_dir>/<video_stem>.<lang>.<ext>` (e.g. `Movie (2024).vi.srt`).
pub fn sidecar_path_for(
    video_path: &Path,
    language: &str,
    format: &str,
) -> Result<PathBuf, CoreError> {
    let norm_lang = normalize_subtitle_lang(language)
        .ok_or_else(|| CoreError::invalid(format!("Invalid subtitle language '{language}'.")))?;
    let norm_fmt = normalize_subtitle_format(format)
        .ok_or_else(|| CoreError::invalid(format!("Invalid subtitle format '{format}'.")))?;
    let parent = video_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| {
            CoreError::invalid(format!(
                "Video path '{}' has no parent directory.",
                video_path.display()
            ))
        })?;
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty() && !s.contains('/') && !s.contains('\\'))
        .ok_or_else(|| {
            CoreError::invalid(format!(
                "Video path '{}' has no valid filename stem.",
                video_path.display()
            ))
        })?;
    Ok(parent.join(format!("{stem}.{norm_lang}.{norm_fmt}")))
}

/// Validates that `payload` is genuine subtitle text (SRT `-->` timestamp cues, ASS/SSA
/// `[Script Info]` + `[Events]`/`Dialogue:`, or `WEBVTT`), rejects HTML/XML/JSON/binary
/// junk, strips UTF-8 / UTF-16 BOMs cleanly, and normalizes line endings to `\n` while
/// preserving Vietnamese UTF-8 diacritics.
pub fn normalize_and_validate_subtitle(
    payload: &SubtitlePayload,
    format_hint: Option<&str>,
) -> Result<NormalizedSubtitle, CoreError> {
    if payload.bytes.is_empty() {
        return Err(CoreError::invalid("Subtitle payload is empty."));
    }
    if payload.bytes.len() > MAX_SUBTITLE_BYTES {
        return Err(CoreError::invalid(format!(
            "Subtitle payload size ({} bytes) exceeds 10 MiB limit.",
            payload.bytes.len()
        )));
    }
    reject_binary_magic(&payload.bytes)?;

    let decoded = decode_subtitle_text(&payload.bytes)?;
    let cleaned = normalize_newlines_and_bom(&decoded);
    if cleaned.trim().is_empty() {
        return Err(CoreError::invalid(
            "Subtitle payload contains only whitespace.",
        ));
    }
    reject_html_or_error_document(&cleaned)?;

    let declared = normalize_subtitle_format(&payload.format)
        .or_else(|| format_hint.and_then(normalize_subtitle_format));
    let verified_format = detect_genuine_subtitle_format(&cleaned, declared)?;

    Ok(NormalizedSubtitle {
        format: verified_format.to_owned(),
        text: cleaned,
    })
}

fn reject_binary_magic(bytes: &[u8]) -> Result<(), CoreError> {
    let bad_magic = bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"Rar!")
        || bytes.starts_with(&[0x1F, 0x8B])
        || bytes.starts_with(b"\x7FELF")
        || bytes.starts_with(b"MZ\x90\x00")
        || bytes.starts_with(b"%PDF")
        || bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]);
    if bad_magic {
        return Err(CoreError::invalid(
            "Subtitle payload is a compressed archive or binary file, not subtitle text.",
        ));
    }
    Ok(())
}

fn decode_subtitle_text(bytes: &[u8]) -> Result<String, CoreError> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return decode_utf8_no_nul(rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16_bytes(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16_bytes(rest, false);
    }
    decode_utf8_no_nul(bytes)
}

fn decode_utf8_no_nul(bytes: &[u8]) -> Result<String, CoreError> {
    if bytes.contains(&0) {
        return Err(CoreError::invalid(
            "Subtitle payload contains binary NUL bytes.",
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| CoreError::invalid("Subtitle payload is not valid UTF-8 text."))?;
    if has_disallowed_control_chars(text) {
        return Err(CoreError::invalid(
            "Subtitle payload contains binary control characters.",
        ));
    }
    Ok(text.to_owned())
}

fn decode_utf16_bytes(bytes: &[u8], little_endian: bool) -> Result<String, CoreError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(CoreError::invalid(
            "UTF-16 subtitle payload has an odd byte length.",
        ));
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units = pairs.iter().map(|&pair| {
        if little_endian {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    });
    let mut out = String::with_capacity(bytes.len());
    for decoded in char::decode_utf16(units) {
        let ch =
            decoded.map_err(|_| CoreError::invalid("Invalid UTF-16 surrogate in subtitle."))?;
        if ch == '\0' {
            return Err(CoreError::invalid(
                "Subtitle payload contains NUL code units.",
            ));
        }
        out.push(ch);
    }
    if has_disallowed_control_chars(&out) {
        return Err(CoreError::invalid(
            "Subtitle payload contains binary control characters.",
        ));
    }
    Ok(out)
}

fn has_disallowed_control_chars(text: &str) -> bool {
    text.chars().any(|c| {
        let code = u32::from(c);
        code < 0x20 && !matches!(c, '\t' | '\n' | '\r')
    })
}

fn normalize_newlines_and_bom(raw: &str) -> String {
    let stripped = raw.trim_start_matches('\u{FEFF}');
    let mut out = String::with_capacity(stripped.len() + 1);
    let mut chars = stripped.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn reject_html_or_error_document(text: &str) -> Result<(), CoreError> {
    let trimmed = text.trim_start();
    let head: String = trimmed.chars().take(512).collect();
    let lower = head.to_ascii_lowercase();

    let is_html_or_api_err = lower.starts_with("<!doctype")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
        || lower.starts_with("<?xml")
        || lower.starts_with("<error")
        || lower.starts_with('{')
        || lower.contains("<html")
        || lower.contains("<!doctype html")
        || lower.contains("<script")
        || lower.contains("<head>")
        || lower.contains("<body>");

    if is_html_or_api_err {
        return Err(CoreError::invalid(
            "Subtitle payload is an HTML, XML, or JSON error page rather than subtitle cues.",
        ));
    }
    Ok(())
}

fn detect_genuine_subtitle_format(
    text: &str,
    declared: Option<&'static str>,
) -> Result<&'static str, CoreError> {
    let trimmed = text.trim_start();
    let head_upper: String = trimmed.chars().take(64).collect();
    if head_upper.to_ascii_uppercase().starts_with("WEBVTT") && has_cue_timestamp_arrow(text) {
        return Ok("vtt");
    }
    if is_valid_ass_script(text) {
        return Ok(if declared == Some("ssa") {
            "ssa"
        } else {
            "ass"
        });
    }
    if has_cue_timestamp_arrow(text) {
        return Ok("srt");
    }
    Err(CoreError::invalid(
        "Subtitle payload lacks valid SRT timestamp cues ('-->') or ASS '[Script Info]' headers.",
    ))
}

fn is_valid_ass_script(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("[script info]") && (lower.contains("[events]") || lower.contains("dialogue:"))
}

fn has_cue_timestamp_arrow(text: &str) -> bool {
    static CUE_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let Some(re) = CUE_RE
        .get_or_init(|| {
            Regex::new(
                r"(?m)^\s*(?:\d{1,2}:)?\d{2}:\d{2}[,.]\d{1,3}\s*-->\s*(?:\d{1,2}:)?\d{2}:\d{2}[,.]\d{1,3}",
            )
            .ok()
        })
        .as_ref()
    else {
        return text.contains("-->");
    };
    re.is_match(text)
}

fn resolve_media_probe(
    file: &CatalogFile,
    probe_override: Option<&MediaProbeReport>,
) -> Option<MediaProbeReport> {
    if let Some(report) = probe_override {
        return Some(report.clone());
    }
    let raw_json = file.probed_json.trim();
    if !raw_json.is_empty() && raw_json != "{}" {
        if let Ok(parsed) = serde_json::from_str::<MediaProbeReport>(raw_json) {
            return Some(parsed);
        }
    }
    media_probe::probe_path(Path::new(&file.absolute_path)).ok()
}

fn embedded_track_flags(report: &MediaProbeReport, lang: &str) -> (bool, bool) {
    let Some(target) = normalize_subtitle_lang(lang) else {
        return (false, false);
    };
    let mut matching = report.subtitle_tracks.iter().filter(|t| {
        t.language
            .as_deref()
            .and_then(normalize_subtitle_lang)
            .is_some_and(|l| l == target)
    });
    if let Some(clean) = matching.clone().find(|t| !t.forced) {
        return (clean.hearing_impaired, false);
    }
    if let Some(first) = matching.next() {
        return (first.hearing_impaired, first.forced);
    }
    (false, false)
}

fn match_tagged_sidecar(
    path: &Path,
    stem_dot_lower: &str,
    target_lang: &str,
) -> Option<(String, bool)> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_lowercase();
    let suffix = lower.strip_prefix(stem_dot_lower)?;
    let parts: Vec<&str> = suffix.split('.').filter(|s| !s.is_empty()).collect();
    let (&ext, tags) = parts.split_last()?;
    let norm_fmt = normalize_subtitle_format(ext)?;

    let mut lang_matched = false;
    let mut is_forced = false;
    for &tok in tags {
        if matches!(tok, "forced" | "foreign") {
            is_forced = true;
        } else if !matches!(tok, "sdh" | "hi" | "cc" | "default" | "full")
            && normalize_subtitle_lang(tok).as_deref() == Some(target_lang)
        {
            lang_matched = true;
        }
    }
    lang_matched.then(|| (norm_fmt.to_owned(), is_forced))
}

fn release_hint_for_file(file: &CatalogFile) -> Option<String> {
    if let Some(orig) = file
        .original_release
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(orig.to_owned());
    }
    Path::new(&file.absolute_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn fallback_title_from_path(video_path: &str) -> String {
    Path::new(video_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown")
        .to_owned()
}
