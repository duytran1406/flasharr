//! Pure-Rust RAR v4 (`Rar!\x1A\x07\x00`) block parser & multi-volume stored (`0x30`) extractor.

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::{
    rar_stream::{seek_checked, RarFileChunk, RarMultiVolumeExtractor, RarUnpackCtx, RarVolumeIo},
    safety::crc32_ieee,
    volumes::RAR4_MAGIC,
    UnpackConfig, UnpackError, UnpackReport,
};

const RAR4_MAIN_HEAD: u8 = 0x73;
const RAR4_FILE_HEAD: u8 = 0x74;
const RAR4_SUB_HEAD: u8 = 0x7A;
const RAR4_ENDARC_HEAD: u8 = 0x7B;

const RAR4_LONG_BLOCK: u16 = 0x8000;
const RAR4_MHD_PASSWORD: u16 = 0x0080;

const RAR4_LHD_SPLIT_BEFORE: u16 = 0x0001;
const RAR4_LHD_SPLIT_AFTER: u16 = 0x0002;
const RAR4_LHD_PASSWORD: u16 = 0x0004;
const RAR4_LHD_WINDOW_MASK: u16 = 0x00E0;
const RAR4_LHD_DIRECTORY: u16 = 0x00E0;
const RAR4_LHD_LARGE: u16 = 0x0100;
const RAR4_LHD_UNICODE: u16 = 0x0200;

const RAR4_METHOD_STORE: u8 = 0x30;
const RAR4_HOST_UNIX: u8 = 3;

pub(super) fn extract_rar4_volumes(
    volumes: &[PathBuf],
    unpacked_dir: &Path,
    config: &UnpackConfig,
    report: &mut UnpackReport,
) -> Result<(), UnpackError> {
    let mut extractor = RarMultiVolumeExtractor::new();
    let mut ctx = RarUnpackCtx {
        unpacked_dir,
        config,
        report,
    };
    for vol_path in volumes {
        extract_one_rar4_volume(vol_path, &mut extractor, &mut ctx)?;
        ctx.report.archives_processed.push(vol_path.clone());
    }
    if let Some(last_vol) = volumes.last() {
        extractor.finish_volume_set(last_vol)?;
    }
    Ok(())
}

fn extract_one_rar4_volume(
    vol_path: &Path,
    extractor: &mut RarMultiVolumeExtractor,
    ctx: &mut RarUnpackCtx<'_>,
) -> Result<(), UnpackError> {
    let mut file = File::open(vol_path).map_err(|e| UnpackError::Io {
        path: vol_path.to_path_buf(),
        message: e.to_string(),
    })?;
    let vol_len = file
        .metadata()
        .map_err(|e| UnpackError::Io {
            path: vol_path.to_path_buf(),
            message: e.to_string(),
        })?
        .len();
    verify_rar4_signature(vol_path, &mut file)?;
    while let Some(hdr) = read_next_rar4_header(vol_path, &mut file)? {
        let head_type = hdr[2];
        let head_flags = u16::from_le_bytes([hdr[3], hdr[4]]);
        match head_type {
            RAR4_ENDARC_HEAD => break,
            RAR4_MAIN_HEAD => {
                if (head_flags & RAR4_MHD_PASSWORD) != 0 {
                    return Err(UnpackError::EncryptedArchive(format!(
                        "{}: encrypted RAR4 headers",
                        vol_path.display()
                    )));
                }
                let add = aux_payload_size(vol_path, head_type, head_flags, &hdr)?;
                seek_checked(&mut file, vol_path, vol_len, add)?;
            }
            RAR4_FILE_HEAD => {
                let chunk = parse_rar4_file_header(vol_path, head_flags, &hdr)?;
                let mut vol = RarVolumeIo {
                    path: vol_path,
                    file: &mut file,
                    len: vol_len,
                };
                extractor.process_chunk(&mut vol, chunk, ctx)?;
            }
            _ => {
                let add = aux_payload_size(vol_path, head_type, head_flags, &hdr)?;
                seek_checked(&mut file, vol_path, vol_len, add)?;
            }
        }
    }
    Ok(())
}

fn verify_rar4_signature(vol_path: &Path, file: &mut File) -> Result<(), UnpackError> {
    let mut sig = [0_u8; 7];
    file.read_exact(&mut sig)
        .map_err(|e| map_rar4_io(vol_path, e, "truncated RAR4 signature"))?;
    if &sig != RAR4_MAGIC {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: "volume lacks RAR v4 signature".to_owned(),
        });
    }
    Ok(())
}

fn read_next_rar4_header(vol_path: &Path, file: &mut File) -> Result<Option<Vec<u8>>, UnpackError> {
    let mut first = [0_u8; 1];
    let n = file.read(&mut first).map_err(|e| UnpackError::Io {
        path: vol_path.to_path_buf(),
        message: e.to_string(),
    })?;
    if n == 0 {
        return Ok(None);
    }
    let mut rest = [0_u8; 6];
    file.read_exact(&mut rest)
        .map_err(|e| map_rar4_io(vol_path, e, "truncated RAR4 block base header"))?;
    let mut base = [0_u8; 7];
    base[0] = first[0];
    base[1..].copy_from_slice(&rest);
    if base == [0_u8; 7] {
        return Ok(None);
    }
    let head_crc = u16::from_le_bytes([base[0], base[1]]);
    let head_type = base[2];
    let head_size = usize::from(u16::from_le_bytes([base[5], base[6]]));
    if head_size < 7 {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: format!("invalid RAR4 header size {head_size} (< 7)"),
        });
    }
    let mut hdr = vec![0_u8; head_size];
    hdr[..7].copy_from_slice(&base);
    file.read_exact(&mut hdr[7..])
        .map_err(|e| map_rar4_io(vol_path, e, "truncated RAR4 block body"))?;
    if (RAR4_MAIN_HEAD..=RAR4_ENDARC_HEAD).contains(&head_type) {
        let actual_crc = (crc32_ieee(&hdr[2..]) & 0xFFFF) as u16;
        if actual_crc != head_crc {
            return Err(UnpackError::CorruptArchive {
                archive: vol_path.to_path_buf(),
                reason: format!(
                    "RAR4 header CRC16 mismatch: expected {head_crc:#06x}, got {actual_crc:#06x}"
                ),
            });
        }
    }
    Ok(Some(hdr))
}

fn parse_rar4_file_header(
    vol_path: &Path,
    head_flags: u16,
    hdr: &[u8],
) -> Result<RarFileChunk, UnpackError> {
    if hdr.len() < 32 {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: format!("RAR4 file header too short ({} B < 32 B)", hdr.len()),
        });
    }
    if (head_flags & RAR4_LHD_PASSWORD) != 0 {
        return Err(UnpackError::EncryptedArchive(format!(
            "{}: password-protected RAR4 file entry",
            vol_path.display()
        )));
    }
    let is_dir = (head_flags & RAR4_LHD_WINDOW_MASK) == RAR4_LHD_DIRECTORY;
    let method = hdr[25];
    if !is_dir && method != RAR4_METHOD_STORE {
        return Err(UnpackError::CompressedRarUnsupported(format!(
            "{}: RAR4 method {method:#04x} (only method 0x30 store is supported)",
            vol_path.display()
        )));
    }
    let low_pack = u64::from(u32::from_le_bytes([hdr[7], hdr[8], hdr[9], hdr[10]]));
    let low_unp = u64::from(u32::from_le_bytes([hdr[11], hdr[12], hdr[13], hdr[14]]));
    let host_os = hdr[15];
    let file_crc = u32::from_le_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]);
    let name_size = usize::from(u16::from_le_bytes([hdr[26], hdr[27]]));
    let attr = u32::from_le_bytes([hdr[28], hdr[29], hdr[30], hdr[31]]);
    let (pack_size, unpacked_size, name_offset) =
        decode_rar4_sizes(vol_path, head_flags, hdr, low_pack, low_unp)?;
    let name_bytes = hdr
        .get(name_offset..name_offset.saturating_add(name_size))
        .ok_or_else(|| UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: "RAR4 filename extends past header boundary".to_owned(),
        })?;
    let raw_name = decode_rar4_name(head_flags, name_bytes);
    let split_before = (head_flags & RAR4_LHD_SPLIT_BEFORE) != 0;
    let split_after = (head_flags & RAR4_LHD_SPLIT_AFTER) != 0;
    Ok(RarFileChunk {
        raw_name,
        pack_size,
        unpacked_size,
        expected_crc32: (!split_after).then_some(file_crc),
        split_before,
        split_after,
        is_dir,
        is_symlink: host_os == RAR4_HOST_UNIX && (attr & 0o170_000) == 0o120_000,
    })
}

fn decode_rar4_sizes(
    vol_path: &Path,
    head_flags: u16,
    hdr: &[u8],
    low_pack: u64,
    low_unp: u64,
) -> Result<(u64, u64, usize), UnpackError> {
    if (head_flags & RAR4_LHD_LARGE) == 0 {
        return Ok((low_pack, low_unp, 32));
    }
    if hdr.len() < 40 {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: "RAR4 LHD_LARGE file header shorter than 40 bytes".to_owned(),
        });
    }
    let high_pack = u64::from(u32::from_le_bytes([hdr[32], hdr[33], hdr[34], hdr[35]]));
    let high_unp = u64::from(u32::from_le_bytes([hdr[36], hdr[37], hdr[38], hdr[39]]));
    Ok((low_pack | (high_pack << 32), low_unp | (high_unp << 32), 40))
}

fn decode_rar4_name(head_flags: u16, name_bytes: &[u8]) -> String {
    if (head_flags & RAR4_LHD_UNICODE) != 0 {
        if let Some(nul_pos) = name_bytes.iter().position(|&b| b == 0) {
            return String::from_utf8_lossy(&name_bytes[..nul_pos]).into_owned();
        }
    }
    String::from_utf8_lossy(name_bytes).into_owned()
}

fn aux_payload_size(
    vol_path: &Path,
    head_type: u8,
    head_flags: u16,
    hdr: &[u8],
) -> Result<u64, UnpackError> {
    if (head_flags & RAR4_LONG_BLOCK) == 0 && head_type != RAR4_SUB_HEAD {
        return Ok(0);
    }
    if hdr.len() < 11 {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: "RAR4 LONG_BLOCK header shorter than 11 bytes".to_owned(),
        });
    }
    let low = u64::from(u32::from_le_bytes([hdr[7], hdr[8], hdr[9], hdr[10]]));
    if head_type == RAR4_SUB_HEAD && (head_flags & RAR4_LHD_LARGE) != 0 && hdr.len() >= 36 {
        let high = u64::from(u32::from_le_bytes([hdr[32], hdr[33], hdr[34], hdr[35]]));
        return Ok(low | (high << 32));
    }
    Ok(low)
}

fn map_rar4_io(vol_path: &Path, err: io::Error, context: &str) -> UnpackError {
    if err.kind() == io::ErrorKind::UnexpectedEof {
        UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: format!("{context}: {err}"),
        }
    } else {
        UnpackError::Io {
            path: vol_path.to_path_buf(),
            message: err.to_string(),
        }
    }
}
