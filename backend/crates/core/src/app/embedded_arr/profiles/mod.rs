//! Quality profiles, custom format / Vietnamese language weights, source-tier
//! ranking (`FshareVip > CachedDebrid > DirectHttp > NativeTorrent`), and
//! deterministic single-best-edition release judging.

mod judge;
#[cfg(test)]
mod tests;

pub use judge::{
    evaluate_candidate, evaluate_candidate_with_runtime, explain_candidate_verdict,
    pick_best_candidate, pick_best_candidate_with_runtime, Blocklist, CandidateSelection,
    CandidateVerdict, InstalledFile, JudgeReason, SelectedCandidate,
};

use std::fmt;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

use crate::domain::locator::Locator;
use crate::domain::release::{
    normalize_vietnamese, smart_parse, CacheState, ParsedMedia, QualityResolution, QualitySource,
    Release, ReleaseCandidate, Resolution, TokenType,
};
use crate::ports::library::QualityProfile;

/// Acquisition source priority tier, ordered lowest to highest:
/// `NativeTorrent < DirectHttp < CachedDebrid < FshareVip`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceTier {
    /// Embedded BitTorrent (`librqbit`) — fallback when no VIP/debrid/HTTP link exists.
    NativeTorrent = 1,
    /// Direct HTTP / DDL link (non-Fshare, non-debrid).
    DirectHttp = 2,
    /// Instant cached debrid download (TorBox cached torrent or debrid item).
    CachedDebrid = 3,
    /// Fshare VIP hosted link — highest priority source tier.
    FshareVip = 4,
}

impl SourceTier {
    /// Stable display label for audit trails.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FshareVip => "fshare_vip",
            Self::CachedDebrid => "cached_debrid",
            Self::DirectHttp => "direct_http",
            Self::NativeTorrent => "native_torrent",
        }
    }

    /// Score bonus enforcing `FshareVip > CachedDebrid > DirectHttp > NativeTorrent`.
    pub fn bonus_points(self) -> i32 {
        match self {
            Self::FshareVip => 45,
            Self::CachedDebrid => 30,
            Self::DirectHttp => 15,
            Self::NativeTorrent => 0,
        }
    }

    /// True when the source downloads via segmented HTTP rather than P2P swarm.
    pub fn is_direct_or_debrid(self) -> bool {
        !matches!(self, Self::NativeTorrent)
    }

    /// Classifies a [`ReleaseCandidate`] into its [`SourceTier`].
    pub fn from_candidate(candidate: &ReleaseCandidate) -> Self {
        match &candidate.locator {
            Locator::HostedFile { url } | Locator::HostedFolder { url } => {
                if is_fshare_host(url.expose()) || is_fshare_source(candidate.source.as_str()) {
                    Self::FshareVip
                } else if matches!(candidate.cache, CacheState::Cached { .. })
                    || is_debrid_source(candidate.source.as_str())
                {
                    Self::CachedDebrid
                } else {
                    Self::DirectHttp
                }
            }
            Locator::DebridItem { .. } => Self::CachedDebrid,
            Locator::Stream { .. } => Self::DirectHttp,
            Locator::Torrent { .. } => {
                if matches!(candidate.cache, CacheState::Cached { .. }) {
                    Self::CachedDebrid
                } else {
                    Self::NativeTorrent
                }
            }
        }
    }
}

impl fmt::Display for SourceTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn is_fshare_host(raw_url: &str) -> bool {
    let after_scheme = raw_url.split_once("://").map_or(raw_url, |(_, rest)| rest);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "fshare.vn" || host.ends_with(".fshare.vn")
}

fn is_fshare_source(source_id: &str) -> bool {
    let lower = source_id.trim().to_ascii_lowercase();
    lower == "fshare" || lower.starts_with("fshare-") || lower.starts_with("fshare_")
}

fn is_debrid_source(source_id: &str) -> bool {
    let lower = source_id.trim().to_ascii_lowercase();
    lower.contains("torbox") || lower.contains("debrid")
}

/// Ordered quality ladder from `CAM` up to `Remux-2160p`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QualityRung {
    Cam = 1,
    Telesync = 2,
    Sdtv = 3,
    Dvd = 4,
    WebRip480p = 5,
    WebDl480p = 6,
    Bluray480p = 7,
    Hdtv720p = 8,
    WebRip720p = 9,
    WebDl720p = 10,
    Bluray720p = 11,
    Hdtv1080p = 12,
    WebRip1080p = 13,
    WebDl1080p = 14,
    Bluray1080p = 15,
    Remux1080p = 16,
    Hdtv2160p = 17,
    WebRip2160p = 18,
    WebDl2160p = 19,
    Bluray2160p = 20,
    Remux2160p = 21,
}

impl QualityRung {
    /// Every supported rung in strictly ascending order (`CAM`..`Remux-2160p`).
    pub const ALL: [Self; 21] = [
        Self::Cam,
        Self::Telesync,
        Self::Sdtv,
        Self::Dvd,
        Self::WebRip480p,
        Self::WebDl480p,
        Self::Bluray480p,
        Self::Hdtv720p,
        Self::WebRip720p,
        Self::WebDl720p,
        Self::Bluray720p,
        Self::Hdtv1080p,
        Self::WebRip1080p,
        Self::WebDl1080p,
        Self::Bluray1080p,
        Self::Remux1080p,
        Self::Hdtv2160p,
        Self::WebRip2160p,
        Self::WebDl2160p,
        Self::Bluray2160p,
        Self::Remux2160p,
    ];

    /// Canonical *arr-compatible quality name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cam => "CAM",
            Self::Telesync => "TELESYNC",
            Self::Sdtv => "SDTV",
            Self::Dvd => "DVD",
            Self::WebRip480p => "WEBRip-480p",
            Self::WebDl480p => "WEB-DL-480p",
            Self::Bluray480p => "Bluray-480p",
            Self::Hdtv720p => "HDTV-720p",
            Self::WebRip720p => "WEBRip-720p",
            Self::WebDl720p => "WEB-DL-720p",
            Self::Bluray720p => "Bluray-720p",
            Self::Hdtv1080p => "HDTV-1080p",
            Self::WebRip1080p => "WEBRip-1080p",
            Self::WebDl1080p => "WEB-DL-1080p",
            Self::Bluray1080p => "Bluray-1080p",
            Self::Remux1080p => "Remux-1080p",
            Self::Hdtv2160p => "HDTV-2160p",
            Self::WebRip2160p => "WEBRip-2160p",
            Self::WebDl2160p => "WEB-DL-2160p",
            Self::Bluray2160p => "Bluray-2160p",
            Self::Remux2160p => "Remux-2160p",
        }
    }

    /// Base quality score points for this rung (`10`..`195`).
    pub fn base_points(self) -> i32 {
        match self {
            Self::Cam => 10,
            Self::Telesync => 15,
            Self::Sdtv => 20,
            Self::Dvd => 35,
            Self::WebRip480p => 40,
            Self::WebDl480p => 45,
            Self::Bluray480p => 55,
            Self::Hdtv720p => 75,
            Self::WebRip720p => 95,
            Self::WebDl720p => 100,
            Self::Bluray720p => 110,
            Self::Hdtv1080p => 115,
            Self::WebRip1080p => 125,
            Self::WebDl1080p => 130,
            Self::Bluray1080p => 140,
            Self::Remux1080p => 150,
            Self::Hdtv2160p => 155,
            Self::WebRip2160p => 165,
            Self::WebDl2160p => 170,
            Self::Bluray2160p => 180,
            Self::Remux2160p => 195,
        }
    }

    /// Parses canonical and common Radarr/Sonarr/SQLite quality spellings.
    pub fn parse_flexible(raw: &str) -> Option<Self> {
        let norm: String = raw
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        parse_sd_rung(&norm)
            .or_else(|| parse_720p_rung(&norm))
            .or_else(|| parse_1080p_rung(&norm))
            .or_else(|| parse_2160p_rung(&norm))
    }

    /// Maps a [`ParsedMedia`] (with optional fallback [`Release`] fields) to a rung.
    pub fn from_parsed(parsed: &ParsedMedia, release: Option<&Release>) -> Option<Self> {
        let mut attrs = parsed.quality_attributes();
        if attrs.resolution.is_none() {
            attrs.resolution = detect_resolution_fallback(&parsed.original)
                .or_else(|| release.and_then(|r| r.resolution).map(resolution_label));
        }
        if attrs.source.is_none() {
            attrs.source = release.and_then(|r| r.source.clone());
        }
        if attrs.resolution.is_none() && attrs.source.is_none() {
            return None;
        }
        let source = attrs.source_enum();
        let res = attrs.resolution_enum();
        Some(map_source_and_resolution(source, res))
    }
}

fn detect_resolution_fallback(raw_name: &str) -> Option<String> {
    for part in raw_name.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = part.to_ascii_lowercase();
        match lower.as_str() {
            "2160p" | "4k" | "uhd" => return Some("2160p".to_owned()),
            "1080p" | "1080i" | "fhd" => return Some("1080p".to_owned()),
            "720p" | "hd" => return Some("720p".to_owned()),
            "576p" | "480p" | "360p" => return Some("480p".to_owned()),
            _ => {}
        }
    }
    None
}

fn parse_sd_rung(norm: &str) -> Option<QualityRung> {
    match norm {
        "cam" | "camrip" => Some(QualityRung::Cam),
        "telesync" | "ts" | "telecine" | "tc" | "hdcam" | "screener" | "scr" => {
            Some(QualityRung::Telesync)
        }
        "sdtv" | "hdtv480p" | "pdtv" | "tvrip" => Some(QualityRung::Sdtv),
        "dvd" | "dvdrip" | "sddvd" | "dvd480p" => Some(QualityRung::Dvd),
        "webrip480p" | "webrip576p" | "480pwebrip" => Some(QualityRung::WebRip480p),
        "webdl480p" | "web480p" | "480pwebdl" | "480pweb" | "480p" => Some(QualityRung::WebDl480p),
        "bluray480p" | "bdrip480p" | "bluray576p" | "480pbluray" => Some(QualityRung::Bluray480p),
        _ => None,
    }
}

fn parse_720p_rung(norm: &str) -> Option<QualityRung> {
    match norm {
        "hdtv720p" | "720ptv" | "720phdtv" => Some(QualityRung::Hdtv720p),
        "webrip720p" | "720pwebrip" => Some(QualityRung::WebRip720p),
        "webdl720p" | "web720p" | "720pwebdl" | "720pweb" | "720p" => Some(QualityRung::WebDl720p),
        "bluray720p" | "bdrip720p" | "brrip720p" | "720pbluray" | "remux720p" => {
            Some(QualityRung::Bluray720p)
        }
        _ => None,
    }
}

fn parse_1080p_rung(norm: &str) -> Option<QualityRung> {
    match norm {
        "hdtv1080p" | "1080ptv" | "1080phdtv" => Some(QualityRung::Hdtv1080p),
        "webrip1080p" | "1080pwebrip" => Some(QualityRung::WebRip1080p),
        "webdl1080p" | "web1080p" | "1080pwebdl" | "1080pweb" | "1080p" => {
            Some(QualityRung::WebDl1080p)
        }
        "bluray1080p" | "bdrip1080p" | "brrip1080p" | "1080pbluray" => {
            Some(QualityRung::Bluray1080p)
        }
        "remux1080p" | "1080premux" | "bluray1080premux" => Some(QualityRung::Remux1080p),
        _ => None,
    }
}

fn parse_2160p_rung(norm: &str) -> Option<QualityRung> {
    match norm {
        "hdtv2160p" | "2160ptv" | "2160phdtv" | "hdtv4k" => Some(QualityRung::Hdtv2160p),
        "webrip2160p" | "2160pwebrip" | "webrip4k" => Some(QualityRung::WebRip2160p),
        "webdl2160p" | "web2160p" | "2160pwebdl" | "2160pweb" | "webdl4k" | "2160p" | "4k"
        | "uhd" => Some(QualityRung::WebDl2160p),
        "bluray2160p" | "2160pbluray" | "bluray4k" | "uhdbluray" => Some(QualityRung::Bluray2160p),
        "remux2160p" | "2160premux" | "bluray2160premux" | "remux4k" | "4kremux" => {
            Some(QualityRung::Remux2160p)
        }
        _ => None,
    }
}

fn resolution_label(res: Resolution) -> String {
    match res {
        Resolution::Sd => "480p".to_owned(),
        Resolution::Hd720 => "720p".to_owned(),
        Resolution::Hd1080 => "1080p".to_owned(),
        Resolution::Uhd2160 => "2160p".to_owned(),
    }
}

fn map_source_and_resolution(source: QualitySource, res: QualityResolution) -> QualityRung {
    // Theatrical camcorders/screeners and DVDs never promote to HD/UHD rungs.
    match source {
        QualitySource::Cam => return QualityRung::Cam,
        QualitySource::Ts => return QualityRung::Telesync,
        QualitySource::DvdRip => return QualityRung::Dvd,
        _ => {}
    }
    match (res, source) {
        (QualityResolution::Sd, QualitySource::Hdtv) => QualityRung::Sdtv,
        (QualityResolution::Sd, QualitySource::WebDl) => QualityRung::WebDl480p,
        (
            QualityResolution::Sd,
            QualitySource::BdRip | QualitySource::BluRay | QualitySource::Remux,
        ) => QualityRung::Bluray480p,
        (QualityResolution::Sd, _) => QualityRung::WebRip480p,
        (QualityResolution::Hd, QualitySource::Hdtv) => QualityRung::Hdtv720p,
        (QualityResolution::Hd, QualitySource::WebDl) => QualityRung::WebDl720p,
        (
            QualityResolution::Hd,
            QualitySource::BdRip | QualitySource::BluRay | QualitySource::Remux,
        ) => QualityRung::Bluray720p,
        (QualityResolution::Hd, _) => QualityRung::WebRip720p,
        (QualityResolution::Fhd, QualitySource::Hdtv) => QualityRung::Hdtv1080p,
        (QualityResolution::Fhd, QualitySource::WebDl) => QualityRung::WebDl1080p,
        (QualityResolution::Fhd, QualitySource::BdRip | QualitySource::BluRay) => {
            QualityRung::Bluray1080p
        }
        (QualityResolution::Fhd, QualitySource::Remux) => QualityRung::Remux1080p,
        (QualityResolution::Fhd, _) => QualityRung::WebRip1080p,
        (QualityResolution::Uhd, QualitySource::Hdtv) => QualityRung::Hdtv2160p,
        (QualityResolution::Uhd, QualitySource::WebDl) => QualityRung::WebDl2160p,
        (QualityResolution::Uhd, QualitySource::BdRip | QualitySource::BluRay) => {
            QualityRung::Bluray2160p
        }
        (QualityResolution::Uhd, QualitySource::Remux) => QualityRung::Remux2160p,
        (QualityResolution::Uhd, _) => QualityRung::WebRip2160p,
    }
}

impl fmt::Display for QualityRung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for QualityRung {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for QualityRung {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse_flexible(&raw)
            .ok_or_else(|| de::Error::custom(format!("unknown quality rung: {raw}")))
    }
}

/// Customizable format/language weights stored inside [`ProfileRules`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CustomFormatWeights {
    #[serde(default)]
    pub viet_dub: i32,
    #[serde(default)]
    pub viet_sub: i32,
    #[serde(default, alias = "dv")]
    pub dolby_vision: i32,
    #[serde(default, alias = "hdr10plus")]
    pub hdr10_plus: i32,
    #[serde(default)]
    pub hdr: i32,
    #[serde(default)]
    pub av1: i32,
    #[serde(default)]
    pub hevc: i32,
    #[serde(default)]
    pub atmos: i32,
}

impl CustomFormatWeights {
    /// Evaluates detected traits and returns `(total_custom_score, matched_breakdown)`.
    pub fn score_traits(&self, traits: &ExtractedTraits) -> (i32, Vec<(&'static str, i32)>) {
        let mut total = 0;
        let mut breakdown = Vec::new();
        let mut add = |name: &'static str, enabled: bool, weight: i32| {
            if enabled && weight != 0 {
                total += weight;
                breakdown.push((name, weight));
            }
        };
        add("viet_dub", traits.viet_dub, self.viet_dub);
        add("viet_sub", traits.viet_sub, self.viet_sub);

        // Dynamic range is tiered so DV/HDR10+ do not double-count base HDR.
        if traits.dolby_vision {
            add("dolby_vision", true, self.dolby_vision);
        } else if traits.hdr10_plus {
            add("hdr10_plus", true, self.hdr10_plus);
        } else if traits.hdr {
            add("hdr", true, self.hdr);
        }

        if traits.av1 {
            add("av1", true, self.av1);
        } else if traits.hevc {
            add("hevc", true, self.hevc);
        }
        add("atmos", traits.atmos, self.atmos);
        (total, breakdown)
    }
}

/// Format, codec, localization, and group facts extracted from a release.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractedTraits {
    pub viet_dub: bool,
    pub viet_sub: bool,
    pub dolby_vision: bool,
    pub hdr10_plus: bool,
    pub hdr: bool,
    pub av1: bool,
    pub hevc: bool,
    pub atmos: bool,
    pub groups: Vec<String>,
}

impl ExtractedTraits {
    /// Extracts custom-format traits from [`ParsedMedia`] and optional [`Release`] fields.
    pub fn from_parsed(parsed: &ParsedMedia, release: Option<&Release>) -> Self {
        let mut out = Self {
            viet_dub: parsed.viet_dub,
            viet_sub: parsed.viet_sub,
            dolby_vision: parsed.dolby_vision,
            hdr10_plus: false,
            hdr: parsed.hdr,
            av1: false,
            hevc: false,
            atmos: false,
            groups: Vec::new(),
        };
        if let Some(codec) = parsed.video_codec.as_deref() {
            apply_video_codec(&mut out, codec);
        }
        if let Some(audio) = parsed.audio_codec.as_deref() {
            apply_audio_codec(&mut out, audio);
        }
        if let Some(group) = parsed.release_group.as_deref() {
            push_clean_group(&mut out.groups, group);
        }
        for token in &parsed.tokens {
            apply_classified_token(
                &mut out,
                &token.token_type,
                token.value.as_deref(),
                &token.text,
            );
        }
        apply_raw_name_hints(&mut out, &parsed.original);
        if let Some(rel) = release {
            apply_release_fallbacks(&mut out, rel);
        }
        out
    }
}

fn apply_raw_name_hints(out: &mut ExtractedTraits, raw_name: &str) {
    let folded = normalize_vietnamese(raw_name);
    let words: Vec<&str> = folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for pair in words.windows(2) {
        if let [a, b] = pair {
            if matches!(
                (*a, *b),
                ("long", "tieng") | ("thuyet", "minh") | ("viet", "dub")
            ) {
                out.viet_dub = true;
            } else if matches!((*a, *b), ("phu", "de") | ("sub", "viet") | ("viet", "sub")) {
                out.viet_sub = true;
            }
        }
    }
    if let Some(group) = extract_trailing_dash_group(raw_name) {
        push_clean_group(&mut out.groups, group);
    }
}

fn extract_trailing_dash_group(raw_name: &str) -> Option<&str> {
    let base = raw_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw_name)
        .trim();
    let stem = match base.rsplit_once('.') {
        Some((s, ext))
            if !s.is_empty()
                && ext.len() <= 5
                && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            s
        }
        _ => base,
    };
    let (before, tail) = stem.rsplit_once('-')?;
    if before.trim().is_empty() || tail.is_empty() {
        return None;
    }
    if !tail.chars().all(|c| c.is_ascii_alphanumeric()) || tail.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let compound_check = format!(
        "{}-{tail}",
        before
            .rsplit(['.', ' ', '_', '[', ']'])
            .next()
            .unwrap_or("")
    )
    .to_ascii_lowercase();
    if matches!(
        compound_check.as_str(),
        "web-dl" | "web-rip" | "blu-ray" | "dts-hd" | "dts-x" | "e-ac3" | "true-hd" | "10-bit"
    ) {
        return None;
    }
    Some(tail)
}

fn apply_video_codec(out: &mut ExtractedTraits, raw: &str) {
    let lower = raw.trim().to_ascii_lowercase();
    if lower == "av1" {
        out.av1 = true;
    } else if matches!(lower.as_str(), "hevc" | "x265" | "h265" | "h.265") {
        out.hevc = true;
    }
}

fn apply_audio_codec(out: &mut ExtractedTraits, raw: &str) {
    if raw.to_ascii_lowercase().contains("atmos") {
        out.atmos = true;
    }
}

fn apply_classified_token(
    out: &mut ExtractedTraits,
    token_type: &TokenType,
    val: Option<&str>,
    text: &str,
) {
    let probe = val.unwrap_or(text).to_ascii_lowercase();
    match token_type {
        TokenType::HDR => {
            if probe.contains("hdr10+") || probe.contains("hdr10plus") {
                out.hdr10_plus = true;
                out.hdr = true;
            } else if probe == "dv" || probe.contains("dolby") {
                out.dolby_vision = true;
            } else if probe.contains("hdr") {
                out.hdr = true;
            }
        }
        TokenType::VideoCodec => apply_video_codec(out, &probe),
        TokenType::AudioCodec => apply_audio_codec(out, &probe),
        TokenType::ReleaseGroup | TokenType::BracketGroup => {
            push_clean_group(&mut out.groups, val.unwrap_or(text));
        }
        _ => {}
    }
}

fn apply_release_fallbacks(out: &mut ExtractedTraits, rel: &Release) {
    if let Some(codec) = rel.codec.as_deref() {
        apply_video_codec(out, codec);
        apply_audio_codec(out, codec);
    }
    if let Some(group) = rel.group.as_deref() {
        push_clean_group(&mut out.groups, group);
    }
    for lang in &rel.languages {
        let lower = lang.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "vietdub" | "vi-dub" | "vie-dub") {
            out.viet_dub = true;
        } else if matches!(lower.as_str(), "vi" | "vie" | "vietsub" | "vietnamese") {
            out.viet_sub = true;
        }
    }
}

fn push_clean_group(groups: &mut Vec<String>, raw: &str) {
    let cleaned = raw
        .trim()
        .trim_start_matches('-')
        .trim_matches(['[', ']', '(', ')'])
        .trim();
    if !cleaned.is_empty() && !groups.iter().any(|g| g.eq_ignore_ascii_case(cleaned)) {
        groups.push(cleaned.to_owned());
    }
}

/// One specification clause inside a multi-clause TRaSH Guides [`CustomFormatRule`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomFormatClause {
    /// Case-insensitive regular expression evaluated against the release title.
    pub pattern: String,
    /// When true, this clause matches only when `pattern` is absent.
    #[serde(default)]
    pub negate: bool,
    /// In Radarr/Sonarr/TRaSH semantics, `required: true` means this clause must match for
    /// the parent [`CustomFormatRule`] to match; when `false`, at least one optional clause
    /// in the rule must match.
    #[serde(default)]
    pub required: bool,
}

/// One TRaSH Guides / user-defined custom format regex rule inside [`ProfileRules`] (ADR 0020 P0.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomFormatRule {
    /// Stable slug or TRaSH `trash_id`.
    pub id: String,
    /// Human-readable rule label (e.g. `"DV (WEBDL)"`, `"LQ (Release Title)"`, `"Anime BD Tier 01"`).
    pub name: String,
    /// Case-insensitive regular expression evaluated against the release title (single-clause rules).
    #[serde(default)]
    pub pattern: String,
    /// When true, the single-clause rule matches only when `pattern` is absent.
    #[serde(default)]
    pub negate: bool,
    /// When true on the top-level rule, candidates failing this rule are hard-rejected by the profile.
    #[serde(default)]
    pub required: bool,
    /// Score delta applied once when the rule matches (may be negative, e.g. `-10000` for unwanted groups).
    #[serde(default)]
    pub score: i32,
    /// Optional multi-specification clauses (Radarr/Sonarr/TRaSH Custom Format semantics).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clauses: Vec<CustomFormatClause>,
}

impl CustomFormatRule {
    /// Verifies that `pattern` compiles under the profile judge's bounded case-insensitive regex engine.
    pub fn validate_pattern(pattern: &str) -> Result<(), String> {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return Err("regex pattern must not be empty".to_owned());
        }
        regex::RegexBuilder::new(trimmed)
            .case_insensitive(true)
            .size_limit(1 << 20)
            .build()
            .map(|_| ())
            .map_err(|err| err.to_string())
    }
}

/// Quality profile rule set (`quality_profiles.rules_json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileRules {
    #[serde(default)]
    pub name: String,
    #[serde(
        default = "default_standard_1080p_rungs",
        alias = "items",
        alias = "qualities"
    )]
    pub allowed_qualities: Vec<QualityRung>,
    #[serde(default = "default_cutoff_quality", alias = "cutoff")]
    pub cutoff_quality: QualityRung,
    #[serde(default = "default_true")]
    pub upgrade_allowed: bool,
    #[serde(default)]
    pub min_custom_score: i32,
    #[serde(default)]
    pub cutoff_custom_score: Option<i32>,
    #[serde(default = "default_upgrade_delta")]
    pub min_upgrade_custom_score_delta: i32,
    #[serde(default, alias = "weights")]
    pub custom_weights: CustomFormatWeights,
    #[serde(default)]
    pub custom_formats: Vec<CustomFormatRule>,
    #[serde(default)]
    pub blocked_groups: Vec<String>,
    #[serde(default, alias = "min_mib_per_minute")]
    pub min_mib_per_min: Option<f64>,
    #[serde(default, alias = "max_mib_per_minute")]
    pub max_mib_per_min: Option<f64>,
    #[serde(default)]
    pub torrent_hold_seconds: u64,
}

fn default_true() -> bool {
    true
}

fn default_cutoff_quality() -> QualityRung {
    QualityRung::WebDl1080p
}

fn default_upgrade_delta() -> i32 {
    10
}

fn default_standard_1080p_rungs() -> Vec<QualityRung> {
    vec![
        QualityRung::Hdtv720p,
        QualityRung::WebRip720p,
        QualityRung::WebDl720p,
        QualityRung::Bluray720p,
        QualityRung::Hdtv1080p,
        QualityRung::WebRip1080p,
        QualityRung::WebDl1080p,
        QualityRung::Bluray1080p,
        QualityRung::Remux1080p,
    ]
}

impl Default for ProfileRules {
    fn default() -> Self {
        Self::standard_1080p()
    }
}

impl ProfileRules {
    /// Built-in preset 1: `Standard 1080p`.
    pub fn standard_1080p() -> Self {
        Self {
            name: "Standard 1080p".to_owned(),
            allowed_qualities: default_standard_1080p_rungs(),
            cutoff_quality: QualityRung::WebDl1080p,
            upgrade_allowed: true,
            min_custom_score: 0,
            cutoff_custom_score: None,
            min_upgrade_custom_score_delta: 10,
            custom_weights: CustomFormatWeights {
                viet_dub: 0,
                viet_sub: 0,
                dolby_vision: 15,
                hdr10_plus: 12,
                hdr: 10,
                av1: 10,
                hevc: 10,
                atmos: 10,
            },
            custom_formats: Vec::new(),
            blocked_groups: Vec::new(),
            min_mib_per_min: Some(1.5),
            max_mib_per_min: Some(800.0),
            torrent_hold_seconds: 0,
        }
    }

    /// Built-in preset 2: `Ultra-HD 4K`.
    pub fn ultra_hd_4k() -> Self {
        Self {
            name: "Ultra-HD 4K".to_owned(),
            allowed_qualities: vec![
                QualityRung::Hdtv1080p,
                QualityRung::WebRip1080p,
                QualityRung::WebDl1080p,
                QualityRung::Bluray1080p,
                QualityRung::Remux1080p,
                QualityRung::Hdtv2160p,
                QualityRung::WebRip2160p,
                QualityRung::WebDl2160p,
                QualityRung::Bluray2160p,
                QualityRung::Remux2160p,
            ],
            cutoff_quality: QualityRung::WebDl2160p,
            upgrade_allowed: true,
            min_custom_score: 0,
            cutoff_custom_score: None,
            min_upgrade_custom_score_delta: 10,
            custom_weights: CustomFormatWeights {
                viet_dub: 0,
                viet_sub: 0,
                dolby_vision: 50,
                hdr10_plus: 40,
                hdr: 30,
                av1: 15,
                hevc: 15,
                atmos: 20,
            },
            custom_formats: Vec::new(),
            blocked_groups: Vec::new(),
            min_mib_per_min: Some(3.0),
            max_mib_per_min: Some(2000.0),
            torrent_hold_seconds: 0,
        }
    }

    /// Built-in preset 3: `Vietnamese VIP Preferred` (`VietDub +100`, `VietSub +80`, `DV +50`, `HDR +30`).
    pub fn vietnamese_vip_preferred() -> Self {
        Self {
            name: "Vietnamese VIP Preferred".to_owned(),
            allowed_qualities: vec![
                QualityRung::Hdtv720p,
                QualityRung::WebRip720p,
                QualityRung::WebDl720p,
                QualityRung::Bluray720p,
                QualityRung::Hdtv1080p,
                QualityRung::WebRip1080p,
                QualityRung::WebDl1080p,
                QualityRung::Bluray1080p,
                QualityRung::Remux1080p,
                QualityRung::Hdtv2160p,
                QualityRung::WebRip2160p,
                QualityRung::WebDl2160p,
                QualityRung::Bluray2160p,
                QualityRung::Remux2160p,
            ],
            cutoff_quality: QualityRung::WebDl1080p,
            upgrade_allowed: true,
            min_custom_score: 0,
            cutoff_custom_score: Some(80),
            min_upgrade_custom_score_delta: 10,
            custom_weights: CustomFormatWeights {
                viet_dub: 100,
                viet_sub: 80,
                dolby_vision: 50,
                hdr10_plus: 40,
                hdr: 30,
                av1: 10,
                hevc: 10,
                atmos: 15,
            },
            custom_formats: Vec::new(),
            blocked_groups: Vec::new(),
            min_mib_per_min: Some(1.5),
            max_mib_per_min: Some(2000.0),
            torrent_hold_seconds: 0,
        }
    }

    /// All 3 built-in default presets.
    pub fn default_presets() -> [Self; 3] {
        [
            Self::standard_1080p(),
            Self::ultra_hd_4k(),
            Self::vietnamese_vip_preferred(),
        ]
    }

    /// Looks up one of the 3 built-in presets by case-insensitive name.
    pub fn preset_by_name(name: &str) -> Option<Self> {
        let trimmed = name.trim();
        Self::default_presets()
            .into_iter()
            .find(|preset| preset.name.eq_ignore_ascii_case(trimmed))
    }

    /// Deserializes `quality_profiles.rules_json`, accepting both nested
    /// `custom_weights` and flat top-level weight keys if seeded directly in SQL.
    pub fn from_rules_json(rules_json: &str) -> Result<Self, serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(rules_json)?;
        let mut rules: Self = serde_json::from_value(value.clone())?;
        if value.get("custom_weights").is_none() && value.get("weights").is_none() {
            apply_flat_weight_overrides(&mut rules.custom_weights, &value);
        }
        Ok(rules)
    }

    /// Projects this rule set into the port [`QualityProfile`] summary struct.
    pub fn to_quality_profile(&self, id: i64) -> QualityProfile {
        QualityProfile {
            id,
            name: self.name.clone(),
            items: self
                .allowed_qualities
                .iter()
                .map(|q| q.as_str().to_owned())
                .collect(),
        }
    }

    /// Position of `rung` inside `allowed_qualities` (`None` if disallowed).
    pub fn rung_position(&self, rung: QualityRung) -> Option<usize> {
        self.allowed_qualities.iter().position(|&item| item == rung)
    }

    /// Comparative rank of `rung` according to this profile's ordered ladder.
    pub(crate) fn effective_rung_order(&self, rung: QualityRung) -> (bool, usize) {
        match self.rung_position(rung) {
            Some(idx) => (true, idx),
            None => (false, rung as usize),
        }
    }

    /// True when `current` already satisfies both `cutoff_quality` and `cutoff_custom_score`.
    pub fn is_cutoff_met(&self, current: &InstalledFile) -> bool {
        let quality_met = match (
            self.rung_position(current.quality),
            self.rung_position(self.cutoff_quality),
        ) {
            (Some(cur_idx), Some(cut_idx)) => cur_idx >= cut_idx,
            (Some(_), None) | (None, _) => current.quality >= self.cutoff_quality,
        };
        let custom_met = self
            .cutoff_custom_score
            .is_none_or(|cutoff_score| current.custom_format_score >= cutoff_score);
        quality_met && custom_met
    }

    /// Computes custom format score for a release title under this profile's weights & regex rules.
    pub fn score_release_name(&self, release_name: &str) -> i32 {
        let parsed = smart_parse(release_name);
        let traits = ExtractedTraits::from_parsed(&parsed, None);
        let base = self.custom_weights.score_traits(&traits).0;
        let (extra, _, _) = self.score_custom_rules(release_name);
        base.saturating_add(extra)
    }

    /// Evaluates configured [`CustomFormatRule`] regex entries against `release_name`.
    /// Returns `(score_sum, matched_breakdown, missing_required_names)`.
    pub fn score_custom_rules(&self, release_name: &str) -> (i32, Vec<(String, i32)>, Vec<String>) {
        let mut total: i32 = 0;
        let mut matched = Vec::new();
        let mut missing_required = Vec::new();
        for rule in &self.custom_formats {
            let Some(effective_hit) = evaluate_custom_format_rule(rule, release_name) else {
                continue;
            };
            if effective_hit {
                if rule.score != 0 {
                    total = total.saturating_add(rule.score);
                    matched.push((rule.name.clone(), rule.score));
                }
            } else if rule.required {
                missing_required.push(rule.name.clone());
            }
        }
        (total, matched, missing_required)
    }
}

fn eval_regex_clause(pattern: &str, negate: bool, release_name: &str) -> Option<bool> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return None;
    }
    let re = regex::RegexBuilder::new(trimmed)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
        .ok()?;
    let raw_hit = re.is_match(release_name);
    Some(if negate { !raw_hit } else { raw_hit })
}

fn evaluate_custom_format_rule(rule: &CustomFormatRule, release_name: &str) -> Option<bool> {
    if rule.clauses.is_empty() {
        return eval_regex_clause(&rule.pattern, rule.negate, release_name);
    }
    let mut has_valid_clause = false;
    let mut all_required_matched = true;
    let mut has_optional = false;
    let mut any_optional_matched = false;
    for clause in &rule.clauses {
        let hit = eval_regex_clause(&clause.pattern, clause.negate, release_name)?;
        has_valid_clause = true;
        if clause.required {
            if !hit {
                all_required_matched = false;
            }
        } else {
            has_optional = true;
            if hit {
                any_optional_matched = true;
            }
        }
    }
    if !has_valid_clause {
        return None;
    }
    Some(all_required_matched && (!has_optional || any_optional_matched))
}

fn apply_flat_weight_overrides(weights: &mut CustomFormatWeights, obj: &serde_json::Value) {
    let read_i32 = |key: &str| {
        obj.get(key)
            .and_then(serde_json::Value::as_i64)
            .map(|v| v as i32)
    };
    if let Some(v) = read_i32("viet_dub") {
        weights.viet_dub = v;
    }
    if let Some(v) = read_i32("viet_sub") {
        weights.viet_sub = v;
    }
    if let Some(v) = read_i32("dolby_vision").or_else(|| read_i32("dv")) {
        weights.dolby_vision = v;
    }
    if let Some(v) = read_i32("hdr10_plus").or_else(|| read_i32("hdr10plus")) {
        weights.hdr10_plus = v;
    }
    if let Some(v) = read_i32("hdr") {
        weights.hdr = v;
    }
    if let Some(v) = read_i32("av1") {
        weights.av1 = v;
    }
    if let Some(v) = read_i32("hevc") {
        weights.hevc = v;
    }
    if let Some(v) = read_i32("atmos") {
        weights.atmos = v;
    }
}
