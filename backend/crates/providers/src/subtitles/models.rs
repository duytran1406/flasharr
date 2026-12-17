//! Shared domain models, language normalizers, download token helpers, and
//! secret-redacting HTTP error classifiers for built-in subtitle providers.

use std::time::Duration;

use flasharr_core::domain::{
    media::{ExternalIds, MediaKind, MediaRef},
    CoreError,
};
use reqwest::{header, StatusCode, Url};
use serde::{Deserialize, Serialize};

/// Key in [`flasharr_core::app::plugins::PluginInstance::extensions`] holding
/// the `Arc<SubtitleAdapter>` instance for subtitle providers.
pub const EXTENSION_KEY: &str = "subtitle_provider";

/// Canonical `User-Agent` sent to external subtitle APIs.
pub const USER_AGENT: &str = concat!("Flasharr v", env!("CARGO_PKG_VERSION"));

/// Maximum network payload and decompressed subtitle byte ceiling (`10 MiB`).
pub const MAX_SUBTITLE_BYTES: u64 = 10 * 1024 * 1024;

/// Default rate-limit cooldown when an upstream `429` omits `Retry-After`.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Target season and episode numbers for TV episode subtitle selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EpisodeTag {
    pub season: u32,
    pub episode: u32,
}

impl EpisodeTag {
    /// Formats as canonical `S01E02`.
    pub fn format_code(self) -> String {
        format!("S{:02}E{:02}", self.season, self.episode)
    }

    /// Parses a canonical `SxxExx` fragment (case-insensitive).
    pub fn parse_code(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let rest = trimmed
            .strip_prefix('S')
            .or_else(|| trimmed.strip_prefix('s'))?;
        let (season_part, ep_part) = rest.split_once('E').or_else(|| rest.split_once('e'))?;
        let season: u32 = season_part.parse().ok()?;
        let episode: u32 = ep_part.parse().ok()?;
        if season == 0 && episode == 0 {
            return None;
        }
        Some(Self { season, episode })
    }
}

/// Search parameters for subtitle providers (`vi` and `en` primary targets).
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
}

impl SubtitleQuery {
    /// Builds a query from a [`MediaRef`] and requested languages.
    pub fn for_media(media: MediaRef, languages: Vec<String>) -> Self {
        let title = media.title.clone();
        let year = media.year;
        let imdb_id = media.ids.imdb.clone();
        let tmdb_id = media.ids.tmdb;
        Self {
            media,
            title,
            year,
            imdb_id,
            tmdb_id,
            season: None,
            episode: None,
            release_name: None,
            file_size_bytes: None,
            languages,
            include_hearing_impaired: true,
        }
    }

    /// Builds a minimal movie search query for convenience and tests.
    pub fn movie(title: impl Into<String>, year: Option<u16>, tmdb_id: Option<u32>) -> Self {
        let title = title.into();
        let media = MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: tmdb_id,
                tvdb: None,
                imdb: None,
            },
            title: title.clone(),
            year,
        };
        Self::for_media(media, vec!["vi".to_owned(), "en".to_owned()])
    }

    /// Builds a minimal episode search query for convenience and tests.
    pub fn episode(
        title: impl Into<String>,
        season: u32,
        episode: u32,
        tmdb_id: Option<u32>,
    ) -> Self {
        let title = title.into();
        let media = MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: tmdb_id,
                tvdb: None,
                imdb: None,
            },
            title: title.clone(),
            year: None,
        };
        let mut query = Self::for_media(media, vec!["vi".to_owned(), "en".to_owned()]);
        query.season = Some(season);
        query.episode = Some(episode);
        query
    }

    /// Effective TMDB identifier from either explicit query field or `media.ids`.
    pub fn effective_tmdb_id(&self) -> Option<u32> {
        self.tmdb_id.or(self.media.ids.tmdb)
    }

    /// Effective IMDb identifier from either explicit query field or `media.ids`.
    pub fn effective_imdb_id(&self) -> Option<&str> {
        self.imdb_id
            .as_deref()
            .or(self.media.ids.imdb.as_deref())
            .map(str::trim)
            .filter(|id| !id.is_empty())
    }

    /// Effective release year from either explicit query field or `media.year`.
    pub fn effective_year(&self) -> Option<u16> {
        self.year.or(self.media.year)
    }

    /// Effective title string, falling back to `media.title`.
    pub fn effective_title(&self) -> &str {
        let primary = self.title.trim();
        if primary.is_empty() {
            self.media.title.trim()
        } else {
            primary
        }
    }

    /// Target [`EpisodeTag`] when both `season` and `episode` are present.
    pub fn episode_tag(&self) -> Option<EpisodeTag> {
        match (self.season, self.episode) {
            (Some(season), Some(episode)) => Some(EpisodeTag { season, episode }),
            _ => None,
        }
    }
}

/// One ranked subtitle search result returned by a subtitle provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleCandidate {
    pub provider: String,
    pub download_id: String,
    pub language: String,
    pub release_name: String,
    pub format: String,
    pub hearing_impaired: bool,
    pub forced: bool,
    pub download_count: u64,
    pub hash_matched: bool,
}

/// Extracted in-memory subtitle text bytes and canonical format (`srt` | `ass` | `vtt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitlePayload {
    pub format: String,
    pub bytes: Vec<u8>,
}

/// Attaches an optional `#SxxExx` fragment so `download(download_id)` knows which
/// episode file to pick out of multi-episode `.zip` packs.
pub fn encode_download_id(raw_id: &str, episode: Option<EpisodeTag>) -> String {
    match episode {
        Some(tag) => format!("{raw_id}#{}", tag.format_code()),
        None => raw_id.to_owned(),
    }
}

/// Splits a `download_id` into `(provider_token, Option<EpisodeTag>)`.
pub fn decode_download_id(download_id: &str) -> (&str, Option<EpisodeTag>) {
    let trimmed = download_id.trim();
    match trimmed.rsplit_once('#') {
        Some((base, frag)) => match EpisodeTag::parse_code(frag) {
            Some(tag) => (base, Some(tag)),
            None => (trimmed, None),
        },
        None => (trimmed, None),
    }
}

/// Normalizes common ISO-639-1/2 codes and English/Vietnamese language names to
/// canonical lowercase 2-letter codes (`"vi"`, `"en"`, etc.).
pub fn normalize_lang(raw: &str) -> Option<String> {
    let cleaned = raw.trim().to_lowercase();
    if cleaned.is_empty() {
        return None;
    }
    let code = match cleaned.as_str() {
        "vi" | "vie" | "vn" | "viet" | "vietnamese" | "tiếng việt" | "tieng viet" => "vi",
        "en" | "eng" | "english" | "en-us" | "en-gb" | "en_us" | "en_gb" => "en",
        "fr" | "fra" | "fre" | "french" => "fr",
        "es" | "spa" | "spanish" => "es",
        "de" | "deu" | "ger" | "german" => "de",
        "ja" | "jpn" | "japanese" => "ja",
        "ko" | "kor" | "korean" => "ko",
        "zh" | "zho" | "chi" | "chinese" => "zh",
        other if other.len() == 2 && other.chars().all(|ch| ch.is_ascii_alphabetic()) => other,
        _ => {
            if let Some((prefix, _)) = cleaned.split_once(['-', '_']) {
                if prefix.len() == 2 && prefix.chars().all(|ch| ch.is_ascii_alphabetic()) {
                    return Some(prefix.to_owned());
                }
            }
            return None;
        }
    };
    Some(code.to_owned())
}

/// Formats a query's language list into a deduplicated comma-separated list,
/// defaulting to `vi,en` (or `VI,EN` when `uppercase` is true).
pub fn format_language_list(languages: &[String], uppercase: bool) -> String {
    let mut codes: Vec<String> = Vec::new();
    for raw in languages {
        if let Some(norm) = normalize_lang(raw) {
            let formatted = if uppercase {
                norm.to_ascii_uppercase()
            } else {
                norm
            };
            if !codes.contains(&formatted) {
                codes.push(formatted);
            }
        }
    }
    if codes.is_empty() {
        if uppercase {
            return "VI,EN".to_owned();
        }
        return "vi,en".to_owned();
    }
    codes.join(",")
}

/// Formats an IMDb identifier with leading `"tt"` (for example `"tt0137523"`).
pub fn normalize_imdb_tt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let digits = trimmed
        .strip_prefix("tt")
        .or_else(|| trimmed.strip_prefix("TT"))
        .unwrap_or(trimmed);
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    Some(format!("tt{digits}"))
}

/// Formats an IMDb identifier as numeric digits without `"tt"` for OpenSubtitles REST v1.
pub fn normalize_imdb_numeric(raw: &str) -> Option<String> {
    let tt = normalize_imdb_tt(raw)?;
    let digits = tt.trim_start_matches("tt");
    let number: u64 = digits.parse().ok()?;
    Some(number.to_string())
}

/// Infers canonical subtitle format (`"srt"`, `"ass"`, `"vtt"`) from a filename.
pub fn infer_format_from_filename(name: &str) -> &'static str {
    let lower = name.trim().to_ascii_lowercase();
    if lower.ends_with(".ass") || lower.ends_with(".ssa") {
        "ass"
    } else if lower.ends_with(".vtt") {
        "vtt"
    } else {
        "srt"
    }
}

/// Validates and parses an HTTP/HTTPS base URL without embedded user credentials.
pub fn parse_base_url(raw: &str, provider: &str) -> Result<Url, CoreError> {
    let trimmed = raw.trim();
    let url = Url::parse(trimmed)
        .map_err(|_| CoreError::invalid(format!("{provider}: invalid base URL")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(format!(
            "{provider}: base URL must use http or https"
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(format!(
            "{provider}: base URL must not contain credentials"
        )));
    }
    if url.host_str().is_none() {
        return Err(CoreError::invalid(format!(
            "{provider}: base URL is missing a host"
        )));
    }
    Ok(url)
}

/// Appends `endpoint_path` (such as `"/api/v1/subtitles"`) to `base`, preserving any
/// reverse-proxy path prefix on `base`.
pub fn endpoint_url(base: &Url, provider: &str, endpoint_path: &str) -> Result<Url, CoreError> {
    let mut url = base.clone();
    let prefix = url.path().trim_end_matches('/');
    let suffix = endpoint_path.trim_start_matches('/');
    let combined = if prefix.is_empty() {
        format!("/{suffix}")
    } else {
        format!("{prefix}/{suffix}")
    };
    url.set_path(&combined);
    url.set_query(None);
    url.set_fragment(None);
    if url.host_str().is_none() {
        return Err(CoreError::permanent(format!(
            "{provider}: could not construct endpoint URL"
        )));
    }
    Ok(url)
}

/// Scrubs any occurrence of `secret` from `text` so API keys never leak in logs or errors.
pub fn redact_secret(text: &str, secret: Option<&str>) -> String {
    let Some(secret) = secret.map(str::trim).filter(|s| !s.is_empty()) else {
        return text.to_owned();
    };
    text.replace(secret, "[REDACTED]")
}

/// Maps non-2xx HTTP status codes into [`CoreError`] classes without leaking secrets.
pub fn map_http_error(
    provider: &str,
    status: StatusCode,
    headers: &header::HeaderMap,
    detail: Option<&str>,
    secret: Option<&str>,
) -> CoreError {
    let clean_detail = detail
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| redact_secret(d, secret));
    let code = status.as_u16();
    match code {
        401 | 403 => CoreError::auth(match clean_detail {
            Some(msg) => format!("{provider}: authentication rejected (HTTP {code}: {msg})"),
            None => format!("{provider}: authentication rejected (HTTP {code})"),
        }),
        404 => CoreError::not_found(format!(
            "{provider}: subtitle resource not found (HTTP 404)"
        )),
        429 => {
            let retry_after = parse_retry_after(headers).unwrap_or(DEFAULT_RETRY_AFTER);
            CoreError::rate_limited(
                retry_after,
                format!("{provider}: rate limit exceeded (HTTP 429)"),
            )
        }
        500..=599 => CoreError::transient(format!("{provider}: upstream error (HTTP {code})")),
        400..=499 => CoreError::invalid(match clean_detail {
            Some(msg) => format!("{provider}: request rejected (HTTP {code}: {msg})"),
            None => format!("{provider}: request rejected (HTTP {code})"),
        }),
        _ => CoreError::unavailable(format!("{provider}: unexpected HTTP {code}")),
    }
}

fn parse_retry_after(headers: &header::HeaderMap) -> Option<Duration> {
    let raw = headers.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    let secs: u64 = raw.parse().ok()?;
    Some(Duration::from_secs(secs.clamp(1, 3_600)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ErrorClass;

    #[test]
    fn normalizes_vietnamese_and_english_codes() {
        assert_eq!(normalize_lang("vi").as_deref(), Some("vi"));
        assert_eq!(normalize_lang("VIE").as_deref(), Some("vi"));
        assert_eq!(normalize_lang("Vietnamese").as_deref(), Some("vi"));
        assert_eq!(normalize_lang("Tiếng Việt").as_deref(), Some("vi"));
        assert_eq!(normalize_lang("en").as_deref(), Some("en"));
        assert_eq!(normalize_lang("ENG").as_deref(), Some("en"));
        assert_eq!(normalize_lang("English").as_deref(), Some("en"));
        assert_eq!(normalize_lang("en-US").as_deref(), Some("en"));

        let langs = vec!["Vietnamese".to_owned(), "vi".to_owned(), "ENG".to_owned()];
        assert_eq!(format_language_list(&langs, false), "vi,en");
        assert_eq!(format_language_list(&langs, true), "VI,EN");
        assert_eq!(format_language_list(&[], false), "vi,en");
        assert_eq!(format_language_list(&[], true), "VI,EN");
    }

    #[test]
    fn encodes_and_decodes_episode_download_tokens() {
        let tag = EpisodeTag {
            season: 1,
            episode: 2,
        };
        let encoded = encode_download_id("/subtitle/123-456.zip", Some(tag));
        assert_eq!(encoded, "/subtitle/123-456.zip#S01E02");
        let (raw, parsed) = decode_download_id(&encoded);
        assert_eq!(raw, "/subtitle/123-456.zip");
        assert_eq!(parsed, Some(tag));

        let (plain, no_tag) = decode_download_id("987654");
        assert_eq!(plain, "987654");
        assert_eq!(no_tag, None);
    }

    #[test]
    fn normalizes_imdb_identifiers_and_redacts_secrets() {
        assert_eq!(normalize_imdb_tt("tt0137523").as_deref(), Some("tt0137523"));
        assert_eq!(normalize_imdb_tt("0137523").as_deref(), Some("tt0137523"));
        assert_eq!(
            normalize_imdb_numeric("tt0137523").as_deref(),
            Some("137523")
        );
        assert_eq!(normalize_imdb_tt("not-an-id"), None);

        let err = map_http_error(
            "subdl",
            StatusCode::UNAUTHORIZED,
            &header::HeaderMap::new(),
            Some("bad key SUPER_SECRET_999"),
            Some("SUPER_SECRET_999"),
        );
        assert_eq!(err.class(), &ErrorClass::Auth);
        assert!(!err.message().contains("SUPER_SECRET_999"));
        assert!(err.message().contains("[REDACTED]"));
    }
}
