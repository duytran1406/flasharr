//! 1-Click TRaSH Guides custom-format presets & remote JSON importer (ADR 0020 P0.3).
//!
//! Provides offline-capable, MIT-licensed canonical TRaSH Guides custom format packs
//! (`hd-bluray-web`, `uhd-bluray-web`, `anime-bd-dual-audio`, `unwanted-lq-guard`)
//! plus optional DNS-pinned `fetch_checked` import of raw Radarr/Sonarr TRaSH JSON specs.

use flasharr_core::{app::embedded_arr::profiles::CustomFormatRule, domain::CoreError};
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
                rule("trash-anime-bd-t1", "Anime BD Tier 01 (SeaDex Top)", r"\b(SCY|ZR| Beatrice-Raws|Vodes|reinForce|Lazy|mtbb)\b", false, false, 85),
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
    fields: WireTrashFields,
}

#[derive(Debug, Default, Deserialize)]
struct WireTrashFields {
    #[serde(default)]
    value: serde_json::Value,
}

/// Parses a raw TRaSH Guides Radarr/Sonarr custom-format JSON document into [`CustomFormatRule`]s.
pub fn parse_trash_custom_format_json(
    raw_json: &[u8],
    default_score_override: Option<i32>,
) -> Result<Vec<CustomFormatRule>, CoreError> {
    let parsed: WireTrashCustomFormat = serde_json::from_slice(raw_json)
        .map_err(|_| CoreError::invalid("Invalid TRaSH Guides custom format JSON document."))?;
    let base_score = default_score_override
        .or_else(|| parsed.trash_scores.get("default").copied())
        .unwrap_or(25);
    let base_id = parsed.trash_id.unwrap_or_else(|| slugify(&parsed.name));

    let mut rules = Vec::new();
    for (idx, spec) in parsed.specifications.into_iter().enumerate() {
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
        let Some(pattern) = spec
            .fields
            .value
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let label = if spec.name.trim().is_empty() {
            parsed.name.clone()
        } else {
            format!("{} ({})", parsed.name, spec.name.trim())
        };
        rules.push(CustomFormatRule {
            id: format!("{base_id}-{idx}"),
            name: label,
            pattern: pattern.to_owned(),
            negate: spec.negate,
            required: spec.required,
            score: base_score,
        });
    }
    if rules.is_empty() {
        return Err(CoreError::invalid(
            "TRaSH JSON contained no ReleaseTitle / ReleaseGroup regex specifications.",
        ));
    }
    Ok(rules)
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
        assert!(rules[0].required);
    }
}
