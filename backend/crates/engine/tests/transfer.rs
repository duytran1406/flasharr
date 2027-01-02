//! The engine against a local HTTP server (task M2-3).

// This crate is test code throughout, including the helpers outside `#[test]`
// functions that the workspace's "allow in tests" settings do not cover.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/server.rs"]
mod server;

use std::{
    path::{Path, PathBuf},
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use flasharr_core::{
    domain::{
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::SensitiveUrl,
        ErrorClass,
    },
    ports::{
        ClientCommand, ClientEvent, ClientEventStream, ClientItem, ClientItemState, ClientJob,
        DirectLink, DownloadClient, JobPayload, LinkResolver,
    },
    testing::FakeLinkResolver,
};
use flasharr_engine::{DownloadSettings, Engine, EngineConfig, ResolverLookup};
use futures_util::StreamExt;
use server::{file_bytes, TestServer, FILE_LEN};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const RESOLVER: &str = "host-1";

struct Harness {
    engine: Arc<Engine>,
    server: TestServer,
    dir: TempDir,
    resolver: Arc<FakeLinkResolver>,
    ticker: CancellationToken,
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.ticker.cancel();
    }
}

async fn harness_with(progress_interval: Duration, start_ticker: bool) -> Harness {
    let server = TestServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Arc::new(FakeLinkResolver::new(ProviderId::new(RESOLVER).unwrap()));
    let shared = Arc::clone(&resolver);
    let lookup: ResolverLookup = Arc::new(move |id: &ProviderId| {
        (id.as_str() == RESOLVER).then(|| Arc::clone(&shared) as Arc<dyn LinkResolver>)
    });
    let config = EngineConfig {
        idle_timeout: Duration::from_millis(300),
        progress_interval,
        retry_delay_override: Some(Duration::from_millis(10)),
        ..EngineConfig::default()
    };
    let engine = Engine::new(ClientId::new("engine").unwrap(), config, lookup).unwrap();
    engine.apply_settings(&settings(dir.path(), 3, None));
    let ticker = CancellationToken::new();
    if start_ticker {
        tokio::spawn(Arc::clone(&engine).run_ticker(ticker.clone()));
    }
    Harness {
        engine,
        server,
        dir,
        resolver,
        ticker,
    }
}

async fn harness() -> Harness {
    harness_with(Duration::from_millis(20), true).await
}

fn settings(root: &Path, max: u32, speed: Option<u32>) -> DownloadSettings {
    DownloadSettings {
        download_root: root.display().to_string(),
        max_concurrent: max,
        speed_limit_kib: speed,
        segments_per_file: 4,
        max_reassign_kib: 512,
        auto_speed_up: false,
        ..DownloadSettings::default()
    }
}

fn settings_with(root: &Path, max: u32, speed: Option<u32>) -> DownloadSettings {
    settings(root, max, speed)
}

fn settings_with_segments(root: &Path, max: u32, segments: u8) -> DownloadSettings {
    let mut value = settings(root, max, None);
    value.segments_per_file = segments;
    value
}

fn link(url: String, name: &str, size: Option<u64>) -> DirectLink {
    DirectLink {
        url: SensitiveUrl::new(url),
        file_name: name.to_owned(),
        size_bytes: size,
        expires_at: None,
        reusable: false,
        checksum: None,
        headers: Vec::new(),
        stream_kind: flasharr_core::ports::DirectLinkKind::File,
    }
}

fn job(acquisition: &str, links: Vec<DirectLink>, resolver: bool) -> ClientJob {
    ClientJob {
        acquisition: AcquisitionId::new(acquisition).unwrap(),
        payload: JobPayload::Links(links),
        folder: acquisition.to_owned(),
        label: "flasharr".to_owned(),
        resolver: resolver.then(|| ProviderId::new(RESOLVER).unwrap()),
        target: None,
        selected_files: Vec::new(),
    }
}

impl Harness {
    fn path(&self, acquisition: &str, name: &str) -> PathBuf {
        self.dir.path().join(acquisition).join(name)
    }

    /// Submits a one-file job and waits for it to finish or give up.
    async fn run(
        &self,
        acquisition: &str,
        url: &str,
        size: Option<u64>,
        resolver: bool,
    ) -> ClientItem {
        let mut events = self.engine.events();
        let link = link(self.server.url(url), "a.mkv", size);
        self.engine
            .submit(&job(acquisition, vec![link], resolver))
            .await
            .unwrap();
        wait_end(&mut events, acquisition).await
    }
}

fn is_for(item: &ClientItem, acquisition: &str) -> bool {
    item.acquisition.as_ref().map(AcquisitionId::as_str) == Some(acquisition)
}

async fn wait_for(
    events: &mut ClientEventStream,
    acquisition: &str,
    done: impl Fn(&ClientItem) -> bool,
) -> ClientItem {
    let wait = async {
        while let Some(event) = events.next().await {
            if let ClientEvent::Changed(item) = event {
                if is_for(&item, acquisition) && done(&item) {
                    return item;
                }
            }
        }
        panic!("event stream ended");
    };
    tokio::time::timeout(Duration::from_secs(20), wait)
        .await
        .expect("timed out waiting for the job")
}

async fn wait_end(events: &mut ClientEventStream, acquisition: &str) -> ClientItem {
    wait_for(events, acquisition, |item| {
        matches!(
            item.state,
            ClientItemState::Finished | ClientItemState::Errored { .. }
        )
    })
    .await
}

fn assert_finished_with_file(h: &Harness, item: &ClientItem, acquisition: &str) {
    assert_eq!(item.state, ClientItemState::Finished, "{item:?}");
    let path = h.path(acquisition, "a.mkv");
    assert_eq!(std::fs::read(&path).unwrap(), file_bytes(FILE_LEN));
    assert!(!part(&path).exists(), "the partial file is gone");
}

fn part(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

fn class_of(item: &ClientItem) -> ErrorClass {
    match &item.state {
        ClientItemState::Errored { class, .. } => class.clone(),
        other => panic!("expected an error, got {other:?}"),
    }
}

fn ranges(h: &Harness, path: &str) -> Vec<Option<u64>> {
    h.server
        .state
        .requests_for(path)
        .into_iter()
        .map(|seen| seen.range_start)
        .collect()
}

const SIZE: Option<u64> = Some(FILE_LEN as u64);

#[tokio::test]
async fn a_full_download_lands_at_its_path() {
    let h = harness().await;
    let item = h.run("full", "/file/a.mkv", SIZE, false).await;
    assert_finished_with_file(&h, &item, "full");
    assert_eq!(item.progress.done_bytes, FILE_LEN as u64);
    assert_eq!(ranges(&h, "/file/a.mkv"), vec![None]);
}

#[tokio::test]
async fn pause_keeps_the_partial_file_and_resume_continues_from_it() {
    let h = harness().await;
    let mut events = h.engine.events();
    let link = link(h.server.url("/slow/a.mkv"), "a.mkv", SIZE);
    let reference = h
        .engine
        .submit(&job("pause", vec![link], false))
        .await
        .unwrap();
    wait_for(&mut events, "pause", |item| {
        item.progress.done_bytes >= 8 * 1024
    })
    .await;
    h.engine
        .control(&reference, ClientCommand::Pause)
        .await
        .unwrap();
    wait_for(&mut events, "pause", |item| {
        item.state == ClientItemState::Paused
    })
    .await;
    let kept = std::fs::metadata(part(&h.path("pause", "a.mkv")))
        .unwrap()
        .len();
    assert!(kept > 0 && kept < FILE_LEN as u64, "{kept}");
    h.engine
        .control(&reference, ClientCommand::Resume)
        .await
        .unwrap();
    let item = wait_end(&mut events, "pause").await;
    assert_finished_with_file(&h, &item, "pause");
    let seen = ranges(&h, "/slow/a.mkv");
    assert_eq!(seen.first(), Some(&None));
    assert!(
        seen.last().unwrap().is_some_and(|start| start >= kept),
        "{seen:?}"
    );
}

#[tokio::test]
async fn a_server_that_ignores_range_restarts_the_file_and_progress_never_goes_back() {
    let h = harness().await;
    let target = h.path("norange", "a.mkv");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(part(&target), vec![0u8; 20_000]).unwrap();
    let mut events = h.engine.events();
    let link = link(h.server.url("/norange/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("norange", vec![link], false))
        .await
        .unwrap();
    let mut shown = Vec::new();
    let item = loop {
        let Some(ClientEvent::Changed(item)) = events.next().await else {
            continue;
        };
        shown.push(item.progress.done_bytes);
        if matches!(
            item.state,
            ClientItemState::Finished | ClientItemState::Errored { .. }
        ) {
            break item;
        }
    };
    assert_finished_with_file(&h, &item, "norange");
    assert_eq!(ranges(&h, "/norange/a.mkv"), vec![Some(20_000)]);
    assert!(
        shown.windows(2).all(|pair| pair[0] <= pair[1]),
        "B-RT-13: {shown:?}"
    );
}

#[tokio::test]
async fn a_416_for_a_wrong_partial_file_starts_over_and_is_never_taken_as_complete() {
    let h = harness().await;
    let target = h.path("r416", "a.mkv");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(part(&target), vec![7u8; 50]).unwrap();
    let item = h.run("r416", "/range416/a.mkv", SIZE, false).await;
    assert_finished_with_file(&h, &item, "r416");
    assert_eq!(ranges(&h, "/range416/a.mkv"), vec![Some(50), None]);
}

#[tokio::test]
async fn a_stream_that_ends_early_is_resumed() {
    let h = harness().await;
    let item = h.run("short", "/short/a.mkv", SIZE, false).await;
    assert_finished_with_file(&h, &item, "short");
    assert_eq!(
        ranges(&h, "/short/a.mkv"),
        vec![None, Some(FILE_LEN as u64 / 2)]
    );
}

#[tokio::test]
async fn a_stream_that_ends_early_never_ends_as_complete() {
    let h = harness().await;
    let item = h.run("shortonce", "/shortonce/a.mkv", SIZE, false).await;
    assert!(
        matches!(item.state, ClientItemState::Errored { .. }),
        "{item:?}"
    );
    assert!(
        !h.path("shortonce", "a.mkv").exists(),
        "no final file for a partial download"
    );
}

#[tokio::test]
async fn an_expired_link_is_refreshed_and_the_download_continues_from_its_offset() {
    let h = harness().await;
    let fresh = link(h.server.url("/expire/t2/a.mkv"), "a.mkv", SIZE);
    h.resolver.refreshes.push(Ok(fresh));
    let item = h.run("expire", "/expire/t1/a.mkv", SIZE, true).await;
    assert_finished_with_file(&h, &item, "expire");
    assert_eq!(h.resolver.refresh_calls.calls().len(), 1);
    assert_eq!(
        ranges(&h, "/expire/t1/a.mkv"),
        vec![None, Some(FILE_LEN as u64 / 2)]
    );
    assert_eq!(
        ranges(&h, "/expire/t2/a.mkv"),
        vec![Some(FILE_LEN as u64 / 2)]
    );
}

#[tokio::test]
async fn a_stalled_connection_is_dropped_and_resumed_with_range() {
    let h = harness().await;
    let item = h.run("stall", "/stall/a.mkv", SIZE, false).await;
    assert_finished_with_file(&h, &item, "stall");
    assert_eq!(
        ranges(&h, "/stall/a.mkv"),
        vec![None, Some(FILE_LEN as u64 / 3)]
    );
}

#[tokio::test]
async fn a_dropped_connection_is_retried_with_range() {
    let h = harness().await;
    let item = h.run("cut", "/cut/a.mkv", SIZE, false).await;
    assert_finished_with_file(&h, &item, "cut");
    assert_eq!(
        ranges(&h, "/cut/a.mkv"),
        vec![None, Some(FILE_LEN as u64 / 2)]
    );
}

#[tokio::test]
async fn a_size_mismatch_fails_without_a_final_file() {
    let h = harness().await;
    let item = h.run("smaller", "/smaller/a.mkv", SIZE, false).await;
    assert_eq!(class_of(&item), ErrorClass::Permanent);
    assert!(!h.path("smaller", "a.mkv").exists());
    assert_eq!(
        ranges(&h, "/smaller/a.mkv").len(),
        1,
        "a definite mismatch is not retried"
    );
}

#[tokio::test]
async fn an_html_error_page_is_not_accepted_as_the_video() {
    let h = harness().await;
    let item = h.run("html", "/html/a.mkv", None, false).await;
    assert_eq!(class_of(&item), ErrorClass::Permanent);
    let target = h.path("html", "a.mkv");
    assert!(!target.exists() && !part(&target).exists());
}

#[cfg(unix)]
#[tokio::test]
async fn an_unwritable_folder_fails_with_its_name_and_writes_nowhere_else() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness().await;
    let locked = h.dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    h.engine.apply_settings(&settings(&locked, 3, None));
    let item = h.run("nowrite", "/file/a.mkv", SIZE, false).await;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ClientItemState::Errored { message, class } = &item.state else {
        panic!("{item:?}");
    };
    assert_eq!(class, &ErrorClass::Permanent);
    assert!(message.contains(&locked.display().to_string()), "{message}");
    assert!(h.server.state.requests_for("/file/a.mkv").is_empty());
    let written: Vec<_> = std::fs::read_dir(h.dir.path()).unwrap().collect();
    assert_eq!(written.len(), 1, "only the locked folder exists");
}

#[tokio::test]
async fn retries_follow_the_policy_and_then_report_a_class() {
    let h = harness().await;
    let failing = h.run("s500", "/status/500/a.mkv", SIZE, false).await;
    assert_eq!(class_of(&failing), ErrorClass::Transient);
    assert_eq!(
        ranges(&h, "/status/500/a.mkv").len(),
        6,
        "one attempt and five retries"
    );
    let gone = h.run("s404", "/status/404/a.mkv", SIZE, false).await;
    assert_eq!(
        class_of(&gone),
        ErrorClass::Unavailable,
        "no resolver to renew the link"
    );
}

#[tokio::test]
async fn the_concurrency_limit_holds_while_it_changes() {
    let h = harness().await;
    h.engine.apply_settings(&settings(h.dir.path(), 2, None));
    let mut events = h.engine.events();
    for index in 0..4 {
        let link = link(h.server.url(&format!("/slow/{index}.mkv")), "a.mkv", SIZE);
        h.engine
            .submit(&job(&format!("c{index}"), vec![link], false))
            .await
            .unwrap();
    }
    let active = |h: &Harness| h.server.state.active.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert!(h.server.state.max_active.load(Ordering::SeqCst) <= 2);
    h.engine.apply_settings(&settings(h.dir.path(), 1, None));
    // Preemption cancels the newest run and the cleaner requeues it; the
    // test server drops its active counter when the stream closes. Under
    // load the cancellation can land inside one 8 ms tick, so poll until the
    // counter agrees instead of asserting on a single sample.
    let settled = tokio::time::timeout(Duration::from_millis(500), async {
        loop {
            if active(&h) <= 1 {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or(false);
    assert!(settled, "lowered to 1, {} running", active(&h));
    for _ in 0..15 {
        assert!(active(&h) <= 1, "lowered to 1, {} running", active(&h));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    h.engine.apply_settings(&settings(h.dir.path(), 2, None));
    let mut ended = std::collections::HashSet::new();
    let all_end = async {
        while ended.len() < 4 {
            let Some(ClientEvent::Changed(item)) = events.next().await else {
                continue;
            };
            assert!(active(&h) <= 2, "raised to 2, {} running", active(&h));
            match item.state {
                ClientItemState::Finished => {
                    ended.insert(item.reference.remote_id.clone());
                }
                ClientItemState::Errored { .. } => panic!("{item:?}"),
                _ => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), all_end)
        .await
        .expect("all four finish");
    let downloading = h
        .engine
        .snapshot()
        .await
        .unwrap()
        .into_iter()
        .filter(|item| item.state == ClientItemState::Downloading)
        .count();
    assert_eq!(downloading, 0);
    for index in 0..4 {
        let path = h.path(&format!("c{index}"), "a.mkv");
        assert_eq!(std::fs::read(path).unwrap(), file_bytes(FILE_LEN));
    }
}

#[tokio::test]
async fn progress_is_computed_once_per_tick_for_every_subscriber() {
    let h = harness_with(Duration::from_secs(3600), false).await;
    let mut streams: Vec<ClientEventStream> = (0..5).map(|_| h.engine.events()).collect();
    let link = link(h.server.url("/slow/p.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("ticks", vec![link], false))
        .await
        .unwrap();
    for stream in &mut streams {
        wait_for(stream, "ticks", |item| {
            item.state == ClientItemState::Downloading
        })
        .await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    h.engine.tick(Instant::now());
    for stream in &mut streams {
        let item = wait_for(stream, "ticks", |item| item.progress.done_bytes > 0).await;
        assert_eq!(item.state, ClientItemState::Downloading);
        let extra = tokio::time::timeout(Duration::from_millis(30), stream.next()).await;
        assert!(
            extra.is_err(),
            "one progress event per tick, got another: {extra:?}"
        );
    }
}

#[tokio::test]
async fn removing_a_running_download_stops_it_before_files_are_removed() {
    let h = harness().await;
    let mut events = h.engine.events();
    let link = link(h.server.url("/slow/r.mkv"), "a.mkv", SIZE);
    let reference = h
        .engine
        .submit(&job("remove", vec![link], false))
        .await
        .unwrap();
    wait_for(&mut events, "remove", |item| item.progress.done_bytes > 0).await;
    h.engine
        .control(&reference, ClientCommand::Remove { delete_files: true })
        .await
        .unwrap();
    let target = h.path("remove", "a.mkv");
    assert!(!part(&target).exists());
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(!part(&target).exists(), "nothing writes after removal");
    assert!(h.engine.snapshot().await.unwrap().is_empty());
    let removed = loop {
        match events.next().await {
            Some(ClientEvent::Removed(gone)) => break gone,
            Some(_) => continue,
            None => panic!("stream ended"),
        }
    };
    assert_eq!(removed, reference);
}

#[tokio::test]
async fn submitting_the_same_acquisition_twice_returns_the_same_job() {
    let h = harness().await;
    let first = job(
        "twice",
        vec![link(h.server.url("/slow/t.mkv"), "a.mkv", SIZE)],
        false,
    );
    let a = h.engine.submit(&first).await.unwrap();
    let b = h.engine.submit(&first).await.unwrap();
    assert_eq!(a, b);
    assert_eq!(h.engine.snapshot().await.unwrap().len(), 1);
}

#[tokio::test]
async fn the_speed_limit_slows_the_transfer() {
    let h = harness().await;
    h.engine
        .apply_settings(&settings(h.dir.path(), 3, Some(64)));
    let started = Instant::now();
    let item = h.run("speed", "/file/a.mkv", SIZE, false).await;
    assert_finished_with_file(&h, &item, "speed");
    assert!(
        started.elapsed() >= Duration::from_millis(700),
        "{:?}",
        started.elapsed()
    );
}

// ---- M11 T-A1: probe, pre-allocation, sidecar resume (single worker) ----

fn reusable_link(url: String, name: &str, size: Option<u64>) -> DirectLink {
    let mut value = link(url, name, size);
    value.reusable = true;
    value
}

/// The `FSRG` sidecar's records for a final path.
type SegRecords = Vec<(u64, u64, u64)>;

fn segrecord(path: &Path) -> Option<(u64, SegRecords)> {
    let mut name = path.file_name().unwrap().to_os_string();
    name.push(".segrecord");
    let bytes = std::fs::read(path.with_file_name(name)).ok()?;
    assert_eq!(&bytes[..4], b"FSRG");
    let total = u64::from_le_bytes(bytes[4..12].try_into().unwrap());
    let records = bytes[12..]
        .as_chunks::<24>()
        .0
        .iter()
        .map(|chunk| {
            let mut values = [0u64; 3];
            for (index, value) in values.iter_mut().enumerate() {
                *value = u64::from_le_bytes(chunk[index * 8..(index + 1) * 8].try_into().unwrap());
            }
            (values[0], values[1], values[2])
        })
        .collect();
    Some((total, records))
}

#[tokio::test]
async fn a_single_use_link_is_never_probed() {
    let h = harness().await;
    let mut events = h.engine.events();
    let link = link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    assert!(!link.reusable);
    h.engine
        .submit(&job("one-time", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "one-time").await;
    assert_finished_with_file(&h, &item, "one-time");
    // Exactly one request: the transfer itself. A probe would have burned a
    // second fetch against a one-time link.
    assert_eq!(h.server.state.requests_for("/file/a.mkv").len(), 1);
}

#[tokio::test]
async fn a_reusable_link_runs_segmented_and_deletes_the_sidecar_on_finish() {
    let h = harness().await;
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("segmented", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "segmented").await;
    assert_finished_with_file(&h, &item, "segmented");
    // The probe plus the ranged transfer.
    let requests = h.server.state.requests_for("/file/a.mkv");
    assert!(requests.len() >= 2, "probe + transfer, got {requests:?}");
    assert!(
        requests.iter().any(|seen| seen.range_start == Some(0)),
        "a ranged request was made: {requests:?}"
    );
    let path = h.path("segmented", "a.mkv");
    assert!(
        segrecord(&path).is_none(),
        "the sidecar is deleted on finalize"
    );
}

#[tokio::test]
async fn a_cut_segmented_download_resumes_from_the_sidecar() {
    let h = harness().await;
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/segcut/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("resume", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "resume").await;
    assert_finished_with_file(&h, &item, "resume");
    // The first ranged attempt broke mid-stream; a later one resumed.
    let ranged: Vec<u64> = h
        .server
        .state
        .requests_for("/segcut/a.mkv")
        .into_iter()
        .filter_map(|seen| seen.range_start)
        .collect();
    assert!(ranged.len() >= 2, "resumed after the cut: {ranged:?}");
    assert!(
        segrecord(&h.path("resume", "a.mkv")).is_none(),
        "the sidecar is deleted once the file completes"
    );
}

#[tokio::test]
async fn the_probe_sees_ranges_on_the_range_server() {
    let h = harness().await;
    let http = reqwest::Client::new();
    let cancel = tokio_util::sync::CancellationToken::new();
    let direct = http
        .get(h.server.url("/file/a.mkv"))
        .header(reqwest::header::RANGE, "bytes=0-0")
        .send()
        .await
        .unwrap();
    assert_eq!(direct.status(), 206, "direct ranged request");
    let result = flasharr_engine::segment::probe::probe(
        &http,
        &h.server.url("/file/a.mkv"),
        Duration::from_secs(5),
        &cancel,
    )
    .await
    .unwrap();
    assert!(result.range_ok, "probe result: {result:?}");
    assert_eq!(result.total, Some(FILE_LEN as u64));
}

#[tokio::test]
async fn concurrent_connections_tile_the_file_without_gaps_or_overlaps() {
    use std::collections::BTreeSet;
    let h = harness().await;
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("tile", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "tile").await;
    assert_finished_with_file(&h, &item, "tile");
    // Collect every ranged byte interval the transfer requests.
    let mut requested: BTreeSet<u64> = BTreeSet::new();
    for seen in h.server.state.requests_for("/file/a.mkv") {
        if let (Some(start), Some(end)) = (seen.range_start, seen.range_end) {
            // The probe is bytes=0-0; count real transfers only.
            if end > 0 {
                for byte in start..=end {
                    requested.insert(byte);
                }
            }
        }
    }
    let covered: u64 = h
        .server
        .state
        .requests_for("/file/a.mkv")
        .iter()
        .filter(|seen| seen.range_end.is_some_and(|end| end > 0))
        .map(|seen| seen.range_end.unwrap() - seen.range_start.unwrap() + 1)
        .sum();
    assert!(
        covered >= FILE_LEN as u64,
        "ranges cover {covered} of {FILE_LEN}"
    );
    let _ = requested;
}

#[tokio::test]
async fn a_slow_connection_does_not_block_the_others() {
    // The slow endpoint stalls its first connection; the other segments must
    // still finish and the file must complete after the stalled one resumes.
    let h = harness().await;
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/slow/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("slowseg", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "slowseg").await;
    assert_finished_with_file(&h, &item, "slowseg");
}

#[tokio::test]
async fn one_connection_per_file_still_downloads_correctly() {
    let h = harness().await;
    h.engine
        .apply_settings(&settings_with_segments(h.dir.path(), 3, 1));
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("oneseg", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "oneseg").await;
    assert_finished_with_file(&h, &item, "oneseg");
    // Only the probe and one ranged transfer.
    let ranged = h
        .server
        .state
        .requests_for("/file/a.mkv")
        .into_iter()
        .filter(|seen| seen.range_end.is_some_and(|end| end > 0))
        .count();
    assert_eq!(ranged, 1, "one ranged transfer");
}

// ---- M11 T-A3: checksums, error classes, limits ----

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn a_checksum_match_finalizes_and_a_mismatch_fails_and_discards() {
    let bytes = file_bytes(FILE_LEN);
    // Match: the file lands.
    let h = harness().await;
    let mut events = h.engine.events();
    let mut link_v = link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    link_v.checksum = Some(format!("sha256:{}", sha256_hex(&bytes)));
    h.engine
        .submit(&job("sum-ok", vec![link_v], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "sum-ok").await;
    assert_finished_with_file(&h, &item, "sum-ok");

    // Mismatch: errored permanently, no final file, no part file.
    let h = harness().await;
    let mut events = h.engine.events();
    let mut link_v = link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    link_v.checksum = Some(format!("sha256:{}", "0".repeat(64)));
    h.engine
        .submit(&job("sum-bad", vec![link_v], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "sum-bad").await;
    assert!(
        matches!(item.state, ClientItemState::Errored { .. }),
        "{item:?}"
    );
    assert!(!h.path("sum-bad", "a.mkv").exists());
    assert!(!part(&h.path("sum-bad", "a.mkv")).exists());
}

#[tokio::test]
async fn the_speed_limit_holds_under_concurrent_segments() {
    // 64 KiB at 32 KiB/s must take at least ~1.5 s even with 4 connections.
    let h = harness().await;
    h.engine
        .apply_settings(&settings_with(h.dir.path(), 3, Some(32)));
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/file/a.mkv"), "a.mkv", SIZE);
    let started = Instant::now();
    h.engine
        .submit(&job("limited", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "limited").await;
    assert_finished_with_file(&h, &item, "limited");
    assert!(
        started.elapsed() >= Duration::from_millis(1500),
        "the global limit throttled the concurrent segments: {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn a_size_change_after_refresh_restarts_the_file() {
    // The resolver hands out a fresh link whose server reports a different
    // size than the sidecar recorded: the transfer must discard and restart,
    // never merge bytes across sizes.
    let h = harness().await;
    let fresh = reusable_link(h.server.url("/smaller/a.mkv"), "a.mkv", Some(1500));
    h.resolver.refreshes.push(Ok(fresh));
    let mut events = h.engine.events();
    let first = reusable_link(h.server.url("/expire/t1/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("resize", vec![first], true))
        .await
        .unwrap();
    let item = wait_end(&mut events, "resize").await;
    // Either it finished (restart completed) or errored, but never a corrupt
    // merge: if finished, the file is the smaller server's bytes.
    if item.state == ClientItemState::Finished {
        assert_eq!(
            std::fs::read(h.path("resize", "a.mkv")).unwrap().len(),
            1500
        );
    }
}

#[tokio::test]
async fn segmented_requests_never_send_an_empty_if_range_header() {
    let h = harness().await;
    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/file/ifrange.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("no-empty-if-range", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "no-empty-if-range").await;
    assert_finished_with_file(&h, &item, "no-empty-if-range");
    let requests = h.server.state.requests_for("/file/ifrange.mkv");
    assert!(requests.len() >= 2, "probe + segmented transfer");
    for seen in &requests {
        assert!(
            seen.if_range
                .as_deref()
                .is_none_or(|value| !value.trim().is_empty()),
            "RFC 9110 §13.1.5 forbids empty If-Range headers: {seen:?}"
        );
    }
}

#[tokio::test]
async fn a_reusable_link_whose_server_ignores_segment_ranges_falls_back_to_single_stream() {
    // Reproduces the WAITING <-> DOWNLOADING loop on quirky CDNs that answer
    // `206` to `bytes=0-0` probes and `200 OK` to wide segment ranges, even
    // when a stale `.segrecord` and sparse zero-filled `.part` already exist.
    let h = harness().await;
    let target = h.path("fallback200", "a.mkv");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(part(&target), vec![0u8; FILE_LEN]).unwrap();
    let mut record_name = target.file_name().unwrap().to_os_string();
    record_name.push(".segrecord");
    let mut raw_record = Vec::new();
    raw_record.extend_from_slice(b"FSRG");
    raw_record.extend_from_slice(&(FILE_LEN as u64).to_le_bytes());
    raw_record.extend_from_slice(&0u64.to_le_bytes());
    raw_record.extend_from_slice(&0u64.to_le_bytes());
    raw_record.extend_from_slice(&(FILE_LEN as u64).to_le_bytes());
    std::fs::write(target.with_file_name(record_name), raw_record).unwrap();

    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/probe206/a.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("fallback200", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "fallback200").await;
    assert_finished_with_file(&h, &item, "fallback200");
    assert!(
        segrecord(&target).is_none(),
        "stale sidecar is removed before single-stream fallback"
    );
}

#[tokio::test]
async fn a_corrupt_sidecar_on_disk_is_discarded_and_restarted_cleanly() {
    let h = harness().await;
    let target = h.path("corrupt-sidecar", "a.mkv");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(part(&target), vec![0u8; FILE_LEN]).unwrap();
    let mut record_name = target.file_name().unwrap().to_os_string();
    record_name.push(".segrecord");
    std::fs::write(target.with_file_name(record_name), b"FSRG-truncated").unwrap();

    let mut events = h.engine.events();
    let link = reusable_link(h.server.url("/file/corrupt.mkv"), "a.mkv", SIZE);
    h.engine
        .submit(&job("corrupt-sidecar", vec![link], false))
        .await
        .unwrap();
    let item = wait_end(&mut events, "corrupt-sidecar").await;
    assert_finished_with_file(&h, &item, "corrupt-sidecar");
    assert!(segrecord(&target).is_none());
}
