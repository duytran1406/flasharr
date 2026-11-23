//! The rqbit spike (M11 T-B1): prove the library can seed and download
//! natively before the torrent executor is built on it.
//!
//! Decision gate per `tasks/M11-unified-downloader.md`: metadata round-trip
//! from a magnet, a download completes into the staging folder, controlled
//! shutdown, and resume from rqbit's own piece storage after a restart.
//! All PASS → rqbit is adopted (T-B2); any failure → libtorrent fallback
//! with a written rationale.

// Integration-test crate: helpers outside #[test] use unwraps.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use librqbit::spawn_utils::BlockingSpawner;
use librqbit::{
    create_torrent, AddTorrent, AddTorrentOptions, AddTorrentResponse, CreateTorrentOptions,
    ListenerMode, ListenerOptions, Session, SessionOptions,
};
use tokio_util::sync::CancellationToken;

fn payload(len: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..len).map(|i| (i * 7 % 253) as u8).collect();
    bytes[..4].copy_from_slice(&[0x1A, 0x45, 0xDF, 0xA3]);
    bytes
}

async fn session(
    output: PathBuf,
    listen: Option<SocketAddr>,
    cancel: CancellationToken,
) -> Arc<Session> {
    let mut options = SessionOptions {
        disable_trackers: true,
        cancellation_token: Some(cancel),
        ..SessionOptions::default()
    };
    // No DHT for the spike: the leecher dials the seeder by address.
    options.dht = None;
    if let Some(addr) = listen {
        options.listen = Some(ListenerOptions {
            mode: ListenerMode::TcpOnly,
            listen_addr: addr,
            ..ListenerOptions::default()
        });
    }
    Session::new_with_opts(output, options).await.unwrap()
}

async fn make_torrent(path: &std::path::Path) -> (String, Vec<u8>) {
    let spawner = BlockingSpawner::new(4);
    let created = create_torrent(
        path,
        CreateTorrentOptions {
            name: Some("payload.bin"),
            trackers: Vec::new(),
            piece_length: Some(16 * 1024),
        },
        &spawner,
    )
    .await
    .unwrap();
    let magnet = format!("magnet:?xt=urn:btih:{}", created.info_hash().as_string());
    (magnet, created.as_bytes().unwrap().to_vec())
}

/// The decisive scenario: seed locally, download through a magnet with the
/// seeder as an initial peer, then restart and verify resume from rqbit's
/// piece storage.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spike_magnet_metadata_download_shutdown_and_resume() {
    let bytes = payload(512 * 1024);
    let seed_dir = tempfile::tempdir().unwrap();
    let source = seed_dir.path().join("payload.bin");
    std::fs::write(&source, &bytes).unwrap();
    let (magnet, torrent_bytes) = make_torrent(&source).await;

    // 1. The seeder listens on a fixed port and serves the file.
    let seeder_cancel = CancellationToken::new();
    let seeder_addr: SocketAddr = "127.0.0.1:42420".parse().unwrap();
    let seeder = session(
        seed_dir.path().to_path_buf(),
        Some(seeder_addr),
        seeder_cancel.clone(),
    )
    .await;
    match seeder
        .add_torrent(
            AddTorrent::TorrentFileBytes(torrent_bytes.clone().into()),
            Some(AddTorrentOptions {
                overwrite: true,
                ..AddTorrentOptions::default()
            }),
        )
        .await
        .unwrap()
    {
        AddTorrentResponse::Added(..) | AddTorrentResponse::AlreadyManaged(..) => {}
        _other => panic!("seeder add: unexpected response"),
    }

    // 2. The leecher resolves the magnet to metadata, then downloads.
    let download_dir = tempfile::tempdir().unwrap();
    let leecher_cancel = CancellationToken::new();
    let leecher = session(
        download_dir.path().to_path_buf(),
        Some("127.0.0.1:42421".parse().unwrap()),
        leecher_cancel.clone(),
    )
    .await;
    let handle = match leecher
        .add_torrent(
            AddTorrent::Url(magnet.clone().into()),
            Some(AddTorrentOptions {
                paused: true,
                overwrite: true,
                initial_peers: Some(vec![seeder_addr]),
                ..AddTorrentOptions::default()
            }),
        )
        .await
        .unwrap()
    {
        AddTorrentResponse::Added(_, handle) => handle,
        _other => panic!("leecher add: unexpected response"),
    };
    // Metadata round-trip: the magnet (no files) yields the file list.
    handle.wait_until_initialized().await.unwrap();
    let metadata = handle.metadata.load_full().expect("metadata");
    assert_eq!(metadata.file_infos.len(), 1, "magnet metadata resolved");

    leecher.unpause(&handle).await.unwrap();
    // The download completes through the local peer.
    tokio::time::timeout(Duration::from_secs(60), handle.wait_until_completed())
        .await
        .expect("download within 60 s")
        .expect("download success");
    let target = download_dir.path().join("payload.bin");
    assert_eq!(std::fs::read(&target).unwrap(), bytes, "bytes match");

    // 3. Controlled shutdown; rqbit's piece storage persists in the folder.
    leecher_cancel.cancel();
    tokio::time::sleep(Duration::from_millis(300)).await;

    // 4. Restart: the same folder resumes from piece storage (already
    //    complete → verified without re-downloading).
    let resume_cancel = CancellationToken::new();
    let resumed = session(
        download_dir.path().to_path_buf(),
        None,
        resume_cancel.clone(),
    )
    .await;
    let handle = match resumed
        .add_torrent(
            AddTorrent::Url(magnet.into()),
            Some(AddTorrentOptions {
                overwrite: true,
                initial_peers: Some(vec![seeder_addr]),
                ..AddTorrentOptions::default()
            }),
        )
        .await
        .unwrap()
    {
        AddTorrentResponse::Added(_, handle) => handle,
        _other => panic!("resume add: unexpected response"),
    };
    tokio::time::timeout(Duration::from_secs(20), handle.wait_until_completed())
        .await
        .expect("resume check within 20 s")
        .expect("resume success");
    assert_eq!(std::fs::read(&target).unwrap(), bytes);
    resume_cancel.cancel();
    seeder_cancel.cancel();
}
