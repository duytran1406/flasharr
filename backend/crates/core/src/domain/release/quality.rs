//! Release quality: the source × resolution table and the custom-format score.
//!
//! Ported from `utils/smart_tokenizer.rs:108-195` (the score methods of
//! `SmartParsedMedia`) and `utils/parser.rs:107-180`. Both legacy parsers held a
//! copy of this table; the domain keeps one (spec rule 2.7/40, FIX).

use serde::{Deserialize, Serialize};

/// Vertical resolution class, ordered worst to best.
///
/// The legacy `parser::Resolution` and the smart parser's resolution string both
/// map through this one enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityResolution {
    /// 480p, 576p or nothing detected.
    Sd = 1,
    Hd = 2,
    Fhd = 3,
    Uhd = 4,
}

/// Where a release was ripped from, ordered worst to best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualitySource {
    Cam = 1,
    Ts = 2,
    Hdtv = 3,
    DvdRip = 4,
    WebRip = 5,
    WebDl = 6,
    BdRip = 7,
    BluRay = 8,
    Remux = 9,
}

/// Everything the quality table and the custom-format score read from a parsed
/// name. One struct serves both the smart parser and the filename parser.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityAttributes {
    pub resolution: Option<String>,
    pub source: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub hdr: bool,
    pub dolby_vision: bool,
    pub bit_depth: u8,
    pub viet_sub: bool,
    pub viet_dub: bool,
    pub is_tv: bool,
    pub is_movie: bool,
    pub is_hd: bool,
}

impl QualityAttributes {
    /// The resolution class. Nothing detected counts as SD, as in legacy.
    pub fn resolution_enum(&self) -> QualityResolution {
        match self.resolution.as_deref() {
            Some("2160p") | Some("4K") | Some("uhd") => QualityResolution::Uhd,
            Some("1080p") => QualityResolution::Fhd,
            Some("720p") => QualityResolution::Hd,
            _ => QualityResolution::Sd,
        }
    }

    /// The source class. An unknown source counts as WEBRip, as in legacy.
    pub fn source_enum(&self) -> QualitySource {
        match self.source.as_deref() {
            Some("Remux") | Some("remux") => QualitySource::Remux,
            Some("BluRay") | Some("bluray") | Some("blu-ray") => QualitySource::BluRay,
            Some("BDRip") | Some("bdrip") => QualitySource::BdRip,
            Some("WebDL") | Some("WEB-DL") | Some("web-dl") | Some("webdl") => QualitySource::WebDl,
            Some("WEBRip") | Some("webrip") | Some("web-rip") => QualitySource::WebRip,
            Some("HDTV") | Some("hdtv") | Some("pdtv") | Some("tvrip") => QualitySource::Hdtv,
            Some("DVD") | Some("DVDRip") | Some("dvd") | Some("dvdrip") => QualitySource::DvdRip,
            Some("TS") | Some("ts") | Some("tc") | Some("hdcam") | Some("webscreener")
            | Some("screener") | Some("scr") | Some("webscr") => QualitySource::Ts,
            Some("CAM") | Some("cam") => QualitySource::Cam,
            _ => QualitySource::WebRip,
        }
    }

    /// The display label `"<Source>-<Resolution>"` (rule 48).
    ///
    /// Legacy held two near-copies (`parser.rs:62-81`, `smart_tokenizer.rs:98-106`)
    /// that differed only in the fallback; this is the smart parser's version,
    /// which does not invent a resolution.
    pub fn quality_name(&self) -> String {
        let src = self.source.as_deref().unwrap_or("Unknown");
        match self.resolution.as_deref() {
            Some(res) => {
                if src == "remux" || src == "Remux" {
                    format!("Remux-{res}")
                } else {
                    format!("{src}-{res}")
                }
            }
            None if src == "Unknown" || src.is_empty() => "Unknown".to_owned(),
            None => format!("{src}-Unknown"),
        }
    }

    /// The source × resolution table (rule 48): Remux 2160p 180 down to CAM 10,
    /// default 20.
    pub fn quality_score(&self) -> i32 {
        use QualityResolution as R;
        use QualitySource as S;
        match (self.source_enum(), self.resolution_enum()) {
            (S::Remux, R::Uhd) => 180,
            (S::BluRay, R::Uhd) => 170,
            (S::WebDl | S::WebRip, R::Uhd) => 160,
            (S::Hdtv, R::Uhd) => 150,

            (S::Remux, R::Fhd) => 140,
            (S::BluRay | S::BdRip, R::Fhd) => 130,
            (S::WebDl | S::WebRip, R::Fhd) => 120,
            (S::Hdtv, R::Fhd) => 80,

            (S::BluRay | S::BdRip, R::Hd) => 110,
            (S::WebDl | S::WebRip, R::Hd) => 100,
            (S::Hdtv, R::Hd) => 70,

            (S::BluRay, R::Sd) => 50,
            (S::DvdRip, R::Sd) => 40,
            (S::WebDl | S::WebRip, R::Sd) => 30,
            (S::Hdtv, R::Sd) => 20,
            (S::Ts, R::Sd) => 15,
            (S::Cam, R::Sd) => 10,
            _ => 20,
        }
    }

    /// The custom score (rule 48): Dolby Vision +50 else HDR +30; VietDub +100
    /// else VietSub +80; x265/HEVC +10; Atmos 15, TrueHD 12, DTS-HD 10, DD+ 5.
    pub fn custom_format_score(&self) -> i32 {
        let mut score = 0;
        if self.dolby_vision {
            score += 50;
        } else if self.hdr {
            score += 30;
        }

        if self.viet_dub {
            score += 100;
        } else if self.viet_sub {
            score += 80;
        }

        if self.video_codec.as_deref() == Some("x265")
            || self.video_codec.as_deref() == Some("hevc")
        {
            score += 10;
        }

        if let Some(ac) = &self.audio_codec {
            let ac_lower = ac.to_lowercase();
            if ac_lower.contains("atmos") {
                score += 15;
            } else if ac_lower.contains("truehd") {
                score += 12;
            } else if ac_lower.contains("dts-hd") || ac_lower.contains("dtshd") {
                score += 10;
            } else if ac_lower.contains("dd+") || ac_lower.contains("eac3") {
                score += 5;
            }
        }

        score
    }

    /// The sum the ordering rules use (rule 48).
    pub fn total_score(&self) -> i32 {
        self.quality_score() + self.custom_format_score()
    }

    /// `total_score / 300`, capped at 1.0 (rule 48).
    pub fn normalized_score(&self) -> f32 {
        (self.total_score() as f32 / 300.0).min(1.0)
    }
}

#[cfg(test)]
#[path = "quality_tests.rs"]
mod tests;
