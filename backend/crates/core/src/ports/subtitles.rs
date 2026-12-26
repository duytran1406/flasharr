//! Subtitle provider, sidecar writer, and subtitle catalog ports for Embedded Bazarr-lite
//! (`docs/refactor/adr/0020-bazarr-subtitles.md`).
//!
//! External subtitle adapters (`OpenSubtitles`, `Subdl`, `Podnapisi`) implement
//! [`SubtitleProvider`] in `flasharr-providers` and register under
//! [`SUBTITLE_PROVIDER_EXTENSION`] on [`crate::app::plugins::PluginInstance::extensions`].

use std::{
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{media::MediaRef, media_probe::canonical_lang_key, CoreError},
    ports::{FileOps, LinkKind},
};

/// Key under [`crate::app::plugins::PluginInstance::extensions`] holding an
/// `Arc<dyn SubtitleProvider>`.
pub const SUBTITLE_PROVIDER_EXTENSION: &str = "subtitle_provider";

/// Default automated target subtitle languages (Vietnamese & English).
pub const DEFAULT_SUBTITLE_LANGUAGES: [&str; 2] = ["vi", "en"];

static STAGING_NONCE: AtomicU64 = AtomicU64::new(1);

/// Primary supported Bazarr-lite target languages (`"vi"` and `"en"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleLang {
    /// Vietnamese (`"vi"` / `"vie"`).
    Vi,
    /// English (`"en"` / `"eng"`).
    En,
}

impl SubtitleLang {
    /// Canonical two-letter ISO-639-1 code (`"vi"` or `"en"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }

    /// Canonical three-letter ISO-639-2 code (`"vie"` or `"eng"`).
    pub fn iso3(self) -> &'static str {
        match self {
            Self::Vi => "vie",
            Self::En => "eng",
        }
    }

    /// Human-readable English display name.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Vi => "Vietnamese",
            Self::En => "English",
        }
    }

    /// Parses `'vi'`/`'vie'`/`'vietnamese'` -> [`Self::Vi`] and
    /// `'en'`/`'eng'`/`'english'` -> [`Self::En`], including regional BCP-47 tags
    /// such as `'vi-VN'` or `'en-US'`.
    pub fn parse(raw: &str) -> Option<Self> {
        match canonical_subtitle_lang(raw)? {
            "vi" => Some(Self::Vi),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    /// Default target language list (`["vi", "en"]`).
    pub fn default_codes() -> Vec<String> {
        DEFAULT_SUBTITLE_LANGUAGES
            .iter()
            .map(|&code| code.to_owned())
            .collect()
    }
}

impl fmt::Display for SubtitleLang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SubtitleLang {
    type Err = CoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| {
            CoreError::invalid(format!("Unsupported primary subtitle language '{s}'."))
        })
    }
}

/// Maps an ISO-639-1, ISO-639-2/B/T, BCP-47 tag, or English language name to a
/// canonical static two-letter (or three-letter) language code.
///
/// Specifically normalizes `'vi'`, `'vie'`, `'viet'`, `'vn'`, `'vietnamese'`, `'vi-VN'` -> `"vi"`
/// and `'en'`, `'eng'`, `'english'`, `'en-US'`, `'en-GB'` -> `"en"`.
pub fn canonical_subtitle_lang(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let primary = trimmed.split(['-', '_']).next().unwrap_or("").trim();
    if primary.is_empty() {
        return None;
    }
    let lower = primary.to_ascii_lowercase();
    if let Some(code) = match_named_language(&lower) {
        return Some(code);
    }
    canonical_lang_key(trimmed)
}

fn match_named_language(lower: &str) -> Option<&'static str> {
    let code = match lower {
        "vi" | "vie" | "viet" | "vn" | "vietnamese" => "vi",
        "en" | "eng" | "english" => "en",
        "ja" | "jpn" | "jp" | "japanese" => "ja",
        "ko" | "kor" | "kr" | "korean" => "ko",
        "zh" | "zho" | "chi" | "cmn" | "chs" | "cht" | "chinese" => "zh",
        "fr" | "fra" | "fre" | "french" => "fr",
        "de" | "deu" | "ger" | "german" => "de",
        "es" | "spa" | "spanish" => "es",
        "pt" | "por" | "pob" | "portuguese" => "pt",
        "it" | "ita" | "italian" => "it",
        "ru" | "rus" | "russian" => "ru",
        "th" | "tha" | "thai" => "th",
        "id" | "ind" | "indonesian" => "id",
        "ms" | "msa" | "may" | "malay" => "ms",
        _ => return None,
    };
    Some(code)
}

/// Normalizes any supported language identifier to a canonical lowercase ISO code
/// (`"vi"`, `"en"`, `"ja"`, etc.), returning `None` for undetermined/invalid tags.
pub fn normalize_subtitle_lang(raw: &str) -> Option<String> {
    if let Some(code) = canonical_subtitle_lang(raw) {
        return Some(code.to_owned());
    }
    let primary = raw.trim().split(['-', '_']).next().unwrap_or("").trim();
    let lower = primary.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "" | "und" | "mul" | "mis" | "zxx" | "xx" | "none" | "unknown"
    ) {
        return None;
    }
    if lower.len() == 2 && lower.chars().all(|c| c.is_ascii_lowercase()) {
        return Some(lower);
    }
    None
}

/// Normalizes and deduplicates a list of language tags while preserving request order.
pub fn normalize_subtitle_languages(languages: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(languages.len());
    for raw in languages {
        if let Some(norm) = normalize_subtitle_lang(raw) {
            if !out.contains(&norm) {
                out.push(norm);
            }
        }
    }
    out
}

/// Normalizes a subtitle text format identifier (`"srt"`, `"ass"`, `"ssa"`, `"vtt"`).
pub fn normalize_subtitle_format(raw: &str) -> Option<&'static str> {
    let cleaned = raw.trim().trim_start_matches('.').to_ascii_lowercase();
    match cleaned.as_str() {
        "srt" | "subrip" => Some("srt"),
        "ass" => Some("ass"),
        "ssa" => Some("ssa"),
        "vtt" | "webvtt" => Some("vtt"),
        _ => None,
    }
}

/// Search parameters dispatched to external [`SubtitleProvider`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleQuery {
    pub media: MediaRef,
    pub title: String,
    pub year: Option<u16>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub release_name: Option<String>,
    pub file_size_bytes: Option<u64>,
    pub languages: Vec<String>,
    pub include_hearing_impaired: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_path: Option<String>,
}

/// One downloadable subtitle candidate returned by a [`SubtitleProvider`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCandidate {
    pub provider: String,
    pub download_id: String,
    pub language: String,
    pub release_name: String,
    /// Subtitle text format (`"srt"`, `"ass"`, or `"vtt"`).
    pub format: String,
    pub hearing_impaired: bool,
    pub forced: bool,
    pub download_count: u64,
    pub hash_matched: bool,
}

/// Downloaded subtitle bytes and format returned by [`SubtitleProvider::download`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitlePayload {
    pub format: String,
    pub bytes: Vec<u8>,
}

/// External subtitle search and download adapter (`OpenSubtitles`, `Subdl`, `Podnapisi`).
#[async_trait]
pub trait SubtitleProvider: Send + Sync {
    /// Stable provider identifier (e.g. `"opensubtitles"`, `"subdl"`, `"podnapisi"`).
    fn id(&self) -> &str;

    /// Returns `true` for expensive/AI fallback providers (e.g. Dubarr Whisper+OCR)
    /// that should only run automatically when all primary providers return `Missing`.
    fn is_fallback(&self) -> bool {
        false
    }

    /// Searches for subtitle candidates matching `query`.
    async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError>;

    /// Downloads raw subtitle payload bytes for `download_id`.
    async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError>;
}

/// Catalog record corresponding to one `library_subtitles` row (`0006_embedded_arr.sql`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogSubtitleRecord {
    pub id: i64,
    pub file_id: i64,
    pub language: String,
    /// One of `"srt"`, `"ass"`, `"ssa"`, `"vtt"`, `"sub"`, `"pgs"`, or `"embedded"`.
    pub format: String,
    pub path: Option<String>,
    pub provider: Option<String>,
    pub score: i32,
    pub hearing_impaired: bool,
    pub forced: bool,
    pub created_at: i64,
}

/// Persistence port for `library_subtitles` records (`0006_embedded_arr.sql` table 15).
#[async_trait]
pub trait SubtitleCatalogStore: Send + Sync {
    /// Lists all registered embedded and sidecar subtitles for `file_id`.
    async fn list_subtitles_for_file(
        &self,
        file_id: i64,
    ) -> Result<Vec<CatalogSubtitleRecord>, CoreError>;

    /// Inserts or updates a subtitle row for `(file_id, language, path/format)`.
    async fn upsert_subtitle(
        &self,
        record: &CatalogSubtitleRecord,
        now_ms: i64,
    ) -> Result<CatalogSubtitleRecord, CoreError>;

    /// Deletes all subtitle records associated with `file_id`.
    async fn delete_subtitles_for_file(&self, file_id: i64) -> Result<usize, CoreError>;

    /// Updates the on-disk `path` for an existing sidecar subtitle row (`subtitle_id`),
    /// returning `true` when the row existed and was updated.
    async fn update_subtitle_path(
        &self,
        _subtitle_id: i64,
        _new_path: &str,
    ) -> Result<bool, CoreError> {
        Ok(false)
    }
}

/// In-memory [`SubtitleCatalogStore`] used by default in unit tests and standalone services.
#[derive(Default)]
pub struct InMemorySubtitleCatalogStore {
    inner: Mutex<InMemorySubtitleState>,
}

#[derive(Default)]
struct InMemorySubtitleState {
    next_id: i64,
    rows: BTreeMap<i64, CatalogSubtitleRecord>,
}

impl InMemorySubtitleCatalogStore {
    /// Creates an empty in-memory subtitle store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl SubtitleCatalogStore for InMemorySubtitleCatalogStore {
    async fn list_subtitles_for_file(
        &self,
        file_id: i64,
    ) -> Result<Vec<CatalogSubtitleRecord>, CoreError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::permanent("Subtitle catalog store lock poisoned."))?;
        let mut out: Vec<CatalogSubtitleRecord> = guard
            .rows
            .values()
            .filter(|r| r.file_id == file_id)
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            a.language
                .cmp(&b.language)
                .then_with(|| b.score.cmp(&a.score))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    async fn upsert_subtitle(
        &self,
        record: &CatalogSubtitleRecord,
        now_ms: i64,
    ) -> Result<CatalogSubtitleRecord, CoreError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::permanent("Subtitle catalog store lock poisoned."))?;
        let existing_id = guard
            .rows
            .values()
            .find(|r| {
                r.file_id == record.file_id
                    && r.language == record.language
                    && ((r.format == "embedded" && record.format == "embedded")
                        || (r.path.is_some() && r.path == record.path))
            })
            .map(|r| r.id);

        let id = existing_id.unwrap_or_else(|| {
            guard.next_id += 1;
            guard.next_id
        });
        let mut stored = record.clone();
        stored.id = id;
        stored.created_at = now_ms;
        guard.rows.insert(id, stored.clone());
        Ok(stored)
    }

    async fn delete_subtitles_for_file(&self, file_id: i64) -> Result<usize, CoreError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::permanent("Subtitle catalog store lock poisoned."))?;
        let ids: Vec<i64> = guard
            .rows
            .values()
            .filter(|r| r.file_id == file_id)
            .map(|r| r.id)
            .collect();
        let count = ids.len();
        for id in ids {
            guard.rows.remove(&id);
        }
        Ok(count)
    }

    async fn update_subtitle_path(
        &self,
        subtitle_id: i64,
        new_path: &str,
    ) -> Result<bool, CoreError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::permanent("Subtitle catalog store lock poisoned."))?;
        let Some(row) = guard.rows.get_mut(&subtitle_id) else {
            return Ok(false);
        };
        if row.path.is_none() {
            return Ok(false);
        }
        row.path = Some(new_path.to_owned());
        Ok(true)
    }
}

/// Writes normalized UTF-8 sidecar subtitle bytes onto the target filesystem and
/// places them atomically through [`FileOps`].
#[async_trait]
pub trait SidecarWriter: Send + Sync {
    /// Writes `bytes` to `target`, ensuring parent directories exist and replacing
    /// any prior sidecar at `target` via `files`.
    async fn write_sidecar(
        &self,
        files: &dyn FileOps,
        target: &Path,
        bytes: &[u8],
    ) -> Result<(), CoreError>;
}

/// Production [`SidecarWriter`] that stages `.part` bytes off-runtime in the target
/// directory and atomically places them at `target` via [`FileOps::place`].
#[derive(Debug, Clone, Copy, Default)]
pub struct StagingSidecarWriter;

#[async_trait]
impl SidecarWriter for StagingSidecarWriter {
    async fn write_sidecar(
        &self,
        files: &dyn FileOps,
        target: &Path,
        bytes: &[u8],
    ) -> Result<(), CoreError> {
        let parent = target.parent().ok_or_else(|| {
            CoreError::invalid(format!(
                "Sidecar path '{}' has no parent folder.",
                target.display()
            ))
        })?;
        files.create_dir_all(parent).await?;
        let nonce = STAGING_NONCE.fetch_add(1, Ordering::Relaxed);
        let stage_path: PathBuf = parent.join(format!(".flasharr-sub-{nonce}.part"));
        let stage_for_write = stage_path.clone();
        let payload = bytes.to_vec();

        tokio::task::spawn_blocking(move || std::fs::write(&stage_for_write, &payload))
            .await
            .map_err(|_| CoreError::permanent("Sidecar staging write task was interrupted."))?
            .map_err(|e| CoreError::transient(format!("Failed writing staged sidecar: {e}")))?;

        if files.exists(target).await? {
            if let Err(err) = files.remove_file(target).await {
                let _ = files.remove_file(&stage_path).await;
                return Err(err);
            }
        }
        if let Err(err) = files.place(&stage_path, target, LinkKind::Move).await {
            let _ = files.remove_file(&stage_path).await;
            return Err(err);
        }
        Ok(())
    }
}

/// Scriptable in-memory [`SubtitleProvider`] and [`SidecarWriter`] fakes for unit and
/// integration tests.
#[cfg(any(test, feature = "testing"))]
pub mod testing_fakes {
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
        sync::{
            atomic::{AtomicU64, Ordering},
            Arc, Mutex,
        },
    };

    use async_trait::async_trait;

    use super::{
        SidecarWriter, SubtitleCandidate, SubtitlePayload, SubtitleProvider, SubtitleQuery,
    };
    use crate::{
        domain::CoreError,
        ports::{FileOps, LinkKind},
        testing::FakeFileOps,
    };

    /// Scriptable [`SubtitleProvider`] fake that records every `search` and `download` call.
    pub struct FakeSubtitleProvider {
        id: String,
        candidates: Mutex<Vec<SubtitleCandidate>>,
        next_search_error: Mutex<Option<CoreError>>,
        payloads: Mutex<BTreeMap<String, Result<SubtitlePayload, CoreError>>>,
        searches: Mutex<Vec<SubtitleQuery>>,
        downloads: Mutex<Vec<String>>,
    }

    impl FakeSubtitleProvider {
        pub fn new(id: impl Into<String>) -> Self {
            Self {
                id: id.into(),
                candidates: Mutex::new(Vec::new()),
                next_search_error: Mutex::new(None),
                payloads: Mutex::new(BTreeMap::new()),
                searches: Mutex::new(Vec::new()),
                downloads: Mutex::new(Vec::new()),
            }
        }

        pub fn add_candidate(&self, mut candidate: SubtitleCandidate) {
            if candidate.provider.trim().is_empty() {
                candidate.provider.clone_from(&self.id);
            }
            if let Ok(mut guard) = self.candidates.lock() {
                guard.push(candidate);
            }
        }

        pub fn add_payload(&self, download_id: impl Into<String>, payload: SubtitlePayload) {
            if let Ok(mut guard) = self.payloads.lock() {
                guard.insert(download_id.into(), Ok(payload));
            }
        }

        pub fn add_download_error(&self, download_id: impl Into<String>, err: CoreError) {
            if let Ok(mut guard) = self.payloads.lock() {
                guard.insert(download_id.into(), Err(err));
            }
        }

        pub fn fail_next_search(&self, err: CoreError) {
            if let Ok(mut guard) = self.next_search_error.lock() {
                *guard = Some(err);
            }
        }

        pub fn search_count(&self) -> usize {
            self.searches.lock().map_or(0, |g| g.len())
        }

        pub fn search_queries(&self) -> Vec<SubtitleQuery> {
            self.searches
                .lock()
                .map_or_else(|_| Vec::new(), |g| g.clone())
        }

        pub fn download_count(&self) -> usize {
            self.downloads.lock().map_or(0, |g| g.len())
        }

        pub fn downloaded_ids(&self) -> Vec<String> {
            self.downloads
                .lock()
                .map_or_else(|_| Vec::new(), |g| g.clone())
        }
    }

    #[async_trait]
    impl SubtitleProvider for FakeSubtitleProvider {
        fn id(&self) -> &str {
            &self.id
        }

        async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
            if let Ok(mut guard) = self.searches.lock() {
                guard.push(query.clone());
            }
            if let Ok(mut err_guard) = self.next_search_error.lock() {
                if let Some(err) = err_guard.take() {
                    return Err(err);
                }
            }
            let list = self
                .candidates
                .lock()
                .map_err(|_| CoreError::permanent("FakeSubtitleProvider lock poisoned."))?
                .clone();
            Ok(list)
        }

        async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
            if let Ok(mut guard) = self.downloads.lock() {
                guard.push(download_id.to_owned());
            }
            let guard = self.payloads.lock().map_err(|_| {
                CoreError::permanent("FakeSubtitleProvider payloads lock poisoned.")
            })?;
            match guard.get(download_id) {
                Some(Ok(payload)) => Ok(payload.clone()),
                Some(Err(err)) => Err(err.clone()),
                None => Err(CoreError::not_found(format!(
                    "No fake subtitle payload registered for '{download_id}'."
                ))),
            }
        }
    }

    /// In-memory [`SidecarWriter`] paired with [`FakeFileOps`] so `FileOps::place`,
    /// `FileOps::exists`, `FileOps::list_files`, and scripted `FileOps` errors all run
    /// while capturing exact UTF-8 byte contents for assertions.
    #[derive(Default)]
    pub struct FakeSidecarWriter {
        fake_fs: Option<Arc<FakeFileOps>>,
        contents: Mutex<BTreeMap<PathBuf, Vec<u8>>>,
        nonce: AtomicU64,
    }

    impl FakeSidecarWriter {
        pub fn for_fake_fs(fake_fs: Arc<FakeFileOps>) -> Self {
            Self {
                fake_fs: Some(fake_fs),
                contents: Mutex::new(BTreeMap::new()),
                nonce: AtomicU64::new(1),
            }
        }

        pub fn read_bytes(&self, path: &Path) -> Option<Vec<u8>> {
            self.contents.lock().ok()?.get(path).cloned()
        }

        pub fn read_utf8(&self, path: &Path) -> Option<String> {
            let bytes = self.read_bytes(path)?;
            String::from_utf8(bytes).ok()
        }

        pub fn written_paths(&self) -> Vec<PathBuf> {
            self.contents
                .lock()
                .map_or_else(|_| Vec::new(), |g| g.keys().cloned().collect())
        }
    }

    #[async_trait]
    impl SidecarWriter for FakeSidecarWriter {
        async fn write_sidecar(
            &self,
            files: &dyn FileOps,
            target: &Path,
            bytes: &[u8],
        ) -> Result<(), CoreError> {
            let parent = target.parent().ok_or_else(|| {
                CoreError::invalid(format!(
                    "Sidecar path '{}' has no parent folder.",
                    target.display()
                ))
            })?;
            files.create_dir_all(parent).await?;
            if files.exists(target).await? {
                files.remove_file(target).await?;
            }
            if let Some(fs) = &self.fake_fs {
                let seq = self.nonce.fetch_add(1, Ordering::Relaxed);
                let stage = parent.join(format!(".fake-sub-{seq}.part"));
                fs.add_file(&stage, u64::try_from(bytes.len()).unwrap_or(u64::MAX));
                if let Err(err) = files.place(&stage, target, LinkKind::Move).await {
                    let _ = files.remove_file(&stage).await;
                    return Err(err);
                }
            }
            let mut guard = self
                .contents
                .lock()
                .map_err(|_| CoreError::permanent("FakeSidecarWriter lock poisoned."))?;
            guard.insert(target.to_path_buf(), bytes.to_vec());
            Ok(())
        }
    }
}
