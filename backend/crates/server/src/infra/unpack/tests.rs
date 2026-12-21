//! Unit and `Placement` integration tests for pure-Rust `.zip`, RAR4, and RAR5 unpacking.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

use flasharr_core::{
    app::{
        acquisition::{Downloaded, PlacementStep},
        import::{FixedConfig, Placement, PlacementConfig},
        settings::LibrarySettings,
    },
    domain::{
        acquisition::{Acquisition, AcquisitionState, Origin},
        ids::{AcquisitionId, ClientId, ProviderId},
        locator::{Locator, SensitiveUrl},
        media::{ExternalIds, MediaKind, MediaRef, Target},
        plan::{Executor, Plan, Transport},
        time::Timestamp,
    },
    ports::{FileOps, LinkKind},
};
use tempfile::tempdir;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use super::{
    detect_archive_heads,
    safety::{crc32_ieee, Crc32Hasher},
    unpack_archives_in_dir, unpack_archives_in_dir_with_config, ArchiveKind, UnpackConfig,
    UnpackError, COMPLETE_MARKER_NAME, UNPACKED_DIR_NAME,
};
use crate::infra::LocalFileOps;

// ---- Synthetic RAR4 & RAR5 spec-compliant test archive builders ------------

fn encode_rar5_vint(mut val: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
    out
}

fn wrap_rar5_block(body: &[u8], payload: &[u8]) -> Vec<u8> {
    let size_vint = encode_rar5_vint(body.len() as u64);
    let mut hasher = Crc32Hasher::new();
    hasher.update(&size_vint);
    hasher.update(body);
    let crc = hasher.finalize();
    let mut out = Vec::with_capacity(4 + size_vint.len() + body.len() + payload.len());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&size_vint);
    out.extend_from_slice(body);
    out.extend_from_slice(payload);
    out
}

fn rar5_main_block(is_volume: bool) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&encode_rar5_vint(1));
    body.extend_from_slice(&encode_rar5_vint(0));
    body.extend_from_slice(&encode_rar5_vint(u64::from(is_volume)));
    wrap_rar5_block(&body, &[])
}

fn rar5_end_block(more_volumes: bool) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&encode_rar5_vint(5));
    body.extend_from_slice(&encode_rar5_vint(0));
    body.extend_from_slice(&encode_rar5_vint(u64::from(more_volumes)));
    wrap_rar5_block(&body, &[])
}

struct RarTestEntry<'a> {
    name: &'a str,
    chunk_data: &'a [u8],
    total_unpacked_size: u64,
    full_crc32: u32,
    method: u8,
    split_before: bool,
    split_after: bool,
    encrypted: bool,
    is_symlink: bool,
}

impl<'a> RarTestEntry<'a> {
    fn stored(name: &'a str, data: &'a [u8], method: u8) -> Self {
        Self {
            name,
            chunk_data: data,
            total_unpacked_size: data.len() as u64,
            full_crc32: crc32_ieee(data),
            method,
            split_before: false,
            split_after: false,
            encrypted: false,
            is_symlink: false,
        }
    }
}

fn rar5_file_block(entry: &RarTestEntry<'_>) -> Vec<u8> {
    let mut extra = Vec::new();
    if entry.encrypted {
        let rec_body = [1_u8, 0, 0];
        extra.extend_from_slice(&encode_rar5_vint(rec_body.len() as u64));
        extra.extend_from_slice(&rec_body);
    }
    if entry.is_symlink {
        let rec_body = [5_u8, 1, 0];
        extra.extend_from_slice(&encode_rar5_vint(rec_body.len() as u64));
        extra.extend_from_slice(&rec_body);
    }
    let mut hflags = 0x0002_u64;
    if !extra.is_empty() {
        hflags |= 0x0001;
    }
    if entry.split_before {
        hflags |= 0x0008;
    }
    if entry.split_after {
        hflags |= 0x0010;
    }
    let mut body = Vec::new();
    body.extend_from_slice(&encode_rar5_vint(2));
    body.extend_from_slice(&encode_rar5_vint(hflags));
    if !extra.is_empty() {
        body.extend_from_slice(&encode_rar5_vint(extra.len() as u64));
    }
    body.extend_from_slice(&encode_rar5_vint(entry.chunk_data.len() as u64));
    body.extend_from_slice(&encode_rar5_vint(0x0004));
    body.extend_from_slice(&encode_rar5_vint(entry.total_unpacked_size));
    body.extend_from_slice(&encode_rar5_vint(0o100_644));
    body.extend_from_slice(&entry.full_crc32.to_le_bytes());
    body.extend_from_slice(&encode_rar5_vint(u64::from(entry.method) << 7));
    body.extend_from_slice(&encode_rar5_vint(1));
    body.extend_from_slice(&encode_rar5_vint(entry.name.len() as u64));
    body.extend_from_slice(entry.name.as_bytes());
    body.extend_from_slice(&extra);
    wrap_rar5_block(&body, entry.chunk_data)
}

fn build_rar5_volume(entries: &[RarTestEntry<'_>], is_vol: bool, more_vols: bool) -> Vec<u8> {
    let mut out = b"Rar!\x1A\x07\x01\x00".to_vec();
    out.extend_from_slice(&rar5_main_block(is_vol));
    for entry in entries {
        out.extend_from_slice(&rar5_file_block(entry));
    }
    out.extend_from_slice(&rar5_end_block(more_vols));
    out
}

fn wrap_rar4_header(head_type: u8, flags: u16, after_base: &[u8]) -> Vec<u8> {
    let head_size = (7 + after_base.len()) as u16;
    let mut hdr = Vec::with_capacity(usize::from(head_size));
    hdr.extend_from_slice(&[0, 0, head_type]);
    hdr.extend_from_slice(&flags.to_le_bytes());
    hdr.extend_from_slice(&head_size.to_le_bytes());
    hdr.extend_from_slice(after_base);
    let crc16 = (crc32_ieee(&hdr[2..]) & 0xFFFF) as u16;
    hdr[0..2].copy_from_slice(&crc16.to_le_bytes());
    hdr
}

fn rar4_file_block(entry: &RarTestEntry<'_>, use_large_64: bool) -> Vec<u8> {
    let mut flags = 0x8000_u16;
    if entry.split_before {
        flags |= 0x0001;
    }
    if entry.split_after {
        flags |= 0x0002;
    }
    if entry.encrypted {
        flags |= 0x0004;
    }
    if use_large_64 {
        flags |= 0x0100;
    }
    let pack_len = entry.chunk_data.len() as u64;
    let unp_len = entry.total_unpacked_size;
    let attr: u32 = if entry.is_symlink {
        0o120_777
    } else {
        0o100_644
    };
    let mut fields = Vec::new();
    fields.extend_from_slice(&(pack_len as u32).to_le_bytes());
    fields.extend_from_slice(&(unp_len as u32).to_le_bytes());
    fields.push(3);
    fields.extend_from_slice(&entry.full_crc32.to_le_bytes());
    fields.extend_from_slice(&0_u32.to_le_bytes());
    fields.push(29);
    fields.push(entry.method);
    fields.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
    fields.extend_from_slice(&attr.to_le_bytes());
    if use_large_64 {
        fields.extend_from_slice(&((pack_len >> 32) as u32).to_le_bytes());
        fields.extend_from_slice(&((unp_len >> 32) as u32).to_le_bytes());
    }
    fields.extend_from_slice(entry.name.as_bytes());
    let mut block = wrap_rar4_header(0x74, flags, &fields);
    block.extend_from_slice(entry.chunk_data);
    block
}

fn build_rar4_volume(
    entries: &[RarTestEntry<'_>],
    header_encrypted: bool,
    use_large_64: bool,
) -> Vec<u8> {
    let mut out = b"Rar!\x1A\x07\x00".to_vec();
    let main_flags = if header_encrypted { 0x0080 } else { 0x0001 };
    out.extend_from_slice(&wrap_rar4_header(0x73, main_flags, &[0_u8; 6]));
    for entry in entries {
        out.extend_from_slice(&rar4_file_block(entry, use_large_64));
    }
    out.extend_from_slice(&wrap_rar4_header(0x7B, 0, &[]));
    out
}

fn build_fake_pe_binary() -> Vec<u8> {
    let mut pe = vec![0_u8; 128];
    pe[0] = b'M';
    pe[1] = b'Z';
    pe[0x3C..0x40].copy_from_slice(&64_u32.to_le_bytes());
    pe[64..68].copy_from_slice(b"PE\0\0");
    pe
}

fn write_sample_zip_with_hazards(zip_path: &Path, mkv_bytes: &[u8], srt_bytes: &[u8]) {
    let file = fs::File::create(zip_path).unwrap();
    let mut zw = ZipWriter::new(file);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zw.start_file("Release/Movie.2024.1080p.mkv", deflated)
        .unwrap();
    zw.write_all(mkv_bytes).unwrap();
    zw.start_file("Release/Subs/Movie.2024.1080p.vi.srt", deflated)
        .unwrap();
    zw.write_all(srt_bytes).unwrap();

    for bad_exe in [
        "codec_pack.exe",
        "install.bat",
        "screensaver.scr",
        "autorun.cmd",
        "stage2.ps1",
        "setup.msi",
        "inject.dll",
        "loader.vbs",
    ] {
        zw.start_file(bad_exe, deflated).unwrap();
        zw.write_all(b"malicious-script-or-binary").unwrap();
    }
    zw.start_file("FakeVideoElf.mkv", deflated).unwrap();
    zw.write_all(b"\x7FELF\x02\x01\x01\0sneaky-linux-binary")
        .unwrap();
    zw.start_file("FakeVideoPe.mp4", deflated).unwrap();
    zw.write_all(&build_fake_pe_binary()).unwrap();

    for slip in [
        "../evil.mkv",
        "..\\evil_win.srt",
        "Release/../../escaped.mkv",
        "/etc/evil.mp4",
        "C:\\Windows\\evil.mkv",
        ".unpacked/.complete",
    ] {
        zw.start_file(slip, deflated).unwrap();
        zw.write_all(b"zip-slip-attempt").unwrap();
    }
    zw.add_symlink("symlink_attack.mkv", "/etc/passwd", deflated)
        .unwrap();
    zw.start_file("Release/release.nfo", deflated).unwrap();
    zw.write_all(b"scene nfo").unwrap();
    zw.finish().unwrap();
}

// ---- Unit Tests ------------------------------------------------------------

#[test]
fn ieee_crc32_matches_standard_check_vector() {
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
}

#[test]
fn zip_extracts_media_and_subtitles_while_blocking_malware_and_zip_slip() {
    let root = tempdir().unwrap();
    let dl_dir = root.path().join("acq_zip");
    fs::create_dir_all(&dl_dir).unwrap();
    let mkv_bytes = b"\x1A\x45\xDF\xA3matroska-1080p-video-stream-payload";
    let srt_bytes = b"1\n00:00:01,000 --> 00:00:03,000\nXin chao Flasharr!\n";
    write_sample_zip_with_hazards(&dl_dir.join("Movie.2024.1080p.zip"), mkv_bytes, srt_bytes);

    let report = unpack_archives_in_dir(&dl_dir).unwrap();
    assert!(!report.already_complete);
    assert_eq!(report.extracted_files.len(), 2);
    assert_eq!(report.rejected_dangerous_entries.len(), 10);
    assert_eq!(report.rejected_unsafe_paths.len(), 7);
    assert_eq!(report.ignored_entries, vec!["Release/release.nfo"]);

    let unpacked_mkv = dl_dir.join(".unpacked/Release/Movie.2024.1080p.mkv");
    let unpacked_srt = dl_dir.join(".unpacked/Release/Subs/Movie.2024.1080p.vi.srt");
    assert_eq!(fs::read(&unpacked_mkv).unwrap(), mkv_bytes);
    assert_eq!(fs::read(&unpacked_srt).unwrap(), srt_bytes);
    assert!(dl_dir
        .join(UNPACKED_DIR_NAME)
        .join(COMPLETE_MARKER_NAME)
        .is_file());

    assert!(!root.path().join("evil.mkv").exists());
    assert!(!root.path().join("evil_win.srt").exists());
    assert!(!root.path().join("escaped.mkv").exists());
    assert!(!dl_dir.join(".unpacked/FakeVideoElf.mkv").exists());
    assert!(!dl_dir.join(".unpacked/FakeVideoPe.mp4").exists());
    assert!(!dl_dir.join(".unpacked/symlink_attack.mkv").exists());
}

#[test]
fn zip_bomb_aborts_on_byte_quota_and_ratio_guard_without_leaving_partial_files() {
    let dir = tempdir().unwrap();
    let bomb_zip = dir.path().join("bomb.zip");
    let file = fs::File::create(&bomb_zip).unwrap();
    let mut zw = ZipWriter::new(file);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zw.start_file("part1.mkv", deflated).unwrap();
    zw.write_all(&(0..40_000_u32).map(|i| (i % 251) as u8).collect::<Vec<_>>())
        .unwrap();
    zw.start_file("part2.mkv", deflated).unwrap();
    zw.write_all(&vec![0_u8; 512 * 1024]).unwrap();
    zw.finish().unwrap();

    // 1) Cumulative byte-quota cap abort cleans up part1.mkv and omits .complete:
    let strict_bytes_cfg = UnpackConfig {
        max_total_extracted_bytes: 64 * 1024,
        max_single_file_bytes: 600 * 1024,
        max_compression_ratio: 100_000,
        max_entries: 100,
    };
    let err = unpack_archives_in_dir_with_config(dir.path(), &strict_bytes_cfg).unwrap_err();
    assert!(matches!(err, UnpackError::QuotaExceeded(_)), "got {err:?}");
    assert!(!dir.path().join(UNPACKED_DIR_NAME).exists());

    // 2) Default 100:1 compression-ratio guard catches the 512 KiB zero-bomb:
    let ratio_err = unpack_archives_in_dir(dir.path()).unwrap_err();
    assert!(
        matches!(ratio_err, UnpackError::QuotaExceeded(_)),
        "got {ratio_err:?}"
    );
    assert!(!dir.path().join(UNPACKED_DIR_NAME).exists());
}

#[test]
fn rar5_single_volume_extracts_stored_mkv_and_blocks_hazards() {
    let dir = tempdir().unwrap();
    let mkv = b"\x1A\x45\xDF\xA3rar5-single-volume-hevc-stream";
    let mut symlink_entry = RarTestEntry::stored("sym.mkv", b"/etc/shadow", 0);
    symlink_entry.is_symlink = true;
    let vol = build_rar5_volume(
        &[
            RarTestEntry::stored("Film.2024.2160p.mkv", mkv, 0),
            RarTestEntry::stored("../escape.mkv", b"bad", 0),
            RarTestEntry::stored("trojan.exe", b"exe", 0),
            symlink_entry,
        ],
        false,
        false,
    );
    fs::write(dir.path().join("Film.2024.rar"), vol).unwrap();

    let rep = unpack_archives_in_dir(dir.path()).unwrap();
    assert_eq!(rep.extracted_files.len(), 1);
    assert_eq!(rep.rejected_unsafe_paths, vec!["../escape.mkv", "sym.mkv"]);
    assert_eq!(rep.rejected_dangerous_entries, vec!["trojan.exe"]);
    assert_eq!(
        fs::read(dir.path().join(".unpacked/Film.2024.2160p.mkv")).unwrap(),
        mkv
    );
}

#[test]
fn rar5_multivolume_part01_part02_part03_concatenates_stored_mkv() {
    let dir = tempdir().unwrap();
    let full_mkv: Vec<u8> = (0..150_000_u32).map(|i| (i % 251) as u8).collect();
    let full_crc = crc32_ieee(&full_mkv);
    let (c1, rest) = full_mkv.split_at(60_000);
    let (c2, c3) = rest.split_at(55_000);
    let vi_srt = b"1\n00:00:02,000 --> 00:00:05,000\nPhu de tieng Viet\n";

    let mk_part = |chunk: &'static [u8], before: bool, after: bool, crc: u32| RarTestEntry {
        name: "Show.S01E01.1080p.mkv",
        chunk_data: chunk,
        total_unpacked_size: 150_000,
        full_crc32: crc,
        method: 0,
        split_before: before,
        split_after: after,
        encrypted: false,
        is_symlink: false,
    };
    let c1_leaked: &'static [u8] = Box::leak(c1.to_vec().into_boxed_slice());
    let c2_leaked: &'static [u8] = Box::leak(c2.to_vec().into_boxed_slice());
    let c3_leaked: &'static [u8] = Box::leak(c3.to_vec().into_boxed_slice());

    let p1 = build_rar5_volume(&[mk_part(c1_leaked, false, true, 0)], true, true);
    let p2 = build_rar5_volume(&[mk_part(c2_leaked, true, true, 0)], true, true);
    let p3 = build_rar5_volume(
        &[
            mk_part(c3_leaked, true, false, full_crc),
            RarTestEntry::stored("Show.S01E01.1080p.vi.srt", vi_srt, 0),
        ],
        true,
        false,
    );
    fs::write(dir.path().join("Show.S01E01.part01.rar"), p1).unwrap();
    fs::write(dir.path().join("Show.S01E01.part02.rar"), p2).unwrap();
    fs::write(dir.path().join("Show.S01E01.part03.rar"), p3).unwrap();

    let heads = detect_archive_heads(dir.path()).unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[0].kind, ArchiveKind::Rar5);
    assert_eq!(heads[0].volumes.len(), 3);

    let report = unpack_archives_in_dir(dir.path()).unwrap();
    assert_eq!(report.extracted_files.len(), 2);
    assert_eq!(
        fs::read(dir.path().join(".unpacked/Show.S01E01.1080p.mkv")).unwrap(),
        full_mkv
    );
    assert_eq!(
        fs::read(dir.path().join(".unpacked/Show.S01E01.1080p.vi.srt")).unwrap(),
        vi_srt
    );
}

#[test]
fn rar4_single_large64_and_multivolume_part_and_classic_r00_extract_cleanly() {
    let single_dir = tempdir().unwrap();
    let payload = b"rar4-stored-video-stream-with-large-64bit-header";
    let mut symlink_entry = RarTestEntry::stored("evil_link.mkv", b"/etc/hosts", 0x30);
    symlink_entry.is_symlink = true;
    let single_vol = build_rar4_volume(
        &[
            RarTestEntry::stored("Classic.Movie.1999.mkv", payload, 0x30),
            symlink_entry,
        ],
        false,
        true,
    );
    fs::write(single_dir.path().join("classic.rar"), single_vol).unwrap();
    let rep = unpack_archives_in_dir(single_dir.path()).unwrap();
    assert_eq!(rep.extracted_files.len(), 1);
    assert_eq!(rep.rejected_unsafe_paths, vec!["evil_link.mkv"]);
    assert_eq!(
        fs::read(single_dir.path().join(".unpacked/Classic.Movie.1999.mkv")).unwrap(),
        payload
    );

    for names in [
        ["scene.part01.rar", "scene.part02.rar"],
        ["scene.rar", "scene.r00"],
        ["scene.r00", "scene.r01"],
    ] {
        verify_two_part_rar4_set(names);
    }
}

fn verify_two_part_rar4_set(names: [&str; 2]) {
    let dir = tempdir().unwrap();
    let full: Vec<u8> = (0..80_000_u32).map(|i| ((i * 7) % 253) as u8).collect();
    let crc = crc32_ieee(&full);
    let (p1, p2) = full.split_at(45_000);
    let v1 = build_rar4_volume(
        &[RarTestEntry {
            name: "Scene.2024.1080p.mkv",
            chunk_data: p1,
            total_unpacked_size: full.len() as u64,
            full_crc32: 0,
            method: 0x30,
            split_before: false,
            split_after: true,
            encrypted: false,
            is_symlink: false,
        }],
        false,
        false,
    );
    let v2 = build_rar4_volume(
        &[RarTestEntry {
            name: "Scene.2024.1080p.mkv",
            chunk_data: p2,
            total_unpacked_size: full.len() as u64,
            full_crc32: crc,
            method: 0x30,
            split_before: true,
            split_after: false,
            encrypted: false,
            is_symlink: false,
        }],
        false,
        false,
    );
    fs::write(dir.path().join(names[0]), v1).unwrap();
    fs::write(dir.path().join(names[1]), v2).unwrap();

    let report = unpack_archives_in_dir(dir.path()).unwrap();
    assert_eq!(report.archives_processed.len(), 2);
    assert_eq!(
        fs::read(dir.path().join(".unpacked/Scene.2024.1080p.mkv")).unwrap(),
        full
    );
}

#[test]
fn rar4_and_rar5_reject_compressed_and_encrypted_archives() {
    let d1 = tempdir().unwrap();
    let comp5 = build_rar5_volume(
        &[RarTestEntry::stored("Compressed.mkv", b"lzss", 3)],
        false,
        false,
    );
    fs::write(d1.path().join("c5.rar"), comp5).unwrap();
    assert!(matches!(
        unpack_archives_in_dir(d1.path()),
        Err(UnpackError::CompressedRarUnsupported(_))
    ));

    let d2 = tempdir().unwrap();
    let comp4 = build_rar4_volume(
        &[RarTestEntry::stored("Compressed4.mkv", b"lzss", 0x33)],
        false,
        false,
    );
    fs::write(d2.path().join("c4.rar"), comp4).unwrap();
    assert!(matches!(
        unpack_archives_in_dir(d2.path()),
        Err(UnpackError::CompressedRarUnsupported(_))
    ));

    let d3 = tempdir().unwrap();
    let mut enc_entry = RarTestEntry::stored("Secret.mkv", b"cipher", 0);
    enc_entry.encrypted = true;
    fs::write(
        d3.path().join("enc5.rar"),
        build_rar5_volume(&[enc_entry], false, false),
    )
    .unwrap();
    assert!(matches!(
        unpack_archives_in_dir(d3.path()),
        Err(UnpackError::EncryptedArchive(_))
    ));

    let d4 = tempdir().unwrap();
    fs::write(
        d4.path().join("enc4.rar"),
        build_rar4_volume(&[], true, false),
    )
    .unwrap();
    assert!(matches!(
        unpack_archives_in_dir(d4.path()),
        Err(UnpackError::EncryptedArchive(_))
    ));
}

#[test]
fn rar5_detects_crc_mismatch_and_missing_continuation_volumes() {
    let d_crc = tempdir().unwrap();
    let mut bad = RarTestEntry::stored("Corrupt.mkv", b"actual-bytes", 0);
    bad.full_crc32 = 0xDEAD_BEEF;
    fs::write(
        d_crc.path().join("badcrc.rar"),
        build_rar5_volume(&[bad], false, false),
    )
    .unwrap();
    assert!(matches!(
        unpack_archives_in_dir(d_crc.path()),
        Err(UnpackError::CrcMismatch { .. })
    ));
    assert!(!d_crc.path().join(UNPACKED_DIR_NAME).exists());

    let d_missing = tempdir().unwrap();
    let mut half = RarTestEntry::stored("Half.mkv", b"part1", 0);
    half.split_after = true;
    fs::write(
        d_missing.path().join("Half.part01.rar"),
        build_rar5_volume(&[half], true, true),
    )
    .unwrap();
    assert!(matches!(
        unpack_archives_in_dir(d_missing.path()),
        Err(UnpackError::MissingVolume(_))
    ));
}

#[test]
fn second_pass_is_idempotent_and_does_not_reextract_bytes() {
    let dir = tempdir().unwrap();
    let payload = b"first-pass-extracted-mkv-payload";
    let vol = build_rar5_volume(
        &[RarTestEntry::stored("Idempotent.2024.mkv", payload, 0)],
        false,
        false,
    );
    let archive_path = dir.path().join("Idempotent.2024.rar");
    fs::write(&archive_path, vol).unwrap();

    let first = unpack_archives_in_dir(dir.path()).unwrap();
    assert!(!first.already_complete);
    assert_eq!(first.bytes_extracted, payload.len() as u64);
    let extracted_mkv = dir.path().join(".unpacked/Idempotent.2024.mkv");
    assert_eq!(fs::read(&extracted_mkv).unwrap(), payload);

    fs::write(&archive_path, b"corrupted-after-unpack").unwrap();
    fs::write(&extracted_mkv, b"sentinel-untouched").unwrap();

    let second = unpack_archives_in_dir(dir.path()).unwrap();
    assert!(second.already_complete);
    assert_eq!(second.bytes_extracted, 0);
    assert!(second.archives_processed.is_empty());
    assert_eq!(second.extracted_files, vec![extracted_mkv.clone()]);
    assert_eq!(fs::read(&extracted_mkv).unwrap(), b"sentinel-untouched");
}

// ---- Placement + LocalFileOps End-to-End Integration -----------------------

fn torrent_movie_acquisition(id: &str, title: &str, year: u16) -> Acquisition {
    let bt_exec = Executor::Engine {
        client: ClientId::new("engine").unwrap(),
        resolver: ProviderId::new("engine").unwrap(),
        transport: Transport::NativeTorrent,
    };
    Acquisition {
        id: AcquisitionId::new(id).unwrap(),
        origin: Origin::Ui,
        title: format!("{title}.{year}.1080p"),
        media: Some(MediaRef {
            kind: MediaKind::Movie,
            ids: ExternalIds::default(),
            title: title.into(),
            year: Some(year),
        }),
        target: Some(Target::Movie),
        locator: Locator::HostedFile {
            url: SensitiveUrl::new("https://host.example/file/ABC"),
        },
        state: AcquisitionState::Placing,
        progress: None,
        files: Vec::new(),
        plan: Plan::new(vec![bt_exec]).unwrap(),
        error: None,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
        batch_id: None,
        batch_name: None,
    }
}

fn build_placement(downloads: &Path, movies: &Path, series: &Path) -> Placement {
    let cfg = PlacementConfig {
        download_root: downloads.to_path_buf(),
        library: LibrarySettings {
            movies_root: movies.to_string_lossy().into_owned(),
            series_root: series.to_string_lossy().into_owned(),
            link_kind: LinkKind::Move,
            symlink_real_base: None,
            ..LibrarySettings::default()
        },
    };
    Placement::new(
        Arc::new(LocalFileOps::default()),
        Arc::new(FixedConfig(cfg)),
    )
}

fn write_split_rar4_scene_release(acq_dir: &Path, video_bytes: &[u8]) {
    fs::create_dir_all(acq_dir).unwrap();
    let (half1, half2) = video_bytes.split_at(16);
    let crc = crc32_ieee(video_bytes);
    let vol_rar = build_rar4_volume(
        &[RarTestEntry {
            name: "Dune.2024.1080p.mkv",
            chunk_data: half1,
            total_unpacked_size: video_bytes.len() as u64,
            full_crc32: 0,
            method: 0x30,
            split_before: false,
            split_after: true,
            encrypted: false,
            is_symlink: false,
        }],
        false,
        false,
    );
    let vol_r00 = build_rar4_volume(
        &[RarTestEntry {
            name: "Dune.2024.1080p.mkv",
            chunk_data: half2,
            total_unpacked_size: video_bytes.len() as u64,
            full_crc32: crc,
            method: 0x30,
            split_before: true,
            split_after: false,
            encrypted: false,
            is_symlink: false,
        }],
        false,
        false,
    );
    fs::write(acq_dir.join("dune.rar"), vol_rar).unwrap();
    fs::write(acq_dir.join("dune.r00"), vol_r00).unwrap();
}

#[tokio::test]
async fn local_fileops_auto_unpacks_rar_and_r00_for_placement_discovery() {
    let root = tempdir().unwrap();
    let (downloads, movies, series) = (
        root.path().join("downloads"),
        root.path().join("movies"),
        root.path().join("series"),
    );
    fs::create_dir_all(&movies).unwrap();
    fs::create_dir_all(&series).unwrap();

    // Active sibling folder with `.part` must not be unpacked while still downloading:
    let active_dir = downloads.join("acq_in_progress");
    fs::create_dir_all(&active_dir).unwrap();
    fs::write(active_dir.join("other.rar.part"), b"partial").unwrap();
    fs::write(
        active_dir.join("other.rar"),
        build_rar5_volume(
            &[RarTestEntry::stored("Other.mkv", b"data", 0)],
            false,
            false,
        ),
    )
    .unwrap();

    let acq_dir = downloads.join("acq_scene");
    let video_bytes = b"\x1A\x45\xDF\xA3real-unpacked-scene-movie-payload";
    write_split_rar4_scene_release(&acq_dir, video_bytes);

    let placement = build_placement(&downloads, &movies, &series);
    let step: &dyn PlacementStep = &placement;
    let acq = torrent_movie_acquisition("acq_scene", "Dune", 2024);
    let done = Downloaded {
        folder: acq_dir.to_string_lossy().into_owned(),
    };

    let outcome = step.place(&acq, &done).await.unwrap();
    assert!(outcome.import_needed);
    let expected_lib_path: PathBuf = movies.join("Dune (2024)/Dune (2024).mkv");
    assert_eq!(fs::read(&expected_lib_path).unwrap(), video_bytes);
    assert!(acq_dir.join("dune.rar").is_file());
    assert!(acq_dir.join("dune.r00").is_file());
    assert!(!active_dir.join(UNPACKED_DIR_NAME).exists());

    // Direct `LocalFileOps::list_files` omits internal `.complete` marker:
    let listed = LocalFileOps::default().list_files(&acq_dir).await.unwrap();
    assert!(listed
        .iter()
        .all(|(p, _)| !p.ends_with(COMPLETE_MARKER_NAME)));
}
