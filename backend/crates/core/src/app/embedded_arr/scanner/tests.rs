//! Unit tests for [`LibraryDiskScanner`] covering KR2.4 adoption & deduplication rules.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    domain::media::{ExternalIds, MediaKind, MediaRef},
    ports::{MediaDetails, MediaSummary, Page, SeasonInfo},
    testing::{FakeFileOps, FakeMetadataProvider},
};

use super::*;

fn movie_summary(title: &str, year: u16, tmdb: u32) -> MediaSummary {
    MediaSummary {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(tmdb),
                tvdb: None,
                imdb: None,
            },
            title: title.to_owned(),
            year: Some(year),
        },
        original_title: None,
        overview: Some(format!("Overview of {title}")),
        poster: Some(format!("/{tmdb}.jpg")),
        backdrop: None,
        release_date: Some(format!("{year}-01-01")),
        rating: Some(8.5),
        genre_ids: vec![28, 878],
    }
}

fn movie_details(title: &str, year: u16, tmdb: u32) -> MediaDetails {
    MediaDetails {
        media: MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds {
                tmdb: Some(tmdb),
                tvdb: None,
                imdb: Some(format!("tt{tmdb:07}")),
            },
            title: title.to_owned(),
            year: Some(year),
        },
        overview: Some(format!("Details of {title}")),
        runtime: Some(166),
        ..MediaDetails::default()
    }
}

fn series_summary(title: &str, year: u16, tmdb: u32, tvdb: u32) -> MediaSummary {
    MediaSummary {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(tmdb),
                tvdb: Some(tvdb),
                imdb: None,
            },
            title: title.to_owned(),
            year: Some(year),
        },
        original_title: None,
        overview: Some(format!("Series {title}")),
        poster: Some(format!("/tv-{tvdb}.jpg")),
        backdrop: None,
        release_date: Some(format!("{year}-02-18")),
        rating: Some(8.9),
        genre_ids: vec![18],
    }
}

fn series_details(title: &str, year: u16, tmdb: u32, tvdb: u32) -> MediaDetails {
    MediaDetails {
        media: MediaRef {
            kind: MediaKind::Series,
            ids: ExternalIds {
                tmdb: Some(tmdb),
                tvdb: Some(tvdb),
                imdb: None,
            },
            title: title.to_owned(),
            year: Some(year),
        },
        seasons: vec![
            SeasonInfo {
                number: 1,
                episode_count: 20,
                name: Some("Season 1".into()),
                ..SeasonInfo::default()
            },
            SeasonInfo {
                number: 2,
                episode_count: 20,
                name: Some("Season 2".into()),
                ..SeasonInfo::default()
            },
        ],
        ..MediaDetails::default()
    }
}

fn page_of(items: Vec<MediaSummary>) -> Page<MediaSummary> {
    Page {
        items,
        page: 1,
        total_pages: 1,
        header: None,
    }
}

#[tokio::test]
async fn scans_movies_with_year_folders_and_sidecar_subtitles() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    fs.add_file(
        "/movies/1917 (2019)/1917.2019.1080p.BluRay.x264.mkv",
        6_100_000_000,
    );
    fs.add_file(
        "/movies/Blade Runner 2049 (2017)/Blade.Runner.2049.2017.1080p.BluRay.x265.VietDub.mkv",
        8_500_000_000,
    );
    fs.add_file(
        "/movies/Blade Runner 2049 (2017)/Blade.Runner.2049.2017.1080p.BluRay.x265.VietDub.vi.srt",
        92_000,
    );
    fs.add_file(
        "/movies/Blade Runner 2049 (2017)/Blade.Runner.2049.2017.1080p.BluRay.x265.VietDub.eng.ass",
        110_000,
    );

    meta.pages
        .push(Ok(page_of(vec![movie_summary("1917", 2019, 530915)])));
    meta.pages.push(Ok(page_of(vec![movie_summary(
        "Blade Runner 2049",
        2017,
        335984,
    )])));

    let scanner = LibraryDiskScanner::with_provider(fs, meta.clone());
    let report = scanner
        .scan_movies(Path::new("/movies"), &HashSet::new())
        .await
        .unwrap();

    assert!(report.unmatched_files.is_empty());
    assert_eq!(report.adopted_movies.len(), 2);
    assert_eq!(meta.discover_calls.count(), 2);
    assert_eq!(meta.details_calls.count(), 0);

    let calls = meta.discover_calls.calls();
    assert_eq!(calls[0].query.as_deref(), Some("1917"));
    assert_eq!(calls[0].year, Some(2019));
    assert_eq!(calls[1].query.as_deref(), Some("Blade Runner 2049"));
    assert_eq!(calls[1].year, Some(2017));

    let br = &report.adopted_movies[1];
    assert_eq!(br.metadata.media.ids.tmdb, Some(335984));
    assert!(br.quality.viet_dub);
    assert_eq!(br.quality.resolution.as_deref(), Some("1080p"));
    assert_eq!(br.sidecar_subtitles.len(), 2);
    assert_eq!(br.sidecar_subtitles[0].language, "en");
    assert_eq!(br.sidecar_subtitles[0].format, "ass");
    assert_eq!(br.sidecar_subtitles[1].language, "vi");
    assert_eq!(br.sidecar_subtitles[1].format, "srt");
}

#[tokio::test]
async fn scans_tmdb_and_tmdbid_tagged_movies_via_direct_details() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    fs.add_file(
        "/movies/Dune Part Two (2024) {tmdb-693134}/Dune.Part.Two.2024.2160p.WEB-DL.DV.HDR.TrueHD.7.1.Atmos.mkv",
        24_000_000_000,
    );
    fs.add_file(
        "/movies/Dune Part Two (2024) {tmdb-693134}/Dune.Part.Two.2024.2160p.WEB-DL.DV.HDR.TrueHD.7.1.Atmos.vie.srt",
        85_000,
    );
    fs.add_file(
        "/movies/Dune Part Two (2024) {tmdb-693134}/Dune.Part.Two.2024.2160p.WEB-DL.DV.HDR.TrueHD.7.1.Atmos.en.sdh.srt",
        90_000,
    );
    fs.add_file(
        "/movies/Parasite (2019) [tmdbid-496243]/Parasite (2019) [1080p WEB-DL VietSub].mp4",
        4_200_000_000,
    );

    meta.details
        .push(Ok(movie_details("Dune: Part Two", 2024, 693134)));
    meta.details
        .push(Ok(movie_details("Parasite", 2019, 496243)));

    let scanner = LibraryDiskScanner::with_provider(fs, meta.clone());
    let report = scanner
        .scan_movies(Path::new("/movies"), &HashSet::new())
        .await
        .unwrap();

    assert!(report.unmatched_files.is_empty());
    assert_eq!(report.adopted_movies.len(), 2);
    assert_eq!(meta.discover_calls.count(), 0);
    assert_eq!(meta.details_calls.count(), 2);

    let dune = &report.adopted_movies[0];
    assert_eq!(dune.metadata.media.ids.tmdb, Some(693134));
    assert!(dune.quality.dolby_vision);
    assert!(dune.quality.hdr);
    assert!(dune
        .quality
        .audio_codec
        .as_deref()
        .is_some_and(|ac| ac.contains("atmos")));
    assert_eq!(dune.sidecar_subtitles.len(), 2);
    assert_eq!(dune.sidecar_subtitles[0].language, "en");
    assert!(dune.sidecar_subtitles[0].hearing_impaired);
    assert_eq!(dune.sidecar_subtitles[1].language, "vi");

    let parasite = &report.adopted_movies[1];
    assert_eq!(parasite.metadata.media.ids.tmdb, Some(496243));
    assert!(parasite.quality.viet_sub);
}

#[tokio::test]
async fn scans_multi_season_tv_show_with_multi_episode_ranges_and_concatenations() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    fs.add_file("/tv/Series (2022)/Season 01/S01E01.mkv", 1_500_000_000);
    fs.add_file("/tv/Series (2022)/Season 01/S01E01.vi.srt", 45_000);
    fs.add_file("/tv/Series (2022)/Season 01/S01E02-E03.mkv", 2_800_000_000);
    fs.add_file("/tv/Series (2022)/Season 01/S01E02-E03.en.srt", 82_000);
    fs.add_file(
        "/tv/Series (2022)/Season 02/Series.S02E01E02.1080p.WEB-DL.HEVC.mkv",
        3_100_000_000,
    );
    fs.add_file("/tv/Series (2022)/Season 02/E03.mkv", 1_400_000_000);

    meta.pages.push(Ok(page_of(vec![series_summary(
        "Series", 2022, 95396, 371980,
    )])));

    let scanner = LibraryDiskScanner::with_provider(fs, meta.clone());
    let report = scanner
        .scan_series(Path::new("/tv"), &HashSet::new())
        .await
        .unwrap();

    assert!(report.unmatched_files.is_empty());
    assert_eq!(report.adopted_series.len(), 1);
    assert_eq!(meta.discover_calls.count(), 1);

    let show = &report.adopted_series[0];
    assert_eq!(show.folder_path, PathBuf::from("/tv/Series (2022)"));
    assert_eq!(show.seasons.len(), 2);

    let s1 = &show.seasons[0];
    assert_eq!(s1.season_number, 1);
    assert_eq!(s1.episodes.len(), 3);
    assert_eq!(s1.episodes[0].covered_episodes, vec![1]);
    assert_eq!(s1.episodes[0].sidecar_subtitles[0].language, "vi");
    assert_eq!(s1.episodes[1].episode_number, 2);
    assert_eq!(s1.episodes[1].covered_episodes, vec![2, 3]);
    assert_eq!(s1.episodes[2].episode_number, 3);
    assert_eq!(s1.episodes[2].file_path, s1.episodes[1].file_path);
    assert_eq!(s1.episodes[2].sidecar_subtitles[0].language, "en");

    let s2 = &show.seasons[1];
    let s2_nums: Vec<u32> = s2.episodes.iter().map(|e| e.episode_number).collect();
    assert_eq!(s2_nums, vec![1, 2, 3]);
    assert_eq!(s2.episodes[0].covered_episodes, vec![1, 2]);
}

#[tokio::test]
async fn caches_series_metadata_so_eighty_episodes_trigger_one_lookup() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    for season in 1..=4u32 {
        for ep in 1..=20u32 {
            let path = format!(
                "/tv/Severance (2022) {{tvdb-371980}}/Season {season:02}/Severance.S{season:02}E{ep:02}.1080p.mkv"
            );
            fs.add_file(path, 1_200_000_000);
        }
    }

    meta.details
        .push(Ok(series_details("Severance", 2022, 95396, 371980)));

    let scanner = LibraryDiskScanner::with_provider(fs, meta.clone());
    let report = scanner
        .scan_series(Path::new("/tv"), &HashSet::new())
        .await
        .unwrap();

    assert_eq!(meta.details_calls.count(), 1);
    assert_eq!(meta.discover_calls.count(), 0);
    assert_eq!(report.adopted_series.len(), 1);
    let total_eps: usize = report.adopted_series[0]
        .seasons
        .iter()
        .map(|s| s.episodes.len())
        .sum();
    assert_eq!(total_eps, 80);
    assert!(report.adopted_series[0].seasons[0].season_info.is_some());
}

#[tokio::test]
async fn excludes_samples_extras_temp_files_dotfiles_and_non_videos() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    fs.add_file(
        "/movies/Arrival (2016)/Arrival (2016) 1080p.mkv",
        6_000_000_000,
    );
    fs.add_file(
        "/movies/Arrival (2016)/Subs/Arrival (2016) 1080p.vi.forced.srt",
        40_000,
    );
    fs.add_file("/movies/Arrival (2016)/sample/arrival-clip.mkv", 50_000_000);
    fs.add_file("/movies/Arrival (2016)/Extras/making-of.mkv", 300_000_000);
    fs.add_file("/movies/Arrival (2016)/Trailers/official.mp4", 80_000_000);
    fs.add_file("/movies/Arrival (2016)/Featurettes/cast.mkv", 120_000_000);
    fs.add_file("/movies/Arrival (2016)/Arrival-sample.mkv", 40_000_000);
    fs.add_file("/movies/Arrival (2016)/Arrival.trailer.mp4", 60_000_000);
    fs.add_file(
        "/movies/Arrival (2016)/Arrival.2160p.mkv.part",
        9_000_000_000,
    );
    fs.add_file("/movies/Arrival (2016)/Arrival.2160p.mkv.segrecord", 4096);
    fs.add_file("/movies/Arrival (2016)/.unpacked", 0);
    fs.add_file("/movies/Arrival (2016)/.hidden.mkv", 5_000_000_000);
    fs.add_file(
        "/movies/.Trash-1000/Deleted (2020)/Deleted.mkv",
        4_000_000_000,
    );
    fs.add_file("/movies/Arrival (2016)/movie.nfo", 2048);
    fs.add_file("/movies/Arrival (2016)/poster.jpg", 450_000);

    meta.pages
        .push(Ok(page_of(vec![movie_summary("Arrival", 2016, 329865)])));

    let scanner = LibraryDiskScanner::with_provider(fs, meta);
    let report = scanner
        .scan_movies(Path::new("/movies"), &HashSet::new())
        .await
        .unwrap();

    assert_eq!(report.adopted_movies.len(), 1);
    assert_eq!(report.adopted_movies[0].sidecar_subtitles.len(), 1);
    assert!(report.adopted_movies[0].sidecar_subtitles[0].forced);
    assert!(report.unmatched_files.is_empty());
}

#[tokio::test]
async fn reports_unmatched_movies_and_unnumbered_tv_files_with_reasons() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    fs.add_file(
        "/movies/Mystery Obscure Film (2024)/Mystery.Obscure.Film.2024.1080p.mkv",
        4_000_000_000,
    );
    fs.add_file(
        "/tv/Mystery Show (2023)/random_video_no_ep.mkv",
        900_000_000,
    );
    fs.add_file("/tv/Unlisted Show (2023)/Season 01/S01E01.mkv", 950_000_000);

    let scanner = LibraryDiskScanner::with_provider(fs, meta);
    let report = scanner
        .scan(
            Some(Path::new("/movies")),
            Some(Path::new("/tv")),
            &HashSet::new(),
        )
        .await
        .unwrap();

    assert!(report.adopted_movies.is_empty());
    assert!(report.adopted_series.is_empty());
    assert_eq!(report.unmatched_files.len(), 3);
    assert_eq!(
        report.unmatched_files[0].parsed_title.as_deref(),
        Some("Mystery Obscure Film")
    );
    assert_eq!(report.unmatched_files[0].parsed_year, Some(2024));
    assert_eq!(
        report.unmatched_files[0].reason,
        UnmatchedReason::MetadataNotFound
    );
    assert_eq!(
        report.unmatched_files[1].reason,
        UnmatchedReason::MissingEpisodeNumber
    );
    assert_eq!(
        report.unmatched_files[2].reason,
        UnmatchedReason::MetadataNotFound
    );
}

#[tokio::test]
async fn deduplicates_already_tracked_paths_idempotently() {
    let fs = Arc::new(FakeFileOps::new());
    let meta = Arc::new(FakeMetadataProvider::new());

    fs.add_file(
        "/movies/Inception (2010)/Inception.2010.1080p.mkv",
        7_000_000_000,
    );
    fs.add_file(
        "/tv/Dark (2017)/Season 01/Dark.S01E01.1080p.mkv",
        1_800_000_000,
    );

    meta.pages
        .push(Ok(page_of(vec![movie_summary("Inception", 2010, 27205)])));
    meta.pages.push(Ok(page_of(vec![series_summary(
        "Dark", 2017, 70523, 329456,
    )])));

    let scanner = LibraryDiskScanner::with_provider(fs.clone(), meta.clone());
    let first = scanner
        .scan(
            Some(Path::new("/movies")),
            Some(Path::new("/tv")),
            &HashSet::new(),
        )
        .await
        .unwrap();

    let mut tracked = first.adopted_file_paths();
    assert_eq!(tracked.len(), 2);

    let second = scanner
        .scan(Some(Path::new("/movies")), Some(Path::new("/tv")), &tracked)
        .await
        .unwrap();
    assert!(second.adopted_movies.is_empty());
    assert!(second.adopted_series.is_empty());
    assert_eq!(second.skipped_tracked, 2);
    assert_eq!(meta.discover_calls.count(), 2);

    fs.add_file(
        "/tv/Dark (2017)/Season 01/Dark.S01E02.1080p.mkv",
        1_900_000_000,
    );
    meta.pages.push(Ok(page_of(vec![series_summary(
        "Dark", 2017, 70523, 329456,
    )])));

    let third = scanner
        .scan(Some(Path::new("/movies")), Some(Path::new("/tv")), &tracked)
        .await
        .unwrap();
    assert_eq!(third.adopted_series.len(), 1);
    assert_eq!(third.adopted_series[0].seasons[0].episodes.len(), 1);
    assert_eq!(
        third.adopted_series[0].seasons[0].episodes[0].episode_number,
        2
    );
    assert_eq!(third.skipped_tracked, 2);

    tracked.extend(third.adopted_file_paths());
    assert_eq!(tracked.len(), 3);
}
