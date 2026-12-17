//! 1-Click TRaSH Guides custom-format presets & remote JSON importer (ADR 0020 P0.3).
//!
//! Provides offline-capable, MIT-licensed canonical TRaSH Guides custom format packs
//! (`hd-bluray-web`, `uhd-bluray-web`, `anime-bd-dual-audio`, `unwanted-lq-guard`)
//! plus optional DNS-pinned `fetch_checked` import of raw Radarr/Sonarr TRaSH JSON specs.

use flasharr_core::{
    app::embedded_arr::profiles::{CustomFormatClause, CustomFormatRule},
    domain::CoreError,
};
use serde::Deserialize;

use crate::common::net_guard::{fetch_checked, FetchPolicy};

/// Summary of a curated 1-click TRaSH Guides profile pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashGuidePack {
    pub id: &'static str,
    pub name: &'static str,
    pub target_kind: &'static str,
    pub description: &'static str,
    pub rules: Vec<CustomFormatRule>,
}

/// Lists all built-in 1-click TRaSH Guides custom-format packs.
pub fn builtin_packs() -> Vec<TrashGuidePack> {
    vec![
        TrashGuidePack {
            id: "hd-bluray-web",
            name: "TRaSH HD Bluray + WEB (1080p Optimal)",
            target_kind: "both",
            description: "Boosts tier-1 streaming services (ATVP/AMZN/NF), Repack/Proper, and blocks x265-HD re-encodes, BR-DISK, and LQ release groups.",
            rules: vec![
                rule("trash-repack-proper", "Repack / Proper", r"\b(REPACK|PROPER|RERIP)\b", false, false, 15),
                rule("trash-atvp-amzn-nf", "Streaming Tier 1 (ATVP/AMZN/NF/MA)", r"\b(ATVP|AMZN|NF|MA|DSNP|HMAX)\b", false, false, 25),
                rule("trash-hq-remux-group", "HQ Release Group (FraMeSToR/CiNEPHiLES/DON)", r"\b(FraMeSToR|CiNEPHiLES|DON|CtrlHD|NTb|FLUX)\b", false, false, 35),
                rule("trash-no-x265-hd", "x265 (720p/1080p Non-HDR Penalty)", r"\b(1080p|720p)\b.*\b(x265|h\.?265|hevc)\b", false, false, -150),
                rule("trash-br-disk-block", "BR-DISK / ISO Unpacked Block", r"\b(BDMV|BD25|BD50|BR-DISK|COMPLETE\.BLURAY|\.iso)\b", false, false, -10000),
                rule("trash-lq-groups", "LQ Release Groups", r"\b(YIFY|YTS|RARBG|PSA|MeGusta|FGT|EVO)\b", false, false, -10000),
            ],
        },
        TrashGuidePack {
            id: "uhd-bluray-web",
            name: "TRaSH UHD Bluray + WEB (4K DV/HDR10+)",
            target_kind: "both",
            description: "Prioritizes Dolby Vision w/ HDR10 fallback, HDR10+, TrueHD Atmos / DTS:X, and vetoes SDR/fake-4K or BR-DISK ISOs.",
            rules: vec![
                rule("trash-dv-hdr-fallback", "DV (with HDR10 Fallback)", r"\b(DV|DoVi|Dolby[\.\s]?Vision)\b.*\bHDR", false, false, 60),
                rule("trash-truehd-atmos", "TrueHD ATMOS / DTS-X", r"\b(TrueHD[\.\s-]?Atmos|DTS-X|DTS:X)\b", false, false, 35),
                rule("trash-repack-proper", "Repack / Proper", r"\b(REPACK|PROPER|RERIP)\b", false, false, 15),
                rule("trash-uhd-tier1", "UHD Tier 1 Groups (FraMeSToR/FLUX/NTb)", r"\b(FraMeSToR|FLUX|NTb|WiLDCAT|PmP)\b", false, false, 40),
                rule("trash-br-disk-block", "BR-DISK / ISO Block", r"\b(BDMV|BD66|BD100|BR-DISK|\.iso)\b", false, false, -10000),
                rule("trash-lq-groups", "LQ / Re-encoder Penalty", r"\b(YTS|YIFY|FGT|RARBG|lama)\b", false, false, -10000),
            ],
        },
        TrashGuidePack {
            id: "anime-bd-dual-audio",
            name: "TRaSH Anime BD Tiers + SubsPlease/Dual-Audio",
            target_kind: "series",
            description: "Scores SeaDex/TRaSH Anime BD groups, Dual-Audio, 10-bit encodes, and trusted Simulcast WEB groups (SubsPlease, Erai-raws).",
            rules: vec![
                rule("trash-anime-bd-t1", "Anime BD Tier 01 (SeaDex Top)", r"\b(SCY|ZR|Beatrice-Raws|Vodes|reinForce|Lazy|mtbb)\b", false, false, 85),
                rule("trash-anime-web-t1", "Anime Web Tier 01 (SubsPlease/Erai-raws)", r"\b(SubsPlease|Erai-raws|ToonsHub)\b", false, false, 55),
                rule("trash-anime-dual-audio", "Dual Audio", r"\b(Dual[\.\s-]?Audio|JA[\.\s\+]+EN)\b", false, false, 40),
                rule("trash-anime-10bit", "10-bit Color Depth", r"\b(10bit|10-bit|Hi10P)\b", false, false, 15),
                rule("trash-anime-uncensored", "Uncensored Edition", r"\bUncensored\b", false, false, 20),
            ],
        },
        TrashGuidePack {
            id: "unwanted-lq-guard",
            name: "TRaSH Unwanted / Cam / Upscale Hard Shield",
            target_kind: "both",
            description: "Lightweight negative-score shield blocking CAM/TS/Telecine, hardcoded gambling ads, and fake upscales while keeping Vietnamese VIP scoring untouched.",
            rules: vec![
                rule("trash-hardcoded-ads", "Hardcoded Slot/Bet Ads", r"\b(1XBET|SLOTSLIGHTS|HC[\.\s]?HDRip|KORSUB)\b", false, false, -10000),
                rule("trash-upscaled", "AI Upscaled Tag Block", r"\b(UPSCALED|AI[\.\s-]?UPSCALE)\b", false, false, -10000),
                rule("trash-extras-sample", "Sample / Extras Block", r"\b(SAMPLE|EXTRAS[\.\s-]?ONLY)\b", false, false, -10000),
            ],
        },
    ]
}

/// Finds a built-in TRaSH Guides pack by ID.
pub fn find_pack(pack_id: &str) -> Option<TrashGuidePack> {
    let clean = pack_id.trim();
    builtin_packs()
        .into_iter()
        .find(|p| p.id.eq_ignore_ascii_case(clean))
}

fn rule(
    id: &str,
    name: &str,
    pattern: &str,
    negate: bool,
    required: bool,
    score: i32,
) -> CustomFormatRule {
    CustomFormatRule {
        id: id.to_owned(),
        name: name.to_owned(),
        pattern: pattern.to_owned(),
        negate,
        required,
        score,
        clauses: Vec::new(),
    }
}

#[derive(Debug, Deserialize)]
struct WireTrashCustomFormat {
    #[serde(default)]
    trash_id: Option<String>,
    name: String,
    #[serde(default)]
    trash_scores: std::collections::HashMap<String, i32>,
    #[serde(default)]
    specifications: Vec<WireTrashSpec>,
}

#[derive(Debug, Deserialize)]
struct WireTrashSpec {
    #[serde(default)]
    name: String,
    #[serde(default)]
    implementation: String,
    #[serde(default)]
    negate: bool,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    fields: serde_json::Value,
}

fn extract_spec_pattern(fields: &serde_json::Value) -> Option<String> {
    if let Some(obj) = fields.as_object() {
        return obj
            .get("value")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
    }
    if let Some(arr) = fields.as_array() {
        for item in arr {
            let is_val = item
                .get("name")
                .and_then(serde_json::Value::as_str)
                .is_none_or(|n| n.eq_ignore_ascii_case("value"));
            if is_val {
                if let Some(v) = item
                    .get("value")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return Some(v.to_owned());
                }
            }
        }
    }
    None
}

/// Parses a raw TRaSH Guides Radarr/Sonarr custom-format JSON document into a [`CustomFormatRule`].
///
/// Preserves Radarr/Sonarr multi-specification conjunction/disjunction semantics: all
/// `required: true` specifications must match (plus at least one `required: false` specification
/// if optional specs exist) for the Custom Format as a whole to award `base_score` once, without
/// turning positive bonus formats into profile-wide hard rejections.
pub fn parse_trash_custom_format_json(
    raw_json: &[u8],
    default_score_override: Option<i32>,
) -> Result<Vec<CustomFormatRule>, CoreError> {
    let parsed: WireTrashCustomFormat = serde_json::from_slice(raw_json)
        .map_err(|_| CoreError::invalid("Invalid TRaSH Guides custom format JSON document."))?;
    if parsed.name.trim().is_empty() {
        return Err(CoreError::invalid(
            "TRaSH Guides custom format JSON is missing a non-empty 'name'.",
        ));
    }
    let base_score = default_score_override
        .or_else(|| parsed.trash_scores.get("default").copied())
        .unwrap_or(25);
    let base_id = parsed
        .trash_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| slugify(&parsed.name));

    let mut clauses = Vec::new();
    for spec in parsed.specifications {
        if !spec.implementation.is_empty()
            && !spec
                .implementation
                .to_ascii_lowercase()
                .contains("releasetitle")
            && !spec
                .implementation
                .to_ascii_lowercase()
                .contains("releasegroup")
        {
            continue;
        }
        let Some(pattern) = extract_spec_pattern(&spec.fields) else {
            continue;
        };
        CustomFormatRule::validate_pattern(&pattern).map_err(|err| {
            let spec_label = if spec.name.trim().is_empty() {
                parsed.name.as_str()
            } else {
                spec.name.trim()
            };
            CoreError::invalid(format!(
                "Unsupported regex in TRaSH specification '{spec_label}': {err}"
            ))
        })?;
        clauses.push(CustomFormatClause {
            pattern,
            negate: spec.negate,
            required: spec.required,
        });
    }
    if clauses.is_empty() {
        return Err(CoreError::invalid(
            "TRaSH JSON contained no ReleaseTitle / ReleaseGroup regex specifications.",
        ));
    }
    let summary_pattern = if clauses.len() == 1 {
        clauses[0].pattern.clone()
    } else {
        clauses
            .iter()
            .map(|c| {
                if c.negate {
                    format!("!({})", c.pattern)
                } else {
                    c.pattern.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" && ")
    };
    let single_negate = clauses.len() == 1 && clauses[0].negate;
    let stored_clauses = if clauses.len() == 1 {
        Vec::new()
    } else {
        clauses
    };
    Ok(vec![CustomFormatRule {
        id: base_id,
        name: parsed.name.trim().to_owned(),
        pattern: summary_pattern,
        negate: single_negate,
        // Top-level `required` is a profile-wide hard rejection; TRaSH CFs award/penalize via `score`.
        required: false,
        score: base_score,
        clauses: stored_clauses,
    }])
}

/// Fetches a remote TRaSH Guides custom-format JSON URL via DNS-pinned [`fetch_checked`].
pub async fn fetch_remote_trash_rules(
    url: &str,
    score_override: Option<i32>,
) -> Result<Vec<CustomFormatRule>, CoreError> {
    let policy = FetchPolicy {
        max_bytes: 512 * 1024,
        content_types: &[],
        allow_cross_origin: true,
        allow_private_origin: None,
        api_key: None,
    };
    let fetched = fetch_checked(url, &policy).await?;
    parse_trash_custom_format_json(&fetched.bytes, score_override)
}

/// Merges `incoming` TRaSH rules into `existing` without duplicating IDs (replacing matching IDs).
pub fn merge_custom_format_rules(
    existing: &mut Vec<CustomFormatRule>,
    incoming: Vec<CustomFormatRule>,
) -> usize {
    let mut applied = 0usize;
    for rule in incoming {
        if let Some(slot) = existing.iter_mut().find(|r| r.id == rule.id) {
            *slot = rule;
        } else {
            existing.push(rule);
        }
        applied += 1;
    }
    applied
}

fn slugify(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_owned()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn builtin_packs_evaluate_cleanly_and_parse_official_trash_json() {
        use flasharr_core::app::embedded_arr::profiles::ProfileRules;
        for pack in builtin_packs() {
            assert!(!pack.rules.is_empty());
            let profile = ProfileRules {
                custom_formats: pack.rules.clone(),
                ..ProfileRules::default()
            };
            let _ = profile.score_custom_rules(
                "Dune.Part.Two.2024.2160p.ATVP.WEB-DL.DV.HDR.TrueHD.Atmos-FLUX",
            );
        }

        let sample = br#"{
            "trash_id": "e23edd2482476e595fb990b12e7c609c",
            "name": "DV HDR10",
            "trash_scores": { "default": 1500 },
            "specifications": [{
                "name": "DV",
                "implementation": "ReleaseTitleSpecification",
                "negate": false,
                "required": true,
                "fields": { "value": "\\b(dv|dovi|dolby[ .]?vision)\\b" }
            }]
        }"#;
        let rules = parse_trash_custom_format_json(sample, None).unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].score, 1500);
        // Bonus TRaSH formats must NEVER set top-level profile hard-rejection `required: true`.
        assert!(!rules[0].required);

        let profile_with_dv = ProfileRules {
            custom_formats: rules,
            ..ProfileRules::standard_1080p()
        };
        let (dv_score, _, dv_missing) = profile_with_dv
            .score_custom_rules("Dune.Part.Two.2024.2160p.WEB-DL.DoVi.HDR10.DDP5.1-NTb");
        assert_eq!(dv_score, 1500);
        assert!(dv_missing.is_empty());

        // Non-DV SDR release must NOT be hard-rejected by a positive DV bonus CF!
        let (sdr_score, _, sdr_missing) =
            profile_with_dv.score_custom_rules("Oppenheimer.2023.1080p.WEB-DL.DDP5.1.H.264-NTb");
        assert_eq!(sdr_score, 0);
        assert!(sdr_missing.is_empty());

        // Multi-specification negative TRaSH CF (`DV (WEBDL)`: WEBDL && DV && !HDR10 -> -10000)
        // using Radarr-exported array `fields` format:
        let multi_spec_dv_webdl = br#"{
            "trash_id": "923b6abef9b17f937fab56cfcf89e1f1",
            "name": "DV (WEBDL)",
            "trash_scores": { "default": -10000 },
            "specifications": [
                {
                    "name": "WEBDL",
                    "implementation": "ReleaseTitleSpecification",
                    "negate": false,
                    "required": true,
                    "fields": [{ "name": "value", "value": "\\b(web[-_. ]?dl|webrip)\\b" }]
                },
                {
                    "name": "Dolby Vision",
                    "implementation": "ReleaseTitleSpecification",
                    "negate": false,
                    "required": true,
                    "fields": [{ "name": "value", "value": "\\b(dv|dovi|dolby[ .]?vision)\\b" }]
                },
                {
                    "name": "Not HDR10 Fallback",
                    "implementation": "ReleaseTitleSpecification",
                    "negate": true,
                    "required": true,
                    "fields": [{ "name": "value", "value": "\\bhdr(10)?\\b" }]
                }
            ]
        }"#;
        let dv_webdl_rules = parse_trash_custom_format_json(multi_spec_dv_webdl, None).unwrap();
        assert_eq!(dv_webdl_rules.len(), 1);
        let guard_profile = ProfileRules {
            custom_formats: dv_webdl_rules,
            ..ProfileRules::ultra_hd_4k()
        };
        // 1. WEBDL + DV without HDR fallback -> penalized -10000 once
        assert_eq!(
            guard_profile
                .score_custom_rules("Show.2024.2160p.WEB-DL.DV.DDP5.1-GRP")
                .0,
            -10000
        );
        // 2. WEBDL + DV + HDR10 fallback -> NOT penalized (0)
        assert_eq!(
            guard_profile
                .score_custom_rules("Show.2024.2160p.WEB-DL.DV.HDR10.DDP5.1-GRP")
                .0,
            0
        );
        // 3. Normal SDR WEBDL -> NOT penalized and NOT hard-rejected
        let (normal_score, _, normal_missing) =
            guard_profile.score_custom_rules("Show.2024.1080p.WEB-DL.H.264-GRP");
        assert_eq!(normal_score, 0);
        assert!(normal_missing.is_empty());

        // Invalid regex is rejected cleanly at import time:
        let bad_regex = br#"{
            "name": "Broken",
            "specifications": [{
                "name": "Unclosed",
                "implementation": "ReleaseTitleSpecification",
                "fields": { "value": "(unclosed[" }
            }]
        }"#;
        assert!(parse_trash_custom_format_json(bad_regex, None).is_err());
    }
}
