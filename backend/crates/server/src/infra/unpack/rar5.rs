//! Pure-Rust RAR v5 (`Rar!\x1A\x07\x01\x00`) LEB128 `vint` block parser & stored (`method == 0`) extractor.

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::{
    rar_stream::{seek_checked, RarFileChunk, RarMultiVolumeExtractor, RarUnpackCtx, RarVolumeIo},
    safety::Crc32Hasher,
    volumes::RAR5_MAGIC,
    UnpackConfig, UnpackError, UnpackReport,
};

const RAR5_MAX_HEADER_BYTES: u64 = 2 * 1024 * 1024;

const RAR5_HEAD_FILE: u64 = 2;
const RAR5_HEAD_CRYPT: u64 = 4;
const RAR5_HEAD_ENDARC: u64 = 5;

const RAR5_HFL_EXTRA: u64 = 0x0001;
const RAR5_HFL_DATA: u64 = 0x0002;
const RAR5_HFL_SPLIT_BEFORE: u64 = 0x0008;
const RAR5_HFL_SPLIT_AFTER: u64 = 0x0010;

const RAR5_FHFL_DIRECTORY: u64 = 0x0001;
const RAR5_FHFL_UTIME: u64 = 0x0002;
const RAR5_FHFL_CRC32: u64 = 0x0004;

const RAR5_EXTRA_FILE_CRYPT: u64 = 0x01;
const RAR5_EXTRA_FS_REDIR: u64 = 0x05;
const RAR5_HOST_UNIX: u64 = 1;

pub(super) fn extract_rar5_volumes(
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
        extract_one_rar5_volume(vol_path, &mut extractor, &mut ctx)?;
        ctx.report.archives_processed.push(vol_path.clone());
    }
    if let Some(last_vol) = volumes.last() {
        extractor.finish_volume_set(last_vol)?;
    }
    Ok(())
}

fn extract_one_rar5_volume(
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
    verify_rar5_signature(vol_path, &mut file)?;
    while let Some(body) = read_next_rar5_block_header(vol_path, &mut file)? {
        let mut cur = ByteCursor::new(vol_path, &body);
        let head_type = cur.read_vint()?;
        let head_flags = cur.read_vint()?;
        let extra_size = if (head_flags & RAR5_HFL_EXTRA) != 0 {
            cur.read_vint()?
        } else {
            0
        };
        let data_size = if (head_flags & RAR5_HFL_DATA) != 0 {
            cur.read_vint()?
        } else {
            0
        };
        match head_type {
            RAR5_HEAD_CRYPT => {
                return Err(UnpackError::EncryptedArchive(format!(
                    "{}: RAR5 encrypted archive headers",
                    vol_path.display()
                )));
            }
            RAR5_HEAD_ENDARC => break,
            RAR5_HEAD_FILE => {
                let chunk = parse_rar5_file_header(
                    vol_path, &body, &mut cur, head_flags, extra_size, data_size,
                )?;
                let mut vol = RarVolumeIo {
                    path: vol_path,
                    file: &mut file,
                    len: vol_len,
                };
                extractor.process_chunk(&mut vol, chunk, ctx)?;
            }
            _ => seek_checked(&mut file, vol_path, vol_len, data_size)?,
        }
    }
    Ok(())
}

fn verify_rar5_signature(vol_path: &Path, file: &mut File) -> Result<(), UnpackError> {
    let mut sig = [0_u8; 8];
    file.read_exact(&mut sig)
        .map_err(|e| map_rar5_io(vol_path, e, "truncated RAR5 signature"))?;
    if &sig != RAR5_MAGIC {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: "volume lacks RAR v5 signature".to_owned(),
        });
    }
    Ok(())
}

fn read_next_rar5_block_header(
    vol_path: &Path,
    file: &mut File,
) -> Result<Option<Vec<u8>>, UnpackError> {
    let mut first = [0_u8; 1];
    let n = file.read(&mut first).map_err(|e| UnpackError::Io {
        path: vol_path.to_path_buf(),
        message: e.to_string(),
    })?;
    if n == 0 {
        return Ok(None);
    }
    let mut rest_crc = [0_u8; 3];
    file.read_exact(&mut rest_crc)
        .map_err(|e| map_rar5_io(vol_path, e, "truncated RAR5 block CRC32"))?;
    let head_crc32 = u32::from_le_bytes([first[0], rest_crc[0], rest_crc[1], rest_crc[2]]);
    let (header_size, raw_vint, raw_len) = read_stream_vint(vol_path, file)?;
    if head_crc32 == 0 && header_size == 0 {
        return Ok(None);
    }
    if header_size == 0 || header_size > RAR5_MAX_HEADER_BYTES {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: format!("invalid RAR5 header size ({header_size} B)"),
        });
    }
    let mut body = vec![0_u8; header_size as usize];
    file.read_exact(&mut body)
        .map_err(|e| map_rar5_io(vol_path, e, "truncated RAR5 header body"))?;
    let mut hasher = Crc32Hasher::new();
    hasher.update(&raw_vint[..raw_len]);
    hasher.update(&body);
    let actual_crc = hasher.finalize();
    if actual_crc != head_crc32 {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: format!(
                "RAR5 header CRC32 mismatch: expected {head_crc32:#010x}, got {actual_crc:#010x}"
            ),
        });
    }
    Ok(Some(body))
}

fn read_stream_vint(
    vol_path: &Path,
    file: &mut File,
) -> Result<(u64, [u8; 10], usize), UnpackError> {
    let mut raw = [0_u8; 10];
    let mut value = 0_u64;
    for (idx, slot) in raw.iter_mut().enumerate() {
        let mut byte = [0_u8; 1];
        file.read_exact(&mut byte)
            .map_err(|e| map_rar5_io(vol_path, e, "truncated RAR5 header size vint"))?;
        *slot = byte[0];
        let bits = u64::from(byte[0] & 0x7F);
        if idx == 9 && byte[0] > 1 {
            return Err(UnpackError::CorruptArchive {
                archive: vol_path.to_path_buf(),
                reason: "RAR5 vint overflow (> 64 bits)".to_owned(),
            });
        }
        value |= bits << (idx * 7);
        if (byte[0] & 0x80) == 0 {
            return Ok((value, raw, idx + 1));
        }
    }
    Err(UnpackError::CorruptArchive {
        archive: vol_path.to_path_buf(),
        reason: "RAR5 vint exceeded 10 bytes".to_owned(),
    })
}

fn parse_rar5_file_header(
    vol_path: &Path,
    body: &[u8],
    cur: &mut ByteCursor<'_>,
    head_flags: u64,
    extra_size: u64,
    data_size: u64,
) -> Result<RarFileChunk, UnpackError> {
    let is_redir = inspect_rar5_extra_area(vol_path, body, extra_size)?;
    let file_flags = cur.read_vint()?;
    let unpacked_size = cur.read_vint()?;
    let attributes = cur.read_vint()?;
    if (file_flags & RAR5_FHFL_UTIME) != 0 {
        let _mtime = cur.read_u32_le()?;
    }
    let data_crc = if (file_flags & RAR5_FHFL_CRC32) != 0 {
        Some(cur.read_u32_le()?)
    } else {
        None
    };
    let comp_info = cur.read_vint()?;
    let host_os = cur.read_vint()?;
    let name_len = cur.read_vint()?;
    let name_bytes = cur.read_bytes(name_len)?;
    let is_dir = (file_flags & RAR5_FHFL_DIRECTORY) != 0;
    let method = ((comp_info >> 7) & 0x07) as u8;
    if !is_dir && method != 0 {
        return Err(UnpackError::CompressedRarUnsupported(format!(
            "{}: RAR5 compression method {method} (only method 0 store is supported)",
            vol_path.display()
        )));
    }
    let split_before = (head_flags & RAR5_HFL_SPLIT_BEFORE) != 0;
    let split_after = (head_flags & RAR5_HFL_SPLIT_AFTER) != 0;
    let unix_symlink = host_os == RAR5_HOST_UNIX && (attributes & 0o170_000) == 0o120_000;
    Ok(RarFileChunk {
        raw_name: String::from_utf8_lossy(name_bytes).into_owned(),
        pack_size: data_size,
        unpacked_size,
        expected_crc32: (!split_after).then_some(data_crc).flatten(),
        split_before,
        split_after,
        is_dir,
        is_symlink: is_redir || unix_symlink,
    })
}

fn inspect_rar5_extra_area(
    vol_path: &Path,
    body: &[u8],
    extra_size: u64,
) -> Result<bool, UnpackError> {
    if extra_size == 0 {
        return Ok(false);
    }
    let extra_len = usize::try_from(extra_size).map_err(|_| UnpackError::CorruptArchive {
        archive: vol_path.to_path_buf(),
        reason: "RAR5 extra area size overflow".to_owned(),
    })?;
    if extra_len > body.len() {
        return Err(UnpackError::CorruptArchive {
            archive: vol_path.to_path_buf(),
            reason: "RAR5 extra area exceeds header body".to_owned(),
        });
    }
    let extra = &body[body.len() - extra_len..];
    let mut cur = ByteCursor::new(vol_path, extra);
    let mut is_redir = false;
    while !cur.is_empty() {
        let rec_size = cur.read_vint()?;
        let rec_bytes = cur.read_bytes(rec_size)?;
        let mut rec_cur = ByteCursor::new(vol_path, rec_bytes);
        let rec_type = rec_cur.read_vint()?;
        if rec_type == RAR5_EXTRA_FILE_CRYPT {
            return Err(UnpackError::EncryptedArchive(format!(
                "{}: RAR5 file entry is encrypted",
                vol_path.display()
            )));
        }
        if rec_type == RAR5_EXTRA_FS_REDIR {
            is_redir = true;
        }
    }
    Ok(is_redir)
}

struct ByteCursor<'a> {
    archive: &'a Path,
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteCursor<'a> {
    fn new(archive: &'a Path, buf: &'a [u8]) -> Self {
        Self {
            archive,
            buf,
            pos: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn read_vint(&mut self) -> Result<u64, UnpackError> {
        let mut value = 0_u64;
        for idx in 0..10_usize {
            let byte = *self
                .buf
                .get(self.pos)
                .ok_or_else(|| self.err("unexpected end of RAR5 header vint"))?;
            self.pos += 1;
            if idx == 9 && byte > 1 {
                return Err(self.err("RAR5 header vint overflow (> 64 bits)"));
            }
            value |= u64::from(byte & 0x7F) << (idx * 7);
            if (byte & 0x80) == 0 {
                return Ok(value);
            }
        }
        Err(self.err("RAR5 header vint exceeded 10 bytes"))
    }

    fn read_u32_le(&mut self) -> Result<u32, UnpackError> {
        let slice = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    fn read_bytes(&mut self, len: u64) -> Result<&'a [u8], UnpackError> {
        let n = usize::try_from(len).map_err(|_| self.err("RAR5 field length overflow"))?;
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| self.err("RAR5 cursor offset overflow"))?;
        let slice = self
            .buf
            .get(self.pos..end)
            .ok_or_else(|| self.err("RAR5 field extends past header end"))?;
        self.pos = end;
        Ok(slice)
    }

    fn err(&self, reason: &str) -> UnpackError {
        UnpackError::CorruptArchive {
            archive: self.archive.to_path_buf(),
            reason: reason.to_owned(),
        }
    }
}

fn map_rar5_io(vol_path: &Path, err: io::Error, context: &str) -> UnpackError {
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
