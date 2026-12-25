use super::*;
use crate::domain::ids::{CandidateId, ProviderId, SourceId};
use crate::domain::info_hash::InfoHash;
use crate::domain::locator::{Locator, SensitiveUrl, TorrentSource};
use crate::domain::release::{CacheState, Coverage, Release, ReleaseCandidate};

const HASH_A: &str = "1111111111111111111111111111111111111111";
const HASH_B: &str = "2222222222222222222222222222222222222222";

fn make_release(name: &str, size_bytes: Option<u64>) -> Release {
    Release {
        name: name.to_owned(),
        coverage: Coverage::Movie,
        resolution: None,
        source: None,
        codec: None,
        group: None,
        size_bytes,
        languages: Vec::new(),
    }
}

fn fshare_candidate(id: &str, name: &str, code: &str, size_bytes: Option<u64>) -> ReleaseCandidate {
    ReleaseCandidate {
        id: CandidateId::new(id).unwrap(),
        source: SourceId::new("fshare-catalog").unwrap(),
        release: make_release(name, size_bytes),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(format!("https://www.fshare.vn/file/{code}")),
        },
        info_hash: None,
        seeders: None,
        cache: CacheState::Unknown,
        files: Vec::new(),
    }
}

fn torbox_cached_candidate(
    id: &str,
    name: &str,
    hash_hex: &str,
    seeders: u32,
    size_bytes: Option<u64>,
) -> ReleaseCandidate {
    let hash = InfoHash::parse(hash_hex).unwrap();
    ReleaseCandidate {
        id: CandidateId::new(id).unwrap(),
        source: SourceId::new("torznab-main").unwrap(),
        release: make_release(name, size_bytes),
        locator: Locator::Torrent {
            info_hash: Some(hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash_hex}")),
            },
        },
        info_hash: Some(hash),
        seeders: Some(seeders),
        cache: CacheState::Cached {
            provider: ProviderId::new("torbox").unwrap(),
        },
        files: Vec::new(),
    }
}

fn direct_http_candidate(id: &str, name: &str, url: &str) -> ReleaseCandidate {
    ReleaseCandidate {
        id: CandidateId::new(id).unwrap(),
        source: SourceId::new("ddl-host").unwrap(),
        release: make_release(name, Some(4_000_000_000)),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new(url),
        },
        info_hash: None,
        seeders: None,
        cache: CacheState::Unknown,
        files: Vec::new(),
    }
}

fn native_torrent_candidate(
    id: &str,
    name: &str,
    hash_hex: &str,
    seeders: u32,
    size_bytes: Option<u64>,
) -> ReleaseCandidate {
    let hash = InfoHash::parse(hash_hex).unwrap();
    ReleaseCandidate {
        id: CandidateId::new(id).unwrap(),
        source: SourceId::new("nyaa").unwrap(),
        release: make_release(name, size_bytes),
        locator: Locator::Torrent {
            info_hash: Some(hash.clone()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash_hex}")),
            },
        },
        info_hash: Some(hash),
        seeders: Some(seeders),
        cache: CacheState::NotCached,
        files: Vec::new(),
    }
}

#[test]
fn source_tier_strict_ordering_fshare_gt_debrid_gt_http_gt_torrent() {
    assert!(SourceTier::FshareVip > SourceTier::CachedDebrid);
    assert!(SourceTier::CachedDebrid > SourceTier::DirectHttp);
    assert!(SourceTier::DirectHttp > SourceTier::NativeTorrent);
    assert!(SourceTier::FshareVip.bonus_points() > SourceTier::CachedDebrid.bonus_points());
    assert!(SourceTier::CachedDebrid.bonus_points() > SourceTier::DirectHttp.bonus_points());
    assert!(SourceTier::DirectHttp.bonus_points() > SourceTier::NativeTorrent.bonus_points());
}

#[test]
fn source_tier_classifies_fshare_torbox_debrid_http_and_native_torrent() {
    let fshare = fshare_candidate("c1", "Dune.2024.1080p.WEB-DL.mkv", "ABC123XYZ", None);
    let torbox = torbox_cached_candidate("c2", "Dune.2024.1080p.WEB-DL.mkv", HASH_A, 50, None);
    let ddl = direct_http_candidate(
        "c3",
        "Dune.2024.1080p.WEB-DL.mkv",
        "https://cdn.files.example/dune.mkv",
    );
    let torrent = native_torrent_candidate("c4", "Dune.2024.1080p.WEB-DL.mkv", HASH_B, 5000, None);
    let debrid_item = ReleaseCandidate {
        id: CandidateId::new("c5").unwrap(),
        source: SourceId::new("torbox-cloud").unwrap(),
        release: make_release("Dune.2024.1080p.WEB-DL.mkv", None),
        locator: Locator::DebridItem {
            provider: ProviderId::new("torbox").unwrap(),
            remote_id: "item-99".to_owned(),
        },
        info_hash: None,
        seeders: None,
        cache: CacheState::Unknown,
        files: Vec::new(),
    };

    assert_eq!(SourceTier::from_candidate(&fshare), SourceTier::FshareVip);
    assert_eq!(
        SourceTier::from_candidate(&torbox),
        SourceTier::CachedDebrid
    );
    assert_eq!(
        SourceTier::from_candidate(&debrid_item),
        SourceTier::CachedDebrid
    );
    assert_eq!(SourceTier::from_candidate(&ddl), SourceTier::DirectHttp);
    assert_eq!(
        SourceTier::from_candidate(&torrent),
        SourceTier::NativeTorrent
    );
}

#[test]
fn pick_best_candidate_enforces_fshare_over_torbox_over_http_over_torrent() {
    let profile = ProfileRules::standard_1080p();
    let blocklist = Blocklist::new();
    let name = "Dune.Part.Two.2024.1080p.WEB-DL.H.265-FLUX.mkv";

    let torrent = native_torrent_candidate("bt", name, HASH_A, 9999, None);
    let http = direct_http_candidate("http", name, "https://dl.example.org/dune.mkv");
    let torbox = torbox_cached_candidate("tb", name, HASH_B, 250, None);
    let fshare = fshare_candidate("fs", name, "FSHARE999", None);

    let all = vec![torrent.clone(), http.clone(), torbox.clone(), fshare];
    let sel = pick_best_candidate(&all, None, &profile, &blocklist);
    assert_eq!(sel.winner.as_ref().unwrap().candidate.id.as_str(), "fs");

    let no_fshare = vec![torrent.clone(), http.clone(), torbox];
    let sel2 = pick_best_candidate(&no_fshare, None, &profile, &blocklist);
    assert_eq!(sel2.winner.as_ref().unwrap().candidate.id.as_str(), "tb");

    let no_debrid = vec![torrent, http];
    let sel3 = pick_best_candidate(&no_debrid, None, &profile, &blocklist);
    assert_eq!(sel3.winner.as_ref().unwrap().candidate.id.as_str(), "http");
}

#[test]
fn seeders_tie_break_separates_equal_native_torrents() {
    let profile = ProfileRules::standard_1080p();
    let blocklist = Blocklist::new();
    let name = "Severance.S02E01.1080p.WEB-DL.x265-NTb.mkv";

    let low_seed = native_torrent_candidate("low", name, HASH_A, 12, None);
    let high_seed = native_torrent_candidate("high", name, HASH_B, 480, None);

    let candidates = [low_seed, high_seed];
    let sel = pick_best_candidate(&candidates, None, &profile, &blocklist);
    assert_eq!(sel.winner.as_ref().unwrap().candidate.id.as_str(), "high");
}

#[test]
fn vietnamese_vip_preset_weights_match_specification_and_prefer_viet_dub_over_sub_over_raw() {
    let profile = ProfileRules::vietnamese_vip_preferred();
    assert_eq!(profile.custom_weights.viet_dub, 100);
    assert_eq!(profile.custom_weights.viet_sub, 80);
    assert_eq!(profile.custom_weights.dolby_vision, 50);
    assert_eq!(profile.custom_weights.hdr, 30);

    let blocklist = Blocklist::new();
    let en = fshare_candidate("en", "Mai.2024.1080p.WEB-DL.mkv", "EN01", None);
    let vsub = fshare_candidate("vsub", "Mai.2024.1080p.WEB-DL.Vietsub.mkv", "VS01", None);
    let vdub = fshare_candidate(
        "vdub",
        "Mai.2024.1080p.WEB-DL.Thuyet.Minh.mkv",
        "VD01",
        None,
    );

    let candidates = [en, vsub, vdub];
    let sel = pick_best_candidate(&candidates, None, &profile, &blocklist);
    let win = sel.winner.unwrap();
    assert_eq!(win.candidate.id.as_str(), "vdub");
    assert_eq!(win.verdict.custom_format_score(), Some(100));
}

#[test]
fn dolby_vision_and_hdr10_plus_do_not_double_count_base_hdr_and_detect_atmos() {
    let profile = ProfileRules::vietnamese_vip_preferred();
    let dv_atmos = fshare_candidate(
        "dv",
        "Dune.2024.2160p.WEB-DL.DDP5.1.Atmos.DV.HEVC-FLUX.mkv",
        "DV01",
        None,
    );
    let hdr10p = fshare_candidate(
        "hdr10p",
        "Dune.2024.2160p.WEB-DL.HDR10+.AV1-GRP.mkv",
        "HP01",
        None,
    );
    let plain_hdr = fshare_candidate("hdr", "Dune.2024.2160p.WEB-DL.HDR.mkv", "HD01", None);

    let v_dv = evaluate_candidate(&dv_atmos, None, &profile, &Blocklist::new());
    assert_eq!(v_dv.custom_format_score(), Some(75));

    let v_hp = evaluate_candidate(&hdr10p, None, &profile, &Blocklist::new());
    assert_eq!(v_hp.custom_format_score(), Some(50));

    let v_hdr = evaluate_candidate(&plain_hdr, None, &profile, &Blocklist::new());
    assert_eq!(v_hdr.custom_format_score(), Some(30));
}

#[test]
fn blocklist_hard_rejects_by_info_hash_and_by_fshare_dedupe_key() {
    let profile = ProfileRules::standard_1080p();
    let fshare = fshare_candidate("fs", "Movie.2024.1080p.WEB-DL.mkv", "BADFILE", None);
    let torbox = torbox_cached_candidate("tb", "Movie.2024.1080p.WEB-DL.mkv", HASH_A, 90, None);

    let blocklist = Blocklist::new()
        .with_dedupe_key(fshare.locator.dedupe_key())
        .with_info_hash(HASH_A.to_ascii_uppercase());

    let v1 = evaluate_candidate(&fshare, None, &profile, &blocklist);
    assert!(v1
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::Blocklisted { .. })));

    let v2 = evaluate_candidate(&torbox, None, &profile, &blocklist);
    assert!(v2
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::Blocklisted { .. })));
}

#[test]
fn blocked_release_group_and_disallowed_cam_rung_are_hard_rejected() {
    let mut profile = ProfileRules::standard_1080p();
    profile.blocked_groups = vec!["BADGRP".to_owned(), "FAKEENC".to_owned()];
    let blocklist = Blocklist::new();

    let blocked_grp = fshare_candidate(
        "bg",
        "Movie.2024.1080p.WEB-DL.x264-badgrp.mkv",
        "BG01",
        None,
    );
    let fake_hdcam = fshare_candidate("cam", "Movie.2024.1080p.HDCAM.x264.mkv", "CAM01", None);

    let v_grp = evaluate_candidate(&blocked_grp, None, &profile, &blocklist);
    assert!(v_grp
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::BlockedGroup { .. })));

    let v_cam = evaluate_candidate(&fake_hdcam, None, &profile, &blocklist);
    assert!(v_cam.reasons().iter().any(|r| matches!(
        r,
        JudgeReason::DisallowedQuality {
            quality: QualityRung::Telesync
        }
    )));
}

#[test]
fn min_custom_score_and_runtime_size_floor_reject_unqualified_and_fake_files() {
    let mut profile = ProfileRules::vietnamese_vip_preferred();
    profile.min_custom_score = 80;
    let blocklist = Blocklist::new();

    let english_only = fshare_candidate("en", "Movie.2024.1080p.WEB-DL.mkv", "EN1", None);
    let v_en = evaluate_candidate(&english_only, None, &profile, &blocklist);
    assert!(v_en
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::BelowMinCustomScore { .. })));

    let tiny_fake = fshare_candidate(
        "fake",
        "Movie.2024.1080p.WEB-DL.VietDub.mkv",
        "FK1",
        Some(12 * 1024 * 1024),
    );
    let v_fake = evaluate_candidate_with_runtime(&tiny_fake, None, &profile, &blocklist, Some(120));
    assert!(v_fake
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::RuntimeSizeTooSmall { .. })));
}

#[test]
fn upgrade_refuses_when_disabled_or_when_cutoff_already_met() {
    let blocklist = Blocklist::new();
    let remux = fshare_candidate("rmx", "Movie.2024.1080p.Remux.VietDub.mkv", "RMX1", None);

    let mut no_upgrade = ProfileRules::standard_1080p();
    no_upgrade.upgrade_allowed = false;
    let cur_720 = InstalledFile::new(QualityRung::WebDl720p, 0);
    let v1 = evaluate_candidate(&remux, Some(&cur_720), &no_upgrade, &blocklist);
    assert_eq!(v1.reasons(), &[JudgeReason::UpgradesDisabled]);

    let viet_profile = ProfileRules::vietnamese_vip_preferred();
    let cur_met = InstalledFile::new(QualityRung::WebDl1080p, 80);
    assert!(viet_profile.is_cutoff_met(&cur_met));
    let v2 = evaluate_candidate(&remux, Some(&cur_met), &viet_profile, &blocklist);
    assert!(v2
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::CutoffAlreadyMet { .. })));
}

#[test]
fn upgrade_accepts_higher_rung_or_same_rung_custom_format_gain_without_dropping_rung() {
    let profile = ProfileRules::vietnamese_vip_preferred();
    let blocklist = Blocklist::new();
    let current = InstalledFile::new(QualityRung::WebDl1080p, 0);
    assert!(!profile.is_cutoff_met(&current));

    let same_rung_viet = fshare_candidate(
        "viet1080",
        "Movie.2024.1080p.WEB-DL.VietDub.mkv",
        "V1",
        None,
    );
    let v_gain = evaluate_candidate(&same_rung_viet, Some(&current), &profile, &blocklist);
    assert!(v_gain.is_chosen());
    assert!(v_gain.reasons().iter().any(|r| matches!(
        r,
        JudgeReason::UpgradeCustomFormatGain {
            score_delta: 100,
            ..
        }
    )));

    let drop_rung_viet =
        fshare_candidate("viet720", "Movie.2024.720p.WEB-DL.VietDub.mkv", "V2", None);
    let v_drop = evaluate_candidate(&drop_rung_viet, Some(&current), &profile, &blocklist);
    assert!(v_drop
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::UpgradeDropsQuality { .. })));

    let same_rung_en = fshare_candidate("en1080", "Movie.2024.1080p.WEB-DL.mkv", "E1", None);
    let v_same = evaluate_candidate(&same_rung_en, Some(&current), &profile, &blocklist);
    assert!(v_same
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::UpgradeInsufficientCustomScore { .. })));

    let higher_rung = fshare_candidate("uhd", "Movie.2024.2160p.WEB-DL.mkv", "U1", None);
    let v_climb = evaluate_candidate(&higher_rung, Some(&current), &profile, &blocklist);
    assert!(v_climb.is_chosen());
    assert!(v_climb
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::UpgradeQualityClimb { .. })));
}

#[test]
fn protocol_delay_holds_native_torrent_while_choosing_fshare_or_torbox_immediately() {
    let mut profile = ProfileRules::standard_1080p();
    profile.torrent_hold_seconds = 1800;
    let blocklist = Blocklist::new();

    let bt = native_torrent_candidate("bt", "Show.S01E01.1080p.WEB-DL.mkv", HASH_A, 100, None);
    let v_bt = evaluate_candidate(&bt, None, &profile, &blocklist);
    assert!(v_bt.is_held());

    let tb = torbox_cached_candidate("tb", "Show.S01E01.1080p.WEB-DL.mkv", HASH_B, 100, None);
    let v_tb = evaluate_candidate(&tb, None, &profile, &blocklist);
    assert!(v_tb.is_chosen());
}

#[test]
fn profile_rules_serde_round_trip_and_flexible_sql_rules_json_parsing() {
    for preset in ProfileRules::default_presets() {
        let json = serde_json::to_string(&preset).unwrap();
        let decoded = ProfileRules::from_rules_json(&json).unwrap();
        assert_eq!(decoded, preset);
        assert_eq!(ProfileRules::preset_by_name(&preset.name), Some(preset));
    }

    let empty = ProfileRules::from_rules_json("{}").unwrap();
    assert!(empty.upgrade_allowed);
    assert!(!empty.allowed_qualities.is_empty());

    let flat_sql = r#"{
        "items": ["720p_web", "WEBDL-1080p", "Bluray-2160p Remux"],
        "cutoff": "WEBDL-1080p",
        "viet_dub": 100,
        "viet_sub": 80,
        "dv": 50,
        "hdr": 30
    }"#;
    let parsed = ProfileRules::from_rules_json(flat_sql).unwrap();
    assert_eq!(parsed.cutoff_quality, QualityRung::WebDl1080p);
    assert_eq!(
        parsed.allowed_qualities.last(),
        Some(&QualityRung::Remux2160p)
    );
    assert_eq!(parsed.custom_weights.viet_dub, 100);
    assert_eq!(parsed.custom_weights.dolby_vision, 50);
}

#[test]
fn failover_picks_torbox_when_fshare_blocklisted_and_torrent_when_both_blocklisted() {
    let profile = ProfileRules::standard_1080p();
    let name = "Oppenheimer.2023.1080p.WEB-DL.DDP5.1.H.265.mkv";
    let fs = fshare_candidate("fs", name, "FSH001", None);
    let tb = torbox_cached_candidate("tb", name, HASH_A, 120, None);
    let bt = native_torrent_candidate("bt", name, HASH_B, 85, None);
    let pool = vec![bt, tb.clone(), fs.clone()];

    let bl1 = Blocklist::new().with_dedupe_key(fs.locator.dedupe_key());
    let sel1 = pick_best_candidate(&pool, None, &profile, &bl1);
    assert_eq!(sel1.winner.as_ref().unwrap().candidate.id.as_str(), "tb");

    let bl2 = bl1.with_info_hash(HASH_A);
    let sel2 = pick_best_candidate(&pool, None, &profile, &bl2);
    assert_eq!(sel2.winner.as_ref().unwrap().candidate.id.as_str(), "bt");

    let bl3 = bl2.with_info_hash(HASH_B);
    let sel3 = pick_best_candidate(&pool, None, &profile, &bl3);
    assert!(sel3.winner.is_none());
}

#[test]
fn vietnamese_diacritics_long_tieng_and_phu_de_score_correctly() {
    let profile = ProfileRules::vietnamese_vip_preferred();
    let blocklist = Blocklist::new();

    let long_tieng = fshare_candidate(
        "lt",
        "Bố.Già.2021.1080p.WEB-DL.Lồng.Tiếng.mkv",
        "LT01",
        None,
    );
    let phu_de = fshare_candidate("pd", "Bố.Già.2021.1080p.WEB-DL.Phụ.Đề.mkv", "PD01", None);

    let v_lt = evaluate_candidate(&long_tieng, None, &profile, &blocklist);
    let v_pd = evaluate_candidate(&phu_de, None, &profile, &blocklist);
    assert_eq!(v_lt.custom_format_score(), Some(100));
    assert_eq!(v_pd.custom_format_score(), Some(80));
    assert!(v_lt.total_score().unwrap() > v_pd.total_score().unwrap());
}

#[test]
fn dual_viet_dub_and_viet_sub_outranks_single_track_and_records_audit_reasons() {
    let profile = ProfileRules::vietnamese_vip_preferred();
    let blocklist = Blocklist::new();
    let single = fshare_candidate("dub", "Mai.2024.1080p.WEB-DL.VietDub.mkv", "D1", None);
    let dual = fshare_candidate(
        "dual",
        "Mai.2024.1080p.WEB-DL.VietDub.VietSub.mkv",
        "D2",
        None,
    );

    let candidates = [single, dual];
    let sel = pick_best_candidate(&candidates, None, &profile, &blocklist);
    let win = sel.winner.unwrap();
    assert_eq!(win.candidate.id.as_str(), "dual");
    assert_eq!(win.verdict.custom_format_score(), Some(180));

    let points_sum: i64 = win
        .verdict
        .reasons()
        .iter()
        .map(|r| match r {
            JudgeReason::QualityRungAccepted { points, .. }
            | JudgeReason::CustomFormatMatched { points, .. }
            | JudgeReason::SourceTierPreference { points, .. } => i64::from(*points),
            _ => 0,
        })
        .sum();
    assert_eq!(Some(points_sum), win.verdict.total_score());
}

#[test]
fn ultra_hd_4k_preset_rejects_720p_accepts_1080p_and_upgrades_to_2160p_cutoff() {
    let profile = ProfileRules::ultra_hd_4k();
    let blocklist = Blocklist::new();

    let hd720 = fshare_candidate("720", "Dune.2024.720p.WEB-DL.mkv", "H1", None);
    assert!(evaluate_candidate(&hd720, None, &profile, &blocklist).is_rejected());

    let fhd = fshare_candidate("1080", "Dune.2024.1080p.WEB-DL.mkv", "F1", None);
    assert!(evaluate_candidate(&fhd, None, &profile, &blocklist).is_chosen());

    let installed_1080 = InstalledFile::new(QualityRung::WebDl1080p, 0);
    assert!(!profile.is_cutoff_met(&installed_1080));

    let uhd = fshare_candidate("2160", "Dune.2024.2160p.WEB-DL.DV.mkv", "U1", None);
    assert!(evaluate_candidate(&uhd, Some(&installed_1080), &profile, &blocklist).is_chosen());

    let installed_2160 = InstalledFile::new(QualityRung::WebDl2160p, 50);
    assert!(profile.is_cutoff_met(&installed_2160));
    let remux = fshare_candidate("rmx", "Dune.2024.2160p.Remux.DV.mkv", "R1", None);
    assert!(evaluate_candidate(&remux, Some(&installed_2160), &profile, &blocklist).is_rejected());
}

#[test]
fn runtime_size_ceiling_and_zero_byte_payload_are_hard_rejected() {
    let mut profile = ProfileRules::standard_1080p();
    profile.max_mib_per_min = Some(50.0);
    let blocklist = Blocklist::new();

    let oversized = fshare_candidate(
        "huge",
        "Show.S01E01.1080p.Remux.mkv",
        "HG1",
        Some(10 * 1024 * 1024 * 1024),
    );
    let v_huge = evaluate_candidate_with_runtime(&oversized, None, &profile, &blocklist, Some(60));
    assert!(v_huge
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::RuntimeSizeTooLarge { .. })));

    let zero_bytes = fshare_candidate("zero", "Show.S01E01.1080p.WEB-DL.mkv", "ZR1", Some(0));
    let v_zero = evaluate_candidate(&zero_bytes, None, &profile, &blocklist);
    assert!(v_zero
        .reasons()
        .iter()
        .any(|r| matches!(r, JudgeReason::RuntimeSizeTooSmall { .. })));
}

#[test]
fn unknown_quality_release_is_rejected_while_fshare_resolution_only_is_accepted() {
    let profile = ProfileRules::vietnamese_vip_preferred();
    let blocklist = Blocklist::new();

    let unknown = fshare_candidate("unk", "Mystery.Release.2024.mkv", "U01", None);
    let v_unk = evaluate_candidate(&unknown, None, &profile, &blocklist);
    assert_eq!(v_unk.reasons(), &[JudgeReason::UnknownQuality]);

    let res_only = fshare_candidate("res", "Mai.2024.1080p.VietDub.mkv", "R01", None);
    let v_res = evaluate_candidate(&res_only, None, &profile, &blocklist);
    assert_eq!(v_res.quality(), Some(QualityRung::WebRip1080p));
    assert!(v_res.is_chosen());
}

#[test]
fn trailing_and_bracketed_release_groups_are_checked_against_blocked_groups() {
    let mut profile = ProfileRules::standard_1080p();
    profile.blocked_groups = vec!["YTS".to_owned()];
    let blocklist = Blocklist::new();

    let trailing = fshare_candidate(
        "yts",
        "[Vietsub] Movie.2024.1080p.WEBRip.x264-YTS.mp4",
        "YT1",
        None,
    );
    let verdict = evaluate_candidate(&trailing, None, &profile, &blocklist);
    assert!(verdict.reasons().iter().any(|r| matches!(
        r,
        JudgeReason::BlockedGroup { group } if group.eq_ignore_ascii_case("YTS")
    )));
}

#[test]
fn installed_file_from_release_name_and_rung_ladder_monotonicity() {
    for pair in QualityRung::ALL.windows(2) {
        assert!(pair[0] < pair[1]);
        assert!(pair[0].base_points() < pair[1].base_points());
        assert_eq!(QualityRung::parse_flexible(pair[0].as_str()), Some(pair[0]));
    }

    let profile = ProfileRules::vietnamese_vip_preferred();
    let installed =
        InstalledFile::from_release_name("Mai.2024.1080p.WEB-DL.DV.VietSub.mkv", &profile).unwrap();
    assert_eq!(installed.quality, QualityRung::WebDl1080p);
    assert_eq!(installed.custom_format_score, 130);

    let port_profile = profile.to_quality_profile(3);
    assert_eq!(port_profile.id, 3);
    assert_eq!(port_profile.name, "Vietnamese VIP Preferred");
    assert!(port_profile.items.contains(&"Remux-2160p".to_owned()));
}
