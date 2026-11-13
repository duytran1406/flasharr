//! Tokenization and classification of release names.
//!
//! Ported from `utils/smart_tokenizer.rs:14-613` (the tokenize/classify half;
//! `smart_parse` itself is in `parse.rs`).

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// What a token was recognised as.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenType {
    // High priority - easy to identify
    Extension,
    Year,
    SeasonEpisode,
    Episode,
    Season,

    // Medium priority - known vocabulary
    Resolution,
    Source,
    VideoCodec,
    AudioCodec,
    AudioChannels,
    BitDepth,
    HDR,

    // Language/Localization
    VietDub,
    VietSub,
    Language,

    // Structural
    ReleaseGroup,
    BracketGroup,

    // Fallback
    Title,
    Unknown,
}

/// One token with its classification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifiedToken {
    pub text: String,
    pub token_type: TokenType,
    pub value: Option<String>,
    pub position: usize,
}

static EXTENSION_RE: OnceLock<Regex> = OnceLock::new();
static YEAR_RE: OnceLock<Regex> = OnceLock::new();
static SE_RE: OnceLock<Regex> = OnceLock::new();
static SEASON_RE: OnceLock<Regex> = OnceLock::new();
static EPISODE_RE: OnceLock<Regex> = OnceLock::new();
static RESOLUTION_RE: OnceLock<Regex> = OnceLock::new();
static SOURCE_RE: OnceLock<Regex> = OnceLock::new();
static VIDEO_CODEC_RE: OnceLock<Regex> = OnceLock::new();
static AUDIO_CODEC_RE: OnceLock<Regex> = OnceLock::new();
static AUDIO_CHANNELS_RE: OnceLock<Regex> = OnceLock::new();
static BIT_DEPTH_RE: OnceLock<Regex> = OnceLock::new();
static HDR_RE: OnceLock<Regex> = OnceLock::new();
static VIETDUB_RE: OnceLock<Regex> = OnceLock::new();
static VIETSUB_RE: OnceLock<Regex> = OnceLock::new();
static LANGUAGE_RE: OnceLock<Regex> = OnceLock::new();
static BRACKET_RE: OnceLock<Regex> = OnceLock::new();
static RELEASE_GROUP_RE: OnceLock<Regex> = OnceLock::new();

fn classifiers() -> Vec<(TokenType, &'static Regex)> {
    vec![
        // High priority patterns
        (TokenType::Extension, EXTENSION_RE.get_or_init(||
            Regex::new(r"(?i)^(mkv|mp4|avi|mov|wmv|flv|webm|ts|m2ts|m4v|iso|rar|zip|7z)$").unwrap())),
        (TokenType::SeasonEpisode, SE_RE.get_or_init(||
            Regex::new(r"(?i)^S(\d{1,2})E(\d{1,4})$").unwrap())),
        (TokenType::Season, SEASON_RE.get_or_init(||
            Regex::new(r"(?i)^(?:S(\d{1,2})|Season\s*(\d{1,2}))$").unwrap())),
        (TokenType::Episode, EPISODE_RE.get_or_init(||
            Regex::new(r"(?i)^(?:E\s*(\d{1,4})|EP\s*(\d{1,4})|Tap\s*(\d{1,4})|Chapter\s*(\d{1,4})|Ep\s*(\d{1,4}))$").unwrap())),
        (TokenType::Year, YEAR_RE.get_or_init(||
            Regex::new(r"^(19[2-9]\d|20[0-4]\d)$").unwrap())),

        // Resolution
        (TokenType::Resolution, RESOLUTION_RE.get_or_init(||
            Regex::new(r"(?i)^(2160p|4k|uhd|1080p|1080i|720p|576p|480p|360p|fhd|hd)$").unwrap())),

        // Source
        (TokenType::Source, SOURCE_RE.get_or_init(||
            Regex::new(r"(?i)^(bluray|blu-ray|bdrip|brrip|bd25|bd50|web-dl|webdl|webrip|web-rip|hdtv|pdtv|tvrip|dvdrip|dvd|remux|cam|ts|tc|hdcam|webscreener|screener|scr|webscr)$").unwrap())),

        // Video Codec
        (TokenType::VideoCodec, VIDEO_CODEC_RE.get_or_init(||
            Regex::new(r"(?i)^(x265|x264|hevc|avc|h\.?265|h\.?264|mpeg-?2|mpeg-?4|xvid|divx|vp9|av1)$").unwrap())),

        // Audio Codec
        (TokenType::AudioCodec, AUDIO_CODEC_RE.get_or_init(||
            Regex::new(r"(?i)^(aac.*|ac3|dts|dts-hd|dtshd|dts-x|truehd|atmos|eac3|dd\+?|ddp|flac|mp3|opus)$").unwrap())),

        // Audio Channels
        (TokenType::AudioChannels, AUDIO_CHANNELS_RE.get_or_init(||
            Regex::new(r"^([257]\.[01])$").unwrap())),

        // Bit Depth
        (TokenType::BitDepth, BIT_DEPTH_RE.get_or_init(||
            Regex::new(r"(?i)^(10bit|10-bit|12bit|12-bit|8bit)$").unwrap())),

        // HDR
        (TokenType::HDR, HDR_RE.get_or_init(||
            Regex::new(r"(?i)^(hdr|hdr10|hdr10\+|dv|dolby\s*vision|sdr)$").unwrap())),

        // Vietnamese Audio
        (TokenType::VietDub, VIETDUB_RE.get_or_init(||
            Regex::new(r"(?i)^(lồng\s*tiếng|long\s*tieng|thuyết\s*minh|thuyet\s*minh|vietdub|vie\.?dub|tmph|tvp|tmpd|tm|lt)$").unwrap())),

        // Vietnamese Subtitles
        (TokenType::VietSub, VIETSUB_RE.get_or_init(||
            Regex::new(r"(?i)^(vietsub|sub\s*viet|phụ\s*đề|phu\s*de|vs)$").unwrap())),

        // Language codes
        (TokenType::Language, LANGUAGE_RE.get_or_init(||
            Regex::new(r"(?i)^(vie|eng|jpn|kor|chi|chn|tha|vn|dub|dual)$").unwrap())),

        // Release group (must start with dash, e.g. -GROUP)
        (TokenType::ReleaseGroup, RELEASE_GROUP_RE.get_or_init(||
            Regex::new(r"^-[A-Za-z0-9]+$").unwrap())),
    ]
}

/// Tokenize a filename into individual parts.
pub fn tokenize(filename: &str) -> Vec<String> {
    // Step 1: Remove extension first and track it
    let (name, ext) = split_extension(filename);

    // Step 2: Extract bracketed groups first [Group], (Group), 【Group】
    let bracket_re =
        BRACKET_RE.get_or_init(|| Regex::new(r"\[([^\]]+)\]|\(([^\)]+)\)|【([^】]+)】").unwrap());

    let mut tokens = Vec::new();
    let mut last_end = 0;

    for caps in bracket_re.captures_iter(&name) {
        // Group 0 always exists on a match.
        let m = match caps.get(0) {
            Some(m) => m,
            None => continue,
        };

        // Tokenize content before this bracket
        let before = &name[last_end..m.start()];
        tokens.extend(split_by_separators(before));

        // Add the bracket content as a single token (without brackets)
        if let Some(inner) = caps.get(1).or(caps.get(2)).or(caps.get(3)) {
            tokens.push(format!("[{}]", inner.as_str()));
        }

        last_end = m.end();
    }

    // Tokenize remaining content
    let remaining = &name[last_end..];
    tokens.extend(split_by_separators(remaining));

    // Add extension as last token
    if !ext.is_empty() {
        tokens.push(ext);
    }

    // Filter out empty tokens
    tokens.into_iter().filter(|t| !t.is_empty()).collect()
}

/// Split a string by common separators (dot, underscore, dash, space).
///
/// Keeps multi-word tokens together: floats (`5.1`) and codec versions
/// (`H.264`) are not split, but an episode marker glued to a quality token
/// (`E18.4K`) is.
fn split_by_separators(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = s.chars().collect();

    for (i, &c) in chars.iter().enumerate() {
        // Treat underscore and space as hard separators
        if c == '_' || c == ' ' {
            if !current.is_empty() {
                parts.push(current.clone());
                current.clear();
            }
        }
        // Treat dot as separator UNLESS it looks like a float or a codec version
        else if c == '.' {
            let prev_char = current.chars().last();
            let prev_is_digit = prev_char.map_or(false, |l| l.is_ascii_digit());
            // Codec protection: H.264, h.264, x.264
            let prev_is_codec_start = prev_char.map_or(false, |l| l == 'H' || l == 'h' || l == 'x');

            // Look ahead to find digits
            let mut digits_after = 0;
            for &k in chars.iter().skip(i + 1) {
                if k.is_ascii_digit() {
                    digits_after += 1;
                } else {
                    break;
                }
            }

            let current_lower = current.to_lowercase();
            let looks_like_episode_marker = current_lower.starts_with('e')
                && current_lower[1..].chars().all(|ch| ch.is_ascii_digit());

            // Protect pattern matching H.264 or x.264 or 5.1, but do not glue
            // episode markers to quality tokens: E18.4K must split as E18 + 4K.
            if !looks_like_episode_marker
                && (prev_is_digit || prev_is_codec_start)
                && digits_after > 0
                && digits_after <= 3
            {
                current.push(c);
            } else if !current.is_empty() {
                parts.push(current.clone());
                current.clear();
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }

    // Handle dash specially - it might be part of a compound word
    let mut result = Vec::new();
    for part in parts {
        // Check if this part contains a dash that should split
        if part.contains('-') {
            // Don't split if it's a known compound (DTS-HD, WEB-DL, etc.)
            let lower = part.to_lowercase();
            if is_known_dash_compound(&lower) {
                result.push(part);
            } else {
                // Split by dash
                for sub in part.split('-').filter(|s| !s.is_empty()) {
                    result.push(sub.to_string());
                }
            }
        } else {
            result.push(part);
        }
    }
    result
}

fn is_known_dash_compound(lower: &str) -> bool {
    lower == "dts-hd"
        || lower == "web-dl"
        || lower == "dts-x"
        || lower == "blu-ray"
        || lower == "hdr10+"
        || lower == "10-bit"
        || lower == "web-rip"
        || lower.starts_with("dd")
        || lower.starts_with("mpeg")
        || lower.starts_with("aac")
        || lower == "e-ac3"
        || lower == "true-hd"
}

/// Split extension from filename.
fn split_extension(filename: &str) -> (String, String) {
    let ext_re = EXTENSION_RE.get_or_init(|| {
        Regex::new(r"(?i)^(mkv|mp4|avi|mov|wmv|flv|webm|ts|m2ts|m4v|iso|rar|zip|7z)$").unwrap()
    });

    if let Some(dot_pos) = filename.rfind('.') {
        let ext = &filename[dot_pos + 1..];
        if ext_re.is_match(ext) {
            return (filename[..dot_pos].to_string(), ext.to_string());
        }
    }
    (filename.to_string(), String::new())
}

/// Classify a single token.
pub fn classify_token(token: &str, position: usize, is_last: bool) -> ClassifiedToken {
    let classifier_list = classifiers();

    // Handle bracket groups specially
    if token.starts_with('[') && token.ends_with(']') && token.len() >= 2 {
        let inner = &token[1..token.len() - 1];

        // Try to classify the inner content first
        for (token_type, regex) in &classifier_list {
            // Skip structural types for inner check
            if *token_type == TokenType::BracketGroup || *token_type == TokenType::ReleaseGroup {
                continue;
            }
            if regex.is_match(inner) {
                return classify_token(inner, position, is_last);
            }
        }

        // If not metadata, check if it's a Release Group (strict) or Title
        // If it contains spaces, it's likely a Title (or composite info check later)
        if inner.contains(' ') {
            return ClassifiedToken {
                text: token.to_string(),
                token_type: TokenType::BracketGroup,
                value: Some(inner.to_string()),
                position,
            };
        }

        // Single word in brackets - likely Release Group or Hash
        return ClassifiedToken {
            text: token.to_string(),
            token_type: TokenType::ReleaseGroup,
            value: Some(inner.to_string()),
            position,
        };
    }

    // Try each classifier
    for (token_type, regex) in &classifier_list {
        if regex.is_match(token) {
            // Strict ID check for ReleaseGroup (must not be all digits)
            if *token_type == TokenType::ReleaseGroup {
                // Check if it's purely digits - if so, it's NOT a release group
                // (likely Episode/Year)
                if token.chars().all(|c| c.is_ascii_digit()) {
                    continue;
                }
                if !is_last {
                    continue;
                }
            }

            // Extract value based on token type
            let value = match token_type {
                TokenType::Year => Some(token.to_string()),
                TokenType::SeasonEpisode => regex.captures(token).map(|caps| {
                    let s = caps.get(1).map(|m| m.as_str()).unwrap_or("1");
                    let e = caps.get(2).map(|m| m.as_str()).unwrap_or("0");
                    format!("S{s}E{e}")
                }),
                TokenType::Season => regex.captures(token).map(|caps| {
                    let s = caps
                        .get(1)
                        .or(caps.get(2))
                        .map(|m| m.as_str())
                        .unwrap_or("1");
                    s.to_string()
                }),
                TokenType::Episode => regex.captures(token).map(|caps| {
                    let e = caps
                        .get(1)
                        .or(caps.get(2))
                        .or(caps.get(3))
                        .or(caps.get(4))
                        .map(|m| m.as_str())
                        .unwrap_or("0");
                    e.to_string()
                }),
                TokenType::Resolution
                | TokenType::Source
                | TokenType::VideoCodec
                | TokenType::AudioCodec
                | TokenType::AudioChannels
                | TokenType::BitDepth
                | TokenType::HDR => Some(token.to_lowercase()),
                _ => Some(token.to_string()),
            };

            return ClassifiedToken {
                text: token.to_string(),
                token_type: token_type.clone(),
                value,
                position,
            };
        }
    }

    // Check for standalone numbers (potential episode)
    if let Ok(num) = token.parse::<u32>() {
        if (1..=999).contains(&num) {
            return ClassifiedToken {
                text: token.to_string(),
                token_type: TokenType::Episode,
                value: Some(num.to_string()),
                position,
            };
        }
    }

    // Pattern-based fallback: Extract leading digits from tokens like "40End",
    // "22Fixed". Only when the remaining part looks like metadata.
    if token.len() >= 2 {
        let leading_digits: String = token.chars().take_while(|c| c.is_ascii_digit()).collect();

        if !leading_digits.is_empty() {
            if let Ok(num) = leading_digits.parse::<u32>() {
                if (1..=999).contains(&num) {
                    let remaining = &token[leading_digits.len()..];
                    let metadata_keywords =
                        ["end", "fixed", "repack", "proper", "final", "complete"];

                    if metadata_keywords
                        .iter()
                        .any(|&kw| remaining.to_lowercase().starts_with(kw))
                    {
                        return ClassifiedToken {
                            text: token.to_string(),
                            token_type: TokenType::Episode,
                            value: Some(num.to_string()),
                            position,
                        };
                    }
                }
            }
        }
    }

    // Unknown token
    ClassifiedToken {
        text: token.to_string(),
        token_type: TokenType::Unknown,
        value: None,
        position,
    }
}

/// Classify all tokens in a filename.
pub fn classify_tokens(tokens: &[String]) -> Vec<ClassifiedToken> {
    let len = tokens.len();
    tokens
        .iter()
        .enumerate()
        .map(|(i, t)| classify_token(t, i, i == len - 1 || i == len - 2))
        .collect()
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tests;
