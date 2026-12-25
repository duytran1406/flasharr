//! The one release-name parser (spec rule 2.7/39: `smart_parse`).
//!
//! Ported from `utils/smart_tokenizer.rs:615-994` (title boundary, context
//! fixes, metadata extraction, media-type weighting) and `utils/parser.rs`
//! (`FilnameParser::extract_quality_attributes`, used for the quality fields
//! the tokenizer can miss).

use serde::{Deserialize, Serialize};

use super::{
    quality::QualityAttributes,
    tokens::{classify_tokens, tokenize, ClassifiedToken, TokenType},
};

/// What the name looks like: a movie or a series.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaType {
    Movie,
    TvShow,
    Unknown,
}

/// A fully parsed release name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedMedia {
    pub original: String,
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub resolution: Option<String>,
    pub source: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<String>,
    pub hdr: bool,
    pub dolby_vision: bool,
    pub viet_dub: bool,
    pub viet_sub: bool,
    pub release_group: Option<String>,
    pub tokens: Vec<ClassifiedToken>,
    pub media_type: MediaType,
    /// 0.0 to 1.0, from the media-type weighting.
    pub confidence: f32,
}

impl ParsedMedia {
    /// The quality fields as the scorer reads them.
    pub fn quality_attributes(&self) -> QualityAttributes {
        QualityAttributes {
            resolution: self.resolution.clone(),
            source: self.source.clone(),
            video_codec: self.video_codec.clone(),
            audio_codec: self.audio_codec.clone(),
            hdr: self.hdr,
            dolby_vision: self.dolby_vision,
            bit_depth: if self.hdr { 10 } else { 8 },
            viet_sub: self.viet_sub,
            viet_dub: self.viet_dub,
            is_tv: self.media_type == MediaType::TvShow,
            is_movie: self.media_type == MediaType::Movie,
            is_hd: self
                .resolution
                .as_deref()
                .is_some_and(|r| ["2160p", "1080p", "720p", "4K", "uhd"].contains(&r)),
        }
    }
}

/// Find the title boundary - position of the first metadata token.
fn find_title_boundary(tokens: &[ClassifiedToken]) -> usize {
    // Skip leading bracket groups (release groups at start)
    let mut start = 0;
    for token in tokens {
        match token.token_type {
            TokenType::BracketGroup
            | TokenType::ReleaseGroup
            | TokenType::VietSub
            | TokenType::VietDub
            | TokenType::Resolution
            | TokenType::HDR
            | TokenType::Year
            | TokenType::AudioChannels
            | TokenType::Source => {
                start = token.position + 1;
            }
            _ => break,
        }
    }

    // Find first metadata token after start
    for token in tokens.iter().skip(start) {
        match token.token_type {
            TokenType::Unknown | TokenType::Title => continue,
            TokenType::Episode => {
                // Episode at position 0-1 is likely leading episode number
                if token.position <= 1 {
                    continue;
                }
                return token.position;
            }
            _ => return token.position,
        }
    }

    tokens.len()
}

/// Extract the title from classified tokens.
fn extract_title(tokens: &[ClassifiedToken], boundary: usize) -> String {
    let title_tokens: Vec<&str> = tokens
        .iter()
        .filter(|t| t.position < boundary && t.token_type == TokenType::Unknown)
        .map(|t| t.text.as_str())
        .collect();

    let mut title_part = title_tokens.join(" ");

    // Fallback: when no title was found (e.g. "[Title] Metadata"), use the first
    // bracket group.
    if title_part.is_empty() {
        if let Some(bracket_token) = tokens
            .iter()
            .find(|t| t.token_type == TokenType::BracketGroup && t.position < boundary)
        {
            let text = &bracket_token.text;
            // Strip brackets [] or () or 【】
            if text.len() >= 2 {
                title_part = text[1..text.len() - 1].to_string();
            } else {
                title_part = text.to_string();
            }
        }
    }

    title_part
}

fn is_standalone_number(token: &ClassifiedToken) -> bool {
    token.value.as_deref() == Some(token.text.as_str())
}

/// Context fixes applied after classification: the misclassifications the
/// legacy comment names ("Movie 44" as "Episode 44"), split season markers and
/// the Vietnamese dub phrases.
fn apply_context_fixes(classified: &mut [ClassifiedToken]) {
    for i in 0..classified.len().saturating_sub(1) {
        let current_text = classified[i].text.to_lowercase();
        let next_text = classified[i + 1].text.to_lowercase();

        // 1. Vietnamese Audio Phrases: "Lồng tiếng", "Thuyết minh"
        if ((current_text == "lồng" || current_text == "long")
            && (next_text == "tiếng" || next_text == "tiéng" || next_text == "tieng"))
            || ((current_text == "thuyết" || current_text == "thuyet") && next_text == "minh")
        {
            classified[i].token_type = TokenType::VietDub;
            classified[i + 1].token_type = TokenType::VietDub;
        }

        // 2. Split season marker: "Season.5.E12" tokenizes as [Season, 5, E12].
        // Treat the number after Season/S as the season.
        if (current_text == "season" || current_text == "s")
            && next_text.chars().all(|c| c.is_ascii_digit())
            && !next_text.is_empty()
        {
            if let Ok(season_num) = next_text.parse::<u32>() {
                if (1..=99).contains(&season_num) {
                    classified[i].token_type = TokenType::Season;
                    classified[i].value = Some(season_num.to_string());
                    classified[i + 1].token_type = TokenType::Season;
                    classified[i + 1].value = Some(season_num.to_string());
                }
            }
        }

        // 3. Keyword Context: "Movie 44", "Part 2", "Vol 1", "Cot moc 23"
        // If an episode-looking number follows a title keyword, it is part of the title.
        let title_keywords = [
            "movie",
            "film",
            "collection",
            "part",
            "vol",
            "volume",
            "chap",
            "chapter",
            "cot",
            "moc",
            "milestone",
        ];
        if title_keywords.contains(&current_text.as_str())
            && classified[i + 1].token_type == TokenType::Episode
        {
            // Only protect standalone numbers (e.g. "44", not "E44")
            if is_standalone_number(&classified[i + 1]) {
                classified[i + 1].token_type = TokenType::Unknown;
                classified[i + 1].value = None;
            }
        }

        // 3b. Structural Context: "Title 23 2011"
        // If a standalone number is followed by a Year, it is very likely part of the title.
        if classified[i].token_type == TokenType::Unknown
            && classified[i + 1].token_type == TokenType::Episode
            && is_standalone_number(&classified[i + 1])
            && i + 2 < classified.len()
            && classified[i + 2].token_type == TokenType::Year
        {
            classified[i + 1].token_type = TokenType::Unknown;
            classified[i + 1].value = None;
        }

        // 4. Time descriptions: "28 Years Later", "500 Days of Summer"
        if classified[i].token_type == TokenType::Episode {
            let time_keywords = [
                "years", "year", "days", "day", "weeks", "week", "months", "month", "hours", "hour",
            ];
            if time_keywords.contains(&next_text.as_str()) && is_standalone_number(&classified[i]) {
                classified[i].token_type = TokenType::Unknown;
                classified[i].value = None;
            }
        }

        // 5. Split video codec: "H 264", "H 265", "x 264", "x 265"
        if (current_text == "h" || current_text == "x")
            && (next_text == "264" || next_text == "265")
        {
            let codec = format!("{current_text}{next_text}");
            classified[i].token_type = TokenType::VideoCodec;
            classified[i].value = Some(codec.clone());
            classified[i + 1].token_type = TokenType::VideoCodec;
            classified[i + 1].value = Some(codec);
        }

        // 6. Split audio channels after audio codec: "DDP5 1", "DD5 1", "AAC2 0", "DDP 5 1"
        if classified[i].token_type == TokenType::AudioCodec
            && is_standalone_number(&classified[i + 1])
            && matches!(next_text.as_str(), "0" | "1" | "2" | "5" | "6" | "7")
        {
            classified[i + 1].token_type = TokenType::AudioChannels;
            if matches!(next_text.as_str(), "2" | "5" | "7")
                && i + 2 < classified.len()
                && is_standalone_number(&classified[i + 2])
                && matches!(classified[i + 2].text.as_str(), "0" | "1")
            {
                let combined = format!("{next_text}.{}", classified[i + 2].text);
                classified[i + 1].value = Some(combined.clone());
                classified[i + 2].token_type = TokenType::AudioChannels;
                classified[i + 2].value = Some(combined);
            }
        }
    }

    // 7. Post-technical-metadata guard: bare standalone numbers appearing after
    // quality/source/codec/audio metadata (e.g. "1" from "DDP5 1", "264" from "H 264")
    // are never episode numbers. Explicit E01/EP01/Tap01 tokens are untouched.
    let mut seen_tech_metadata = false;
    for token in classified.iter_mut() {
        if matches!(
            token.token_type,
            TokenType::Resolution
                | TokenType::Source
                | TokenType::VideoCodec
                | TokenType::AudioCodec
                | TokenType::AudioChannels
                | TokenType::BitDepth
                | TokenType::HDR
        ) {
            seen_tech_metadata = true;
            continue;
        }
        if seen_tech_metadata
            && token.token_type == TokenType::Episode
            && is_standalone_number(token)
        {
            token.token_type = TokenType::Unknown;
            token.value = None;
        }
    }
}

/// Determine the likely media type from weighted signals.
fn determine_media_type(media: &ParsedMedia) -> (MediaType, f32) {
    let mut movie_score = 0.0f32;
    let mut series_score = 0.0f32;

    // 1. Year signal
    if media.year.is_some() {
        movie_score += 10.0;
        series_score += 5.0;
    }

    // 2. Season/Episode signals
    if media.season.is_some() {
        series_score += 20.0;
    }
    if media.episode.is_some() {
        series_score += 15.0;
    }

    // 3. Keyword signals in the title
    let title_lower = media.title.to_lowercase();
    if title_lower.contains("movie")
        || title_lower.contains("film")
        || title_lower.contains("theatrical")
    {
        movie_score += 15.0;
    }
    if title_lower.contains("season")
        || title_lower.contains("series")
        || title_lower.contains("collection")
    {
        series_score += 15.0;
    }

    // 4. Pattern specifics: "Movie" keyword AND an episode number is a movie
    // sequence (Movie 44), not TV S1E44.
    if (title_lower.contains("movie") || title_lower.contains("film")) && media.episode.is_some() {
        movie_score += 15.0;
    }

    // 5. Title length heuristic
    let word_count = media.title.split_whitespace().count();
    if word_count > 4 {
        movie_score += 2.0;
    }

    let total = movie_score + series_score;
    if total == 0.0 {
        return (MediaType::Unknown, 0.0);
    }

    if movie_score > series_score {
        let conf = (movie_score / (movie_score + series_score * 0.5)).min(1.0);
        (MediaType::Movie, conf)
    } else {
        let conf = (series_score / (series_score + movie_score * 0.5)).min(1.0);
        (MediaType::TvShow, conf)
    }
}

/// Extract the metadata fields from the classified tokens into a
/// [`ParsedMedia`] shell.
fn collect_metadata(filename: &str, classified: &[ClassifiedToken], title: String) -> ParsedMedia {
    let mut result = ParsedMedia {
        original: filename.to_string(),
        title,
        year: None,
        season: None,
        episode: None,
        resolution: None,
        source: None,
        video_codec: None,
        audio_codec: None,
        audio_channels: None,
        hdr: false,
        dolby_vision: false,
        viet_dub: false,
        viet_sub: false,
        release_group: None,
        tokens: classified.to_vec(),
        media_type: MediaType::Unknown,
        confidence: 0.0,
    };

    for token in classified {
        apply_token(&mut result, token);
    }

    // Default season to 1 if an episode is found but no season
    if result.episode.is_some() && result.season.is_none() {
        result.season = Some(1);
    }
    result
}

/// Folds one classified token into the running result.
fn apply_token(result: &mut ParsedMedia, token: &ClassifiedToken) {
    match token.token_type {
        TokenType::Year => {
            if let Some(v) = &token.value {
                result.year = v.parse().ok();
            }
        }
        TokenType::SeasonEpisode => {
            if let Some(v) = &token.value {
                // Parse the normalized S1E2 form
                let parts: Vec<&str> = v.split(['S', 'E']).filter(|s| !s.is_empty()).collect();
                if parts.len() >= 2 {
                    result.season = parts.first().and_then(|s| s.parse().ok());
                    result.episode = parts.get(1).and_then(|s| s.parse().ok());
                }
            }
        }
        TokenType::Season => {
            if let Some(v) = &token.value {
                result.season = v.parse().ok();
            }
        }
        TokenType::Episode => {
            if result.episode.is_none() {
                if let Some(v) = &token.value {
                    result.episode = v.parse().ok();
                }
            }
        }
        TokenType::Resolution => {
            if result.resolution.is_none() {
                result.resolution = token.value.clone();
            }
        }
        TokenType::Source => {
            let new_val = token.value.clone().unwrap_or_default().to_lowercase();
            let current_val = result.source.clone().unwrap_or_default().to_lowercase();

            // Priority refinement: REMUX always wins
            if current_val == "remux" {
                // Keep existing
            } else if new_val == "remux" {
                result.source = Some("remux".to_string());
            } else if result.source.is_none() {
                result.source = Some(new_val);
            }
        }
        TokenType::VideoCodec => {
            if result.video_codec.is_none() {
                result.video_codec = token.value.clone();
            }
        }
        TokenType::AudioCodec => {
            if result.audio_codec.is_none() {
                result.audio_codec = token.value.clone();
            }
        }
        TokenType::AudioChannels => {
            if result.audio_channels.is_none() {
                result.audio_channels = token.value.clone();
            }
        }
        TokenType::HDR => {
            if let Some(v) = &token.value {
                let lower = v.to_lowercase();
                if lower.contains("dv") || lower.contains("dolby") {
                    result.dolby_vision = true;
                    result.hdr = true;
                } else if lower.contains("hdr") {
                    result.hdr = true;
                }
            }
        }
        TokenType::VietDub => result.viet_dub = true,
        TokenType::VietSub => result.viet_sub = true,
        TokenType::BracketGroup | TokenType::ReleaseGroup if result.release_group.is_none() => {
            result.release_group = token.value.clone();
        }
        _ => {}
    }
}

/// Parse a filename using smart tokenization.
pub fn smart_parse(filename: &str) -> ParsedMedia {
    // Step 1: Tokenize, Step 2: classify
    let tokens = tokenize(filename);
    let mut classified = classify_tokens(&tokens);

    // Step 2.5: refine classifications based on context
    apply_context_fixes(&mut classified);

    // Step 3: find title boundary and extract title
    let boundary = find_title_boundary(&classified);
    let title = extract_title(&classified, boundary);

    // Step 4: mark title tokens
    for token in &mut classified {
        if token.position < boundary && token.token_type == TokenType::Unknown {
            token.token_type = TokenType::Title;
        }
    }

    // Step 5: extract metadata from classified tokens
    let mut result = collect_metadata(filename, &classified, title);

    // Step 6: determine media type
    let (media_type, confidence) = determine_media_type(&result);
    result.media_type = media_type;
    result.confidence = confidence;

    result
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
