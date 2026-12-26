//! Comprehensive unit test suite for Bazarr-lite (`ports::subtitles`, `scorer`, `service`).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;

use super::{
    normalize_and_validate_subtitle, rank_candidates, score_candidate, sidecar_path_for,
    EnsureSubtitlesOptions, FakeSidecarWriter, FakeSubtitleProvider, SubtitleSatisfied,
    SubtitleService, SubtitleVetoReason,
};
use crate::{
    app::embedded_arr::{
        CatalogEpisode, CatalogFile, CatalogMediaKind, CatalogMovie, CatalogSeason, CatalogSeries,
        EmbeddedCatalogStore, FakeEmbeddedCatalogStore,
    },
    domain::{
        error::ErrorClass,
        media::{ExternalIds, MediaKind, MediaRef},
        media_probe::{probe_bytes, ContainerFormat, MediaProbeReport, SubtitleTrackInfo},
        CoreError, Timestamp,
    },
    ports::{
        canonical_subtitle_lang, normalize_subtitle_format, normalize_subtitle_lang,
        normalize_subtitle_languages, Clock, FileOps, LinkKind, SidecarWriter,
        StagingSidecarWriter, SubtitleCandidate, SubtitleLang, SubtitlePayload, SubtitleProvider,
        SubtitleQuery,
    },
    testing::{FakeClock, FakeFileOps},
};

const VIET_SRT_SAMPLE: &str = "\
1
00:00:01,200 --> 00:00:04,500
Xin chào thế giới! Tiếng Việt đầy đủ dấu.

2
00:00:05,000 --> 00:00:08,900
Đừng bỏ lỡ những khoảnh khắc tuyệt vời ở Đà Nẵng & Hà Nội.
";

const ENG_SRT_SAMPLE: &str = "\
1
00:00:01,200 --> 00:00:04,500
Hello world! Clean English dialogue subtitle.

2
00:00:05,000 --> 00:00:08,900
Don't miss these wonderful moments.
";

const VIET_ASS_SAMPLE: &str = "\
[Script Info]
Title: Vietnamese Styled Subtitles
ScriptType: v4.00+

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour
Style: Default,Arial,20,&H00FFFFFF

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:01.00,0:00:04.50,Default,,0,0,0,,Chào mừng bạn đến với Sài Gòn rực rỡ!
";

// --- Synthetic MKV (EBML) builder for genuine MediaProbeReport verification ---

fn ebml_el(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(id);
    let len = payload.len();
    if len < 0x7F {
        out.push(0x80 | (len as u8));
    } else {
        out.push(0x40 | ((len >> 8) as u8));
        out.push((len & 0xFF) as u8);
    }
    out.extend_from_slice(payload);
    out
}

fn build_synthetic_mkv_with_subs(sub_langs: &[&str]) -> Vec<u8> {
    let mut header_body = ebml_el(&[0x42, 0x86], &[1]);
    header_body.extend_from_slice(&ebml_el(&[0x42, 0x82], b"matroska"));
    let mut mkv = ebml_el(&[0x1A, 0x45, 0xDF, 0xA3], &header_body);

    let mut tracks = Vec::new();
    let mut video = ebml_el(&[0xB0], &1920u16.to_be_bytes());
    video.extend_from_slice(&ebml_el(&[0xBA], &1080u16.to_be_bytes()));
    let mut v_entry = ebml_el(&[0x83], &[1]);
    v_entry.extend_from_slice(&ebml_el(&[0x86], b"V_MPEGH/ISO/HEVC"));
    v_entry.extend_from_slice(&ebml_el(&[0xE0], &video));
    tracks.extend_from_slice(&ebml_el(&[0xAE], &v_entry));

    for &lang in sub_langs {
        let mut s_entry = ebml_el(&[0x83], &[17]);
        s_entry.extend_from_slice(&ebml_el(&[0x86], b"S_TEXT/UTF8"));
        s_entry.extend_from_slice(&ebml_el(&[0x22, 0xB5, 0x9C], lang.as_bytes()));
        tracks.extend_from_slice(&ebml_el(&[0xAE], &s_entry));
    }
    let seg_body = ebml_el(&[0x16, 0x54, 0xAE, 0x6B], &tracks);
    mkv.extend_from_slice(&ebml_el(&[0x18, 0x53, 0x80, 0x67], &seg_body));
    mkv
}

struct TestHarness {
    catalog: Arc<FakeEmbeddedCatalogStore>,
    fs: Arc<FakeFileOps>,
    writer: Arc<FakeSidecarWriter>,
    clock: Arc<FakeClock>,
}

impl TestHarness {
    fn new() -> Self {
        let fs = Arc::new(FakeFileOps::new());
        let writer = Arc::new(FakeSidecarWriter::for_fake_fs(Arc::clone(&fs)));
        Self {
            catalog: Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults()),
            fs,
            writer,
            clock: Arc::new(FakeClock::new(Timestamp(1_700_000_000_000))),
        }
    }

    fn service(&self, providers: Vec<Arc<dyn SubtitleProvider>>) -> SubtitleService {
        SubtitleService::new(
            Arc::clone(&self.catalog) as Arc<dyn EmbeddedCatalogStore>,
            Arc::clone(&self.fs) as Arc<dyn FileOps>,
            providers,
            Arc::clone(&self.clock) as Arc<dyn Clock>,
        )
        .with_sidecar_writer(Arc::clone(&self.writer) as Arc<dyn SidecarWriter>)
    }

    async fn seed_movie_file(
        &self,
        title: &str,
        year: u16,
        video_path: &str,
        release_name: Option<&str>,
        probed: Option<&MediaProbeReport>,
    ) -> i64 {
        let rf = self
            .catalog
            .add_root_folder(crate::ports::LibraryKind::Radarr, "/movies", 1000)
            .await
            .unwrap();
        let movie = self
            .catalog
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 693134,
                    imdb_id: Some("tt15239678".to_owned()),
                    title: title.to_owned(),
                    title_folded: title.to_lowercase(),
                    year: Some(year),
                    status: "released".to_owned(),
                    minimum_availability: "released".to_owned(),
                    root_folder_id: rf.id,
                    folder_path: format!("/movies/{title} ({year})"),
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogMovie::default()
                },
                1000,
            )
            .await
            .unwrap();

        self.fs.add_dir(Path::new(video_path).parent().unwrap());
        self.fs.add_file(video_path, 4_000_000_000);
        let probed_json = probed
            .map(|r| serde_json::to_string(r).unwrap())
            .unwrap_or_else(|| "{}".to_owned());

        let swap = self
            .catalog
            .register_movie_file(
                movie.id,
                &CatalogFile {
                    kind: CatalogMediaKind::Movie,
                    relative_path: Path::new(video_path)
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    absolute_path: video_path.to_owned(),
                    size_bytes: 4_000_000_000,
                    quality_name: "WEB-DL-1080p".to_owned(),
                    quality_score: 120,
                    original_release: release_name.map(str::to_owned),
                    placed_kind: "hardlink".to_owned(),
                    probed_json,
                    ..CatalogFile::default()
                },
                true,
                1000,
            )
            .await
            .unwrap();
        swap.stored.id
    }

    async fn seed_episode_file(
        &self,
        series_title: &str,
        season: u32,
        episode: u32,
        video_path: &str,
        release_name: Option<&str>,
    ) -> i64 {
        let rf = self
            .catalog
            .add_root_folder(crate::ports::LibraryKind::Sonarr, "/tv", 1000)
            .await
            .unwrap();
        let series = self
            .catalog
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 403294,
                    tmdb_id: Some(136315),
                    imdb_id: Some("tt14269590".to_owned()),
                    title: series_title.to_owned(),
                    title_folded: series_title.to_lowercase(),
                    year: Some(2024),
                    series_type: "standard".to_owned(),
                    status: "continuing".to_owned(),
                    root_folder_id: rf.id,
                    folder_path: format!("/tv/{series_title}"),
                    season_folder: true,
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogSeries::default()
                },
                &[CatalogSeason {
                    series_id: 0,
                    season_number: season,
                    monitored: true,
                    poster: None,
                    overview: None,
                }],
                &[CatalogEpisode {
                    series_id: 0,
                    season_number: season,
                    episode_number: episode,
                    title: format!("Episode {episode}"),
                    monitored: true,
                    ..CatalogEpisode::default()
                }],
                1000,
            )
            .await
            .unwrap();

        self.fs.add_dir(Path::new(video_path).parent().unwrap());
        self.fs.add_file(video_path, 1_500_000_000);
        let swap = self
            .catalog
            .register_episode_file(
                series.id,
                &[(season, episode)],
                &CatalogFile {
                    kind: CatalogMediaKind::Episode,
                    relative_path: Path::new(video_path)
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    absolute_path: video_path.to_owned(),
                    size_bytes: 1_500_000_000,
                    quality_name: "WEB-DL-1080p".to_owned(),
                    quality_score: 120,
                    original_release: release_name.map(str::to_owned),
                    placed_kind: "hardlink".to_owned(),
                    probed_json: "{}".to_owned(),
                    ..CatalogFile::default()
                },
                true,
                1000,
            )
            .await
            .unwrap();
        swap.stored.id
    }
}

fn movie_query(release_name: Option<&str>, include_hi: bool) -> SubtitleQuery {
    SubtitleQuery {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(693134),
                tvdb: None,
                imdb: Some("tt15239678".to_owned()),
            },
            title: "Dune Part Two".to_owned(),
            year: Some(2024),
        },
        title: "Dune Part Two".to_owned(),
        year: Some(2024),
        imdb_id: Some("tt15239678".to_owned()),
        tmdb_id: Some(693134),
        season: None,
        episode: None,
        release_name: release_name.map(str::to_owned),
        file_size_bytes: Some(4_000_000_000),
        languages: vec!["vi".to_owned(), "en".to_owned()],
        include_hearing_impaired: include_hi,
        video_path: None,
    }
}

fn episode_query(season: u32, episode: u32, release_name: Option<&str>) -> SubtitleQuery {
    SubtitleQuery {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(136315),
                tvdb: Some(403294),
                imdb: Some("tt14269590".to_owned()),
            },
            title: "Shogun".to_owned(),
            year: Some(2024),
        },
        title: "Shogun".to_owned(),
        year: Some(2024),
        imdb_id: Some("tt14269590".to_owned()),
        tmdb_id: Some(136315),
        season: Some(season),
        episode: Some(episode),
        release_name: release_name.map(str::to_owned),
        file_size_bytes: Some(1_500_000_000),
        languages: vec!["vi".to_owned(), "en".to_owned()],
        include_hearing_impaired: false,
        video_path: None,
    }
}

fn make_cand(
    provider: &str,
    id: &str,
    lang: &str,
    release: &str,
    fmt: &str,
    hash: bool,
    dl_count: u64,
) -> SubtitleCandidate {
    SubtitleCandidate {
        provider: provider.to_owned(),
        download_id: id.to_owned(),
        language: lang.to_owned(),
        release_name: release.to_owned(),
        format: fmt.to_owned(),
        hearing_impaired: false,
        forced: false,
        download_count: dl_count,
        hash_matched: hash,
    }
}

// ============================================================================
// 1–2: Language, Format & Sidecar Path Normalization
// ============================================================================

#[test]
fn t01_subtitle_lang_normalizes_vi_vie_vietnamese_and_en_eng_english() {
    for raw in [
        "vi",
        "VI",
        "vie",
        "VIE",
        "vietnamese",
        "Vietnamese",
        "vi-VN",
        "vi_vn",
        "viet",
    ] {
        assert_eq!(
            SubtitleLang::parse(raw),
            Some(SubtitleLang::Vi),
            "failed: {raw}"
        );
        assert_eq!(canonical_subtitle_lang(raw), Some("vi"));
        assert_eq!(normalize_subtitle_lang(raw).as_deref(), Some("vi"));
    }
    for raw in [
        "en", "EN", "eng", "ENG", "english", "English", "en-US", "en_GB",
    ] {
        assert_eq!(
            SubtitleLang::parse(raw),
            Some(SubtitleLang::En),
            "failed: {raw}"
        );
        assert_eq!(canonical_subtitle_lang(raw), Some("en"));
        assert_eq!(normalize_subtitle_lang(raw).as_deref(), Some("en"));
    }
    for bad in ["", "   ", "und", "mul", "zxx", "unknown", "000"] {
        assert_eq!(
            normalize_subtitle_lang(bad),
            None,
            "expected None for {bad}"
        );
    }
    let deduped = normalize_subtitle_languages(&[
        "vie".to_owned(),
        "Vietnamese".to_owned(),
        "ENG".to_owned(),
        "en-US".to_owned(),
    ]);
    assert_eq!(deduped, vec!["vi".to_owned(), "en".to_owned()]);
    assert_eq!(SubtitleLang::Vi.iso3(), "vie");
    assert_eq!(SubtitleLang::En.iso3(), "eng");
    assert_eq!(SubtitleLang::Vi.display_name(), "Vietnamese");
    assert_eq!(SubtitleLang::En.to_string(), "en");
}

#[test]
fn t02_subtitle_format_normalization_and_sidecar_path_builder() {
    assert_eq!(normalize_subtitle_format(".SRT"), Some("srt"));
    assert_eq!(normalize_subtitle_format("subrip"), Some("srt"));
    assert_eq!(normalize_subtitle_format("ASS"), Some("ass"));
    assert_eq!(normalize_subtitle_format(".ssa"), Some("ssa"));
    assert_eq!(normalize_subtitle_format("WebVTT"), Some("vtt"));
    assert_eq!(normalize_subtitle_format("exe"), None);

    let movie_sidecar = sidecar_path_for(
        Path::new("/movies/Movie (2024)/Movie (2024).mkv"),
        "Vietnamese",
        ".SRT",
    )
    .unwrap();
    assert_eq!(
        movie_sidecar,
        PathBuf::from("/movies/Movie (2024)/Movie (2024).vi.srt")
    );

    let ep_sidecar = sidecar_path_for(
        Path::new("/tv/Show/Season 01/Show - S01E01.mp4"),
        "eng",
        "ass",
    )
    .unwrap();
    assert_eq!(
        ep_sidecar,
        PathBuf::from("/tv/Show/Season 01/Show - S01E01.en.ass")
    );
}

// ============================================================================
// 3–7: Embedded-Track Check via MediaProbeReport & Existing Sidecars
// ============================================================================

#[tokio::test]
async fn t03_skips_external_search_when_vie_and_eng_tracks_embedded_in_mkv() {
    let mkv = build_synthetic_mkv_with_subs(&["vie", "eng"]);
    let probe = probe_bytes(&mkv, Some("Movie (2024).mkv")).unwrap();
    assert_eq!(probe.container, ContainerFormat::Matroska);
    assert!(probe.has_embedded_subtitle_lang("vi"));
    assert!(probe.has_embedded_subtitle_lang("en"));

    let h = TestHarness::new();
    let file_id = h
        .seed_movie_file(
            "Movie",
            2024,
            "/movies/Movie (2024)/Movie (2024).mkv",
            Some("Movie.2024.1080p.BluRay.x265-GRP"),
            Some(&probe),
        )
        .await;

    let provider = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
    let svc = h.service(vec![provider.clone()]);

    let report = svc
        .ensure_subtitles_for_file(file_id, &EnsureSubtitlesOptions::default())
        .await
        .unwrap();

    assert_eq!(provider.search_count(), 0, "must skip external search");
    assert_eq!(provider.download_count(), 0);
    assert_eq!(
        report.outcomes,
        vec![
            SubtitleSatisfied::AlreadyEmbedded {
                language: "vi".to_owned()
            },
            SubtitleSatisfied::AlreadyEmbedded {
                language: "en".to_owned()
            },
        ]
    );
    let stored = svc.list_subtitles_for_file(file_id).await.unwrap();
    assert_eq!(stored.len(), 2);
    assert!(stored.iter().all(|r| r.format == "embedded"));
}

#[tokio::test]
async fn t04_skips_vie_embedded_track_but_downloads_missing_english_sidecar() {
    let mkv = build_synthetic_mkv_with_subs(&["vie"]);
    let probe = probe_bytes(&mkv, Some("Mai (2024).mkv")).unwrap();

    let h = TestHarness::new();
    let video_path = "/movies/Mai (2024)/Mai (2024).mkv";
    let file_id = h
        .seed_movie_file(
            "Mai",
            2024,
            video_path,
            Some("Mai.2024.1080p.WEB-DL.DDP5.1.H.264-FLUX"),
            Some(&probe),
        )
        .await;

    let provider = Arc::new(FakeSubtitleProvider::new("subdl"));
    provider.add_candidate(make_cand(
        "subdl",
        "dl-en-1",
        "eng",
        "Mai.2024.1080p.WEB-DL.DDP5.1.H.264-FLUX",
        "srt",
        true,
        420,
    ));
    provider.add_payload(
        "dl-en-1",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: ENG_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );

    let svc = h.service(vec![provider.clone()]);
    let report = svc
        .ensure_subtitles_for_file(file_id, &EnsureSubtitlesOptions::default())
        .await
        .unwrap();

    assert_eq!(provider.search_count(), 1);
    assert_eq!(
        provider.search_queries()[0].languages,
        vec!["en".to_owned()],
        "must only query external provider for missing 'en', never 'vi'"
    );
    assert_eq!(
        report.outcomes[0],
        SubtitleSatisfied::AlreadyEmbedded {
            language: "vi".to_owned()
        }
    );
    let expected_en = PathBuf::from("/movies/Mai (2024)/Mai (2024).en.srt");
    assert!(matches!(
        &report.outcomes[1],
        SubtitleSatisfied::Downloaded { language, path, .. }
        if language == "en" && path == &expected_en
    ));
    assert!(h.fs.exists(&expected_en).await.unwrap());
}

#[tokio::test]
async fn t05_skips_external_search_when_on_disk_sidecars_already_exist() {
    let h = TestHarness::new();
    let video_path = "/movies/Past Lives (2023)/Past Lives (2023).mkv";
    let file_id = h
        .seed_movie_file("Past Lives", 2023, video_path, None, None)
        .await;

    let vi_path = PathBuf::from("/movies/Past Lives (2023)/Past Lives (2023).vi.srt");
    let en_path = PathBuf::from("/movies/Past Lives (2023)/Past Lives (2023).eng.ass");
    h.fs.add_file(&vi_path, 1024);
    h.fs.add_file(&en_path, 2048);

    let provider = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
    let svc = h.service(vec![provider.clone()]);

    let report = svc
        .ensure_subtitles_for_file(file_id, &EnsureSubtitlesOptions::default())
        .await
        .unwrap();

    assert_eq!(provider.search_count(), 0);
    assert_eq!(
        report.outcomes,
        vec![
            SubtitleSatisfied::AlreadySidecar {
                language: "vi".to_owned(),
                path: vi_path,
                format: "srt".to_owned(),
            },
            SubtitleSatisfied::AlreadySidecar {
                language: "en".to_owned(),
                path: en_path,
                format: "ass".to_owned(),
            },
        ]
    );
}

#[tokio::test]
async fn t06_force_true_redownloads_and_overwrites_existing_sidecar() {
    let h = TestHarness::new();
    let video_path = "/movies/Dune (2024)/Dune (2024).mkv";
    let file_id = h
        .seed_movie_file("Dune", 2024, video_path, None, None)
        .await;
    let vi_sidecar = PathBuf::from("/movies/Dune (2024)/Dune (2024).vi.srt");
    h.fs.add_file(&vi_sidecar, 12);

    let provider = Arc::new(FakeSubtitleProvider::new("subdl"));
    provider.add_candidate(make_cand(
        "subdl",
        "vi-fresh",
        "vi",
        "Dune.2024.1080p.WEB-DL",
        "srt",
        true,
        900,
    ));
    provider.add_payload(
        "vi-fresh",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: VIET_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );

    let svc = h.service(vec![provider.clone()]);
    let report = svc
        .ensure_subtitles_for_file(
            file_id,
            &EnsureSubtitlesOptions {
                languages: vec!["vi".to_owned()],
                force: true,
                ..EnsureSubtitlesOptions::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(provider.search_count(), 1);
    assert_eq!(provider.download_count(), 1);
    assert!(matches!(
        &report.outcomes[0],
        SubtitleSatisfied::Downloaded { language, path, .. }
        if language == "vi" && path == &vi_sidecar
    ));
    let text = h.writer.read_utf8(&vi_sidecar).unwrap();
    assert!(text.contains("Đà Nẵng & Hà Nội"));
}

#[tokio::test]
async fn t07_probe_override_detects_bcp47_vi_vn_embedded_track() {
    let h = TestHarness::new();
    let file_id = h
        .seed_movie_file(
            "Clip",
            2024,
            "/movies/Clip (2024)/Clip (2024).webm",
            None,
            None,
        )
        .await;
    let probe = MediaProbeReport {
        container: ContainerFormat::WebM,
        video_tracks: Vec::new(),
        audio_tracks: Vec::new(),
        subtitle_tracks: vec![SubtitleTrackInfo {
            codec: "WebVTT".to_owned(),
            language: Some("vi-VN".to_owned()),
            title: Some("Tiếng Việt".to_owned()),
            forced: false,
            hearing_impaired: false,
        }],
    };

    let provider = Arc::new(FakeSubtitleProvider::new("podnapisi"));
    let svc = h.service(vec![provider.clone()]);
    let report = svc
        .ensure_subtitles_for_file(
            file_id,
            &EnsureSubtitlesOptions {
                languages: vec!["Vietnamese".to_owned()],
                probe_override: Some(probe),
                ..EnsureSubtitlesOptions::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(provider.search_count(), 0);
    assert_eq!(
        report.outcomes,
        vec![SubtitleSatisfied::AlreadyEmbedded {
            language: "vi".to_owned()
        }]
    );
}

// ============================================================================
// 8–12: Vietnamese UTF-8 BOM/Encoding Normalizer & Sidecar Writer
// ============================================================================

#[tokio::test]
async fn t08_downloads_missing_vi_and_en_srt_sidecars_with_vietnamese_utf8_intact() {
    let h = TestHarness::new();
    let video_path = "/movies/Dune Part Two (2024)/Dune Part Two (2024).mkv";
    let file_id = h
        .seed_movie_file(
            "Dune Part Two",
            2024,
            video_path,
            Some("Dune.Part.Two.2024.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-FLUX"),
            None,
        )
        .await;

    let provider = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
    provider.add_candidate(make_cand(
        "opensubtitles",
        "os-vi-1",
        "Vietnamese",
        "Dune.Part.Two.2024.2160p.WEB-DL.H.265-FLUX",
        "srt",
        true,
        2_500,
    ));
    provider.add_candidate(make_cand(
        "opensubtitles",
        "os-en-1",
        "English",
        "Dune.Part.Two.2024.2160p.WEB-DL.H.265-FLUX",
        "srt",
        true,
        15_000,
    ));
    provider.add_payload(
        "os-vi-1",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: VIET_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );
    provider.add_payload(
        "os-en-1",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: ENG_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );

    let svc = h.service(vec![provider.clone()]);
    let report = svc
        .ensure_subtitles_for_file(file_id, &EnsureSubtitlesOptions::default())
        .await
        .unwrap();

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let vi_path = PathBuf::from("/movies/Dune Part Two (2024)/Dune Part Two (2024).vi.srt");
    let en_path = PathBuf::from("/movies/Dune Part Two (2024)/Dune Part Two (2024).en.srt");
    assert!(h.fs.exists(&vi_path).await.unwrap());
    assert!(h.fs.exists(&en_path).await.unwrap());

    let vi_text = h.writer.read_utf8(&vi_path).unwrap();
    assert!(vi_text.contains("Xin chào thế giới! Tiếng Việt đầy đủ dấu."));
    assert!(vi_text.contains("Đừng bỏ lỡ những khoảnh khắc tuyệt vời ở Đà Nẵng & Hà Nội."));

    let en_text = h.writer.read_utf8(&en_path).unwrap();
    assert!(en_text.contains("Hello world! Clean English dialogue subtitle."));

    let records = svc.list_subtitles_for_file(file_id).await.unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].language, "en");
    assert_eq!(records[1].language, "vi");
}

#[test]
fn t09_strips_utf8_bom_and_normalizes_crlf_preserving_vietnamese() {
    let mut raw = vec![0xEF, 0xBB, 0xBF];
    let crlf_viet = "1\r\n00:00:01,000 --> 00:00:03,500\r\nPhụ đề Tiếng Việt chuẩn xác: ă â đ ê ô ơ ư Ắ Ầ Ẩ Ẫ Ậ!\r\n";
    raw.extend_from_slice(crlf_viet.as_bytes());

    let normalized = normalize_and_validate_subtitle(
        &SubtitlePayload {
            format: "srt".to_owned(),
            bytes: raw,
        },
        Some("srt"),
    )
    .unwrap();

    assert_eq!(normalized.format, "srt");
    assert!(!normalized.text.starts_with('\u{FEFF}'));
    assert!(!normalized.text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));
    assert!(!normalized.text.contains('\r'));
    assert!(normalized
        .text
        .contains("Phụ đề Tiếng Việt chuẩn xác: ă â đ ê ô ơ ư Ắ Ầ Ẩ Ẫ Ậ!"));
}

#[test]
fn t10_decodes_utf16_le_and_be_bom_vietnamese_subtitles_to_clean_utf8() {
    let cue = "1\r\n00:00:02,000 --> 00:00:05,000\r\nƯớc mơ tuổi trẻ Việt Nam.\r\n";
    let mut le_bytes = vec![0xFF, 0xFE];
    let mut be_bytes = vec![0xFE, 0xFF];
    for unit in cue.encode_utf16() {
        le_bytes.extend_from_slice(&unit.to_le_bytes());
        be_bytes.extend_from_slice(&unit.to_be_bytes());
    }

    let from_le = normalize_and_validate_subtitle(
        &SubtitlePayload {
            format: "srt".to_owned(),
            bytes: le_bytes,
        },
        None,
    )
    .unwrap();
    let from_be = normalize_and_validate_subtitle(
        &SubtitlePayload {
            format: "srt".to_owned(),
            bytes: be_bytes,
        },
        None,
    )
    .unwrap();

    assert_eq!(from_le.format, "srt");
    assert_eq!(from_le.text, from_be.text);
    assert!(from_le.text.contains("Ước mơ tuổi trẻ Việt Nam."));
}

#[test]
fn t11_validates_ass_script_info_and_preserves_styled_vietnamese() {
    let norm = normalize_and_validate_subtitle(
        &SubtitlePayload {
            format: "ass".to_owned(),
            bytes: VIET_ASS_SAMPLE.as_bytes().to_vec(),
        },
        Some("ass"),
    )
    .unwrap();
    assert_eq!(norm.format, "ass");
    assert!(norm.text.contains("Chào mừng bạn đến với Sài Gòn rực rỡ!"));
}

#[test]
fn t12_validates_webvtt_and_corrects_mislabeled_ass_payload() {
    let vtt = "WEBVTT\n\n00:01.000 --> 00:04.000\nXin chào WebVTT!\n";
    let norm_vtt = normalize_and_validate_subtitle(
        &SubtitlePayload {
            format: "vtt".to_owned(),
            bytes: vtt.as_bytes().to_vec(),
        },
        None,
    )
    .unwrap();
    assert_eq!(norm_vtt.format, "vtt");

    // Provider declared "srt", but archive actually extracted an ASS script:
    let norm_ass = normalize_and_validate_subtitle(
        &SubtitlePayload {
            format: "srt".to_owned(),
            bytes: VIET_ASS_SAMPLE.as_bytes().to_vec(),
        },
        Some("srt"),
    )
    .unwrap();
    assert_eq!(norm_ass.format, "ass");
}

// ============================================================================
// 13–15: Rejecting HTML Error Pages & Binary Junk + Fallback Recovery
// ============================================================================

#[test]
fn t13_rejects_html_error_pages_disguised_as_srt() {
    let html_pages = [
        "<!DOCTYPE html><html><head><title>502 Bad Gateway</title></head><body><!-- 00:00:01,000 --> 00:00:02,000 -->cloudflare</body></html>",
        "<html><body><h1>429 Too Many Requests</h1></body></html>",
        "<?xml version=\"1.0\"?><error>Invalid API key</error>",
        "{\"status\":403,\"error\":\"quota exceeded\"}",
        "Just some random error text with no subtitle timestamps at all",
    ];
    for sample in html_pages {
        let err = normalize_and_validate_subtitle(
            &SubtitlePayload {
                format: "srt".to_owned(),
                bytes: sample.as_bytes().to_vec(),
            },
            Some("srt"),
        )
        .unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Invalid, "must reject: {sample}");
    }
}

#[test]
fn t14_rejects_binary_archives_nul_bytes_and_empty_payloads() {
    let bad_payloads: [&[u8]; 5] = [
        b"",
        b"PK\x03\x04\x14\x00\x00\x00fake-zip-archive",
        &[0x1F, 0x8B, 0x08, 0x00, 0xAA, 0xBB],
        b"\x7FELF\x02\x01\x01\x00binary",
        b"1\n00:00:01,000 --> 00:00:02,000\nhas\x00nul\n",
    ];
    for raw in bad_payloads {
        let err = normalize_and_validate_subtitle(
            &SubtitlePayload {
                format: "srt".to_owned(),
                bytes: raw.to_vec(),
            },
            Some("srt"),
        )
        .unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Invalid);
    }
}

#[tokio::test]
async fn t15_ensure_falls_back_when_top_candidate_returns_html_error_page() {
    let h = TestHarness::new();
    let video_path = "/movies/Arrival (2016)/Arrival (2016).mkv";
    let file_id = h
        .seed_movie_file(
            "Arrival",
            2016,
            video_path,
            Some("Arrival.2016.1080p.BluRay-SPARKS"),
            None,
        )
        .await;

    let provider = Arc::new(FakeSubtitleProvider::new("podnapisi"));
    provider.add_candidate(make_cand(
        "podnapisi",
        "bad-html",
        "vi",
        "Arrival.2016.1080p.BluRay-SPARKS",
        "srt",
        true,
        5_000,
    ));
    provider.add_candidate(make_cand(
        "podnapisi",
        "good-vi",
        "vi",
        "Arrival.2016.1080p.BluRay",
        "srt",
        false,
        200,
    ));
    provider.add_payload(
        "bad-html",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: b"<!DOCTYPE html><html><body>503 Service Unavailable</body></html>".to_vec(),
        },
    );
    provider.add_payload(
        "good-vi",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: VIET_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );

    let svc = h.service(vec![provider.clone()]);
    let report = svc
        .ensure_subtitles_for_file(
            file_id,
            &EnsureSubtitlesOptions {
                languages: vec!["vi".to_owned()],
                ..EnsureSubtitlesOptions::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(provider.downloaded_ids(), vec!["bad-html", "good-vi"]);
    assert_eq!(report.errors.len(), 1);
    let target = PathBuf::from("/movies/Arrival (2016)/Arrival (2016).vi.srt");
    assert!(matches!(
        &report.outcomes[0],
        SubtitleSatisfied::Downloaded { path, .. } if path == &target
    ));
    assert!(h.writer.read_utf8(&target).unwrap().contains("Tiếng Việt"));
}

// ============================================================================
// 16–21: Deterministic Scorer & Episode / Year Hard-Vetoes
// ============================================================================

#[test]
fn t16_rejects_mismatched_s01e03_and_s02e02_candidates_for_s01e02() {
    let query = episode_query(
        1,
        2,
        Some("Shogun.2024.S01E02.1080p.WEB-DL.DDP5.1.H.264-NTb"),
    );

    let wrong_ep = make_cand(
        "opensubtitles",
        "wrong-e03",
        "vi",
        "Shogun.2024.S01E03.1080p.WEB-DL.DDP5.1.H.264-NTb",
        "srt",
        true,
        999_999,
    );
    assert!(matches!(
        score_candidate(&query, &wrong_ep),
        Err(SubtitleVetoReason::EpisodeMismatch {
            expected_season: 1,
            expected_episode: 2,
            found_season: Some(1),
            ..
        })
    ));

    let wrong_season = make_cand(
        "subdl",
        "wrong-s02",
        "vi",
        "Shogun.2024.S02E02.1080p.WEB-DL-NTb",
        "srt",
        false,
        50_000,
    );
    assert!(matches!(
        score_candidate(&query, &wrong_season),
        Err(SubtitleVetoReason::EpisodeMismatch {
            expected_season: 1,
            expected_episode: 2,
            found_season: Some(2),
            ..
        })
    ));

    let wrong_nxnn = make_cand(
        "podnapisi",
        "1x04",
        "en",
        "Shogun 1x04 HDTV",
        "srt",
        false,
        100,
    );
    assert!(score_candidate(&query, &wrong_nxnn).is_err());

    let exact_match = make_cand(
        "subdl",
        "good-e02",
        "vi",
        "Shogun.2024.S01E02.1080p.WEB-DL.DDP5.1.H.264-NTb",
        "srt",
        false,
        300,
    );
    let multi_ep = make_cand(
        "subdl",
        "multi-e01e02",
        "en",
        "Shogun.2024.S01E01-E02.1080p.WEB-DL",
        "srt",
        false,
        150,
    );

    let ranked = rank_candidates(
        &query,
        &[wrong_ep, wrong_season, wrong_nxnn, exact_match, multi_ep],
    );
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].candidate.download_id, "good-e02");
    assert_eq!(ranked[0].breakdown.episode_bonus, 80);
    assert_eq!(ranked[1].candidate.download_id, "multi-e01e02");
    assert_eq!(ranked[1].breakdown.episode_bonus, 80);
}

#[test]
fn t17_hash_matched_bonus_120_outranks_non_hash_candidates() {
    let query = movie_query(Some("Dune.Part.Two.2024.1080p.WEB-DL-FLUX"), false);
    let hash_hit = make_cand(
        "opensubtitles",
        "hash-1",
        "vi",
        "Dune.Part.Two.2024",
        "srt",
        true,
        10,
    );
    let token_only = make_cand(
        "subdl",
        "tok-1",
        "vi",
        "Dune.Part.Two.2024.1080p.WEB-DL-FLUX",
        "srt",
        false,
        50_000,
    );

    let ranked = rank_candidates(&query, &[token_only, hash_hit]);
    assert_eq!(ranked[0].candidate.download_id, "hash-1");
    assert_eq!(ranked[0].breakdown.hash_bonus, 120);
    assert!(ranked[0].score > ranked[1].score);
}

#[test]
fn t18_release_group_source_bluray_webdl_and_resolution_overlap_scoring() {
    let query = movie_query(
        Some("Dune.Part.Two.2024.2160p.AMZN.WEB-DL.DDP5.1.H.265-FLUX"),
        false,
    );

    let full_overlap = make_cand(
        "subdl",
        "full",
        "vi",
        "Dune.Part.Two.2024.2160p.AMZN.WEB-DL.x265-FLUX",
        "srt",
        false,
        100,
    );
    let same_source_res = make_cand(
        "subdl",
        "mid",
        "vi",
        "Dune.Part.Two.2024.2160p.WEB-DL.H.264-NTb",
        "srt",
        false,
        100,
    );
    let bluray_720p = make_cand(
        "subdl",
        "low",
        "vi",
        "Dune.Part.Two.2024.720p.BluRay.x264-SPARKS",
        "srt",
        false,
        100,
    );

    let ranked = rank_candidates(&query, &[bluray_720p, same_source_res, full_overlap]);
    assert_eq!(ranked[0].candidate.download_id, "full");
    assert_eq!(ranked[0].breakdown.release_overlap_bonus, 60);
    assert_eq!(ranked[1].candidate.download_id, "mid");
    assert_eq!(ranked[1].breakdown.release_overlap_bonus, 30);
    assert_eq!(ranked[2].candidate.download_id, "low");
    assert_eq!(ranked[2].breakdown.release_overlap_bonus, 0);

    // Hyphenated title without trailing -GROUP must not match a fake "-Man" group:
    let spider_q = movie_query(Some("Spider-Man.2024.1080p.BluRay"), false);
    let other_man = make_cand(
        "subdl",
        "m1",
        "en",
        "Iron-Man.2024.720p.WEB-DL",
        "srt",
        false,
        1,
    );
    let s = score_candidate(&spider_q, &other_man).unwrap();
    assert_eq!(s.breakdown.release_overlap_bonus, 0);
}

#[test]
fn t19_hearing_impaired_penalty_vs_bonus_and_forced_penalty() {
    let mut hi_cand = make_cand(
        "subdl",
        "hi",
        "en",
        "Movie.2024.1080p.WEB-DL",
        "srt",
        false,
        100,
    );
    hi_cand.hearing_impaired = true;
    let clean_cand = make_cand(
        "subdl",
        "clean",
        "en",
        "Movie.2024.1080p.WEB-DL",
        "srt",
        false,
        100,
    );
    let mut forced_cand = make_cand(
        "subdl",
        "forced",
        "en",
        "Movie.2024.1080p.WEB-DL",
        "srt",
        false,
        100,
    );
    forced_cand.forced = true;

    let q_no_hi = movie_query(Some("Movie.2024.1080p.WEB-DL"), false);
    let r_no_hi = rank_candidates(
        &q_no_hi,
        &[forced_cand, hi_cand.clone(), clean_cand.clone()],
    );
    assert_eq!(r_no_hi[0].candidate.download_id, "clean");
    assert_eq!(r_no_hi[1].candidate.download_id, "hi");
    assert_eq!(r_no_hi[2].candidate.download_id, "forced");
    assert_eq!(r_no_hi[1].breakdown.hearing_impaired_adjustment, -25);
    assert_eq!(r_no_hi[2].breakdown.forced_penalty, -40);

    let q_want_hi = movie_query(Some("Movie.2024.1080p.WEB-DL"), true);
    let r_want_hi = rank_candidates(&q_want_hi, &[clean_cand, hi_cand]);
    assert_eq!(r_want_hi[0].candidate.download_id, "hi");
    assert_eq!(r_want_hi[0].breakdown.hearing_impaired_adjustment, 10);
}

#[test]
fn t20_format_preference_srt_over_ass_over_vtt_and_popularity_tiebreak() {
    let q = movie_query(None, false);
    let vtt = make_cand("subdl", "c-vtt", "vi", "Movie.2024", "vtt", false, 50);
    let ass = make_cand("subdl", "b-ass", "vi", "Movie.2024", "ass", false, 50);
    let srt_low = make_cand("subdl", "a-srt-low", "vi", "Movie.2024", "srt", false, 20);
    let srt_high = make_cand("subdl", "a-srt-high", "vi", "Movie.2024", "srt", false, 80);

    let ranked = rank_candidates(&q, &[vtt, ass, srt_low, srt_high]);
    let ids: Vec<&str> = ranked
        .iter()
        .map(|r| r.candidate.download_id.as_str())
        .collect();
    // srt_high and srt_low share identical popularity bucket (10..=99 -> +2), so download_count breaks the tie!
    assert_eq!(ids, vec!["a-srt-high", "a-srt-low", "b-ass", "c-vtt"]);
}

#[test]
fn t21_vetoes_tv_episode_candidate_on_movie_and_distant_remake_year() {
    let q = movie_query(Some("Dune.Part.Two.2024.1080p.WEB-DL"), false);

    let tv_ep = make_cand(
        "subdl",
        "tv1",
        "en",
        "Dune.Prophecy.S01E01.1080p.WEB-DL",
        "srt",
        false,
        500,
    );
    assert_eq!(
        score_candidate(&q, &tv_ep),
        Err(SubtitleVetoReason::UnexpectedEpisodeOnMovie)
    );

    let old_1984 = make_cand(
        "subdl",
        "old84",
        "en",
        "Dune.1984.1080p.BluRay",
        "srt",
        false,
        5_000,
    );
    assert_eq!(
        score_candidate(&q, &old_1984),
        Err(SubtitleVetoReason::YearMismatch {
            expected_year: 2024,
            found_year: 1984,
        })
    );

    // +-1 year festival release drift is allowed:
    let drift_2023 = make_cand(
        "subdl",
        "fest23",
        "en",
        "Dune.2023.1080p.WEB-DL",
        "srt",
        false,
        100,
    );
    assert!(score_candidate(&q, &drift_2023).is_ok());
}

// ============================================================================
// 22–24: Interactive Modal Search/Download, Multi-Provider Fan-Out & Real Staging
// ============================================================================

#[tokio::test]
async fn t22_interactive_search_and_download_candidate_for_series_episode() {
    let h = TestHarness::new();
    let video_path = "/tv/Shogun/Season 01/Shogun - S01E02.mkv";
    let file_id = h
        .seed_episode_file(
            "Shogun",
            1,
            2,
            video_path,
            Some("Shogun.2024.S01E02.1080p.DSNP.WEB-DL.DDP5.1.H.264-NTb"),
        )
        .await;

    let provider = Arc::new(FakeSubtitleProvider::new("subdl"));
    provider.add_candidate(make_cand(
        "subdl",
        "ep3-bad",
        "vi",
        "Shogun.2024.S01E03.1080p.DSNP.WEB-DL-NTb",
        "srt",
        false,
        9_000,
    ));
    let good_cand = make_cand(
        "subdl",
        "ep2-vi",
        "vie",
        "Shogun.2024.S01E02.1080p.DSNP.WEB-DL.H.264-NTb",
        "srt",
        false,
        650,
    );
    provider.add_candidate(good_cand.clone());
    provider.add_payload(
        "ep2-vi",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: VIET_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );

    let svc = h.service(vec![provider.clone()]);
    let hits = svc
        .search_candidates_for_file(file_id, &["vi".to_owned()], false)
        .await
        .unwrap();

    assert_eq!(hits.len(), 1, "S01E03 must be filtered out");
    assert_eq!(hits[0].candidate.download_id, "ep2-vi");
    assert_eq!(provider.search_queries()[0].season, Some(1));
    assert_eq!(provider.search_queries()[0].episode, Some(2));

    let record = svc
        .download_candidate(file_id, &hits[0].candidate)
        .await
        .unwrap();

    let expected_sidecar = PathBuf::from("/tv/Shogun/Season 01/Shogun - S01E02.vi.srt");
    assert_eq!(
        record.path.as_deref(),
        Some("/tv/Shogun/Season 01/Shogun - S01E02.vi.srt")
    );
    assert_eq!(record.language, "vi");
    assert_eq!(record.format, "srt");
    assert_eq!(record.provider.as_deref(), Some("subdl"));
    assert!(h.fs.exists(&expected_sidecar).await.unwrap());
    assert!(h
        .writer
        .read_utf8(&expected_sidecar)
        .unwrap()
        .contains("Đà Nẵng"));

    // Interactive download of an S01E03 candidate against S01E02 file is rejected:
    let bad_err = svc
        .download_candidate(
            file_id,
            &make_cand(
                "subdl",
                "ep3-bad",
                "vi",
                "Shogun.S01E03.WEB-DL",
                "srt",
                false,
                1,
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(bad_err.class(), &ErrorClass::Invalid);
}

#[tokio::test]
async fn t23_multi_provider_fanout_tolerates_one_failing_provider() {
    let h = TestHarness::new();
    let p_down = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
    p_down.fail_next_search(CoreError::unavailable("OpenSubtitles 503"));

    let p_subdl = Arc::new(FakeSubtitleProvider::new("subdl"));
    p_subdl.add_candidate(make_cand(
        "subdl",
        "sd-1",
        "vi",
        "Dune.Part.Two.2024.720p.WEBRip",
        "srt",
        false,
        50,
    ));

    let p_pod = Arc::new(FakeSubtitleProvider::new("podnapisi"));
    p_pod.add_candidate(make_cand(
        "podnapisi",
        "pod-1",
        "vi",
        "Dune.Part.Two.2024.1080p.WEB-DL-FLUX",
        "srt",
        true,
        400,
    ));

    let svc = h.service(vec![p_down.clone(), p_subdl, p_pod]);
    let q = movie_query(Some("Dune.Part.Two.2024.1080p.WEB-DL-FLUX"), false);
    let results = svc.search_candidates(&q).await.unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].candidate.provider, "podnapisi");
    assert_eq!(results[1].candidate.provider, "subdl");

    // When every provider fails, search_candidates surfaces the error:
    let p_only_fail = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
    p_only_fail.fail_next_search(CoreError::auth("Invalid OpenSubtitles Api-Key"));
    let svc_fail = h.service(vec![p_only_fail]);
    let err = svc_fail.search_candidates(&q).await.unwrap_err();
    assert_eq!(err.class(), &ErrorClass::Auth);
}

struct MiniRealFs;

#[async_trait]
impl FileOps for MiniRealFs {
    async fn exists(&self, path: &Path) -> Result<bool, CoreError> {
        Ok(path.exists())
    }
    async fn create_dir_all(&self, path: &Path) -> Result<(), CoreError> {
        std::fs::create_dir_all(path).map_err(|e| CoreError::transient(e.to_string()))
    }
    async fn place(&self, source: &Path, target: &Path, _kind: LinkKind) -> Result<(), CoreError> {
        if target.exists() {
            return Err(CoreError::invalid("target exists"));
        }
        std::fs::rename(source, target).map_err(|e| CoreError::transient(e.to_string()))
    }
    async fn replace(&self, source: &Path, target: &Path, _kind: LinkKind) -> Result<(), CoreError> {
        if target.is_dir() {
            return Err(CoreError::invalid("target is a directory"));
        }
        std::fs::rename(source, target).map_err(|e| CoreError::transient(e.to_string()))
    }
    async fn remove_file(&self, path: &Path) -> Result<(), CoreError> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(CoreError::transient(e.to_string())),
        }
    }
    async fn is_placed(&self, _s: &Path, target: &Path, _k: LinkKind) -> Result<bool, CoreError> {
        Ok(target.exists())
    }
    async fn confined(&self, _root: &Path, _path: &Path) -> Result<bool, CoreError> {
        Ok(true)
    }
    async fn same_filesystem(&self, _a: &Path, _b: &Path) -> Result<bool, CoreError> {
        Ok(true)
    }
    async fn list_files(&self, _folder: &Path) -> Result<Vec<(PathBuf, u64)>, CoreError> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn t24_staging_sidecar_writer_places_and_overwrites_real_utf8_file() {
    use crate::ports::SidecarWriter;

    let unique_dir =
        std::env::temp_dir().join(format!("flasharr-bazarr-core-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&unique_dir);
    let target = unique_dir.join("Mai (2024).vi.srt");

    let fs = MiniRealFs;
    let writer = StagingSidecarWriter;
    writer
        .write_sidecar(&fs, &target, b"old content\n")
        .await
        .unwrap();
    writer
        .write_sidecar(&fs, &target, VIET_SRT_SAMPLE.as_bytes())
        .await
        .unwrap();

    let on_disk = std::fs::read_to_string(&target).unwrap();
    assert_eq!(on_disk, VIET_SRT_SAMPLE);
    let _ = std::fs::remove_dir_all(&unique_dir);
}


struct FakeFallbackSubtitleProvider {
    inner: FakeSubtitleProvider,
}

#[async_trait]
impl SubtitleProvider for FakeFallbackSubtitleProvider {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn is_fallback(&self) -> bool {
        true
    }

    async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        self.inner.search(query).await
    }

    async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        self.inner.download(download_id).await
    }
}

#[tokio::test]
async fn t25_fallback_provider_runs_only_for_missing_languages() {
    let h = TestHarness::new();
    let video = "/media/tv/Us In Wonderland (2026)/Season 1/Us in Wonderland (2026) - S01E01.mkv";
    let file_id = h
        .seed_episode_file(
            "Us In Wonderland",
            1,
            1,
            video,
            Some("Us.In.Wonderland.S01E01.WEB-DL"),
        )
        .await;

    let primary = Arc::new(FakeSubtitleProvider::new("opensubtitles"));
    primary.add_candidate(make_cand(
        "opensubtitles",
        "os-en-1",
        "en",
        "Us.In.Wonderland.S01E01.WEB-DL",
        "srt",
        true,
        50,
    ));
    primary.add_payload(
        "os-en-1",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: ENG_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );

    let fb_inner = FakeSubtitleProvider::new("dubarr");
    fb_inner.add_candidate(make_cand(
        "dubarr",
        "dubarr-vi-1",
        "vi",
        "Us.In.Wonderland.S01E01 [Dubarr AI Whisper+OCR]",
        "srt",
        false,
        0,
    ));
    fb_inner.add_payload(
        "dubarr-vi-1",
        SubtitlePayload {
            format: "srt".to_owned(),
            bytes: VIET_SRT_SAMPLE.as_bytes().to_vec(),
        },
    );
    let fallback = Arc::new(FakeFallbackSubtitleProvider { inner: fb_inner });

    let providers: Vec<Arc<dyn SubtitleProvider>> = vec![primary, fallback];
    let service = SubtitleService::new(
        Arc::clone(&h.catalog) as Arc<dyn EmbeddedCatalogStore>,
        Arc::clone(&h.fs) as Arc<dyn FileOps>,
        providers,
        Arc::clone(&h.clock) as Arc<dyn Clock>,
    )
    .with_sidecar_writer(Arc::clone(&h.writer) as Arc<dyn SidecarWriter>);

    let report = service
        .ensure_subtitles_for_file(file_id, &EnsureSubtitlesOptions::default())
        .await
        .expect("ensure subtitles with fallback");

    assert!(report.errors.is_empty(), "errors={:?}", report.errors);
    assert_eq!(report.outcomes.len(), 2);
    assert!(report.outcomes.iter().any(|o| matches!(
        o,
        SubtitleSatisfied::Downloaded { language, provider, .. }
            if language == "en" && provider == "opensubtitles"
    )));
    assert!(report.outcomes.iter().any(|o| matches!(
        o,
        SubtitleSatisfied::Downloaded { language, provider, .. }
            if language == "vi" && provider == "dubarr"
    )));
    let vi_path = Path::new("/media/tv/Us In Wonderland (2026)/Season 1/Us in Wonderland (2026) - S01E01.vi.srt");
    let vi_text = h.writer.read_utf8(vi_path).expect("vi sidecar written");
    assert_eq!(vi_text, VIET_SRT_SAMPLE);
}
