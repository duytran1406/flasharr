//! Path-traversal, malware, disguised-binary, and byte-quota guards for archive extraction.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

use super::{UnpackConfig, UnpackError, COMPLETE_MARKER_NAME, UNPACKED_DIR_NAME};

/// Media and subtitle extensions allowed to be extracted into `.unpacked/`.
const ALLOWED_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "ts", "m2ts", "mov", "m4v", "webm", "srt", "ass", "ssa", "vtt", "sub",
    "idx",
];

/// Executable / script / library extensions explicitly blocked as malware hazards.
const DANGEROUS_EXTENSIONS: &[&str] = &[
    "exe", "bat", "scr", "cmd", "ps1", "msi", "dll", "vbs", "com", "lnk", "hta", "pif", "wsf",
    "wsh", "jse", "jar", "sh",
];

/// Minimum extracted byte count before enforcing compression-ratio zip-bomb checks,
/// avoiding false positives on tiny text subtitle files.
const RATIO_GUARD_FLOOR_BYTES: u64 = 64 * 1024;
const STREAM_BUF_SIZE: usize = 64 * 1024;

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0_u32; 256];
    let mut i = 0_usize;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if (c & 1) != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// Pure-Rust IEEE 802.3 CRC32 incremental hasher used by RAR4 and RAR5 verification.
#[derive(Debug, Clone, Copy)]
pub(super) struct Crc32Hasher {
    state: u32,
}

impl Crc32Hasher {
    pub(super) const fn new() -> Self {
        Self { state: 0xFFFF_FFFF }
    }

    pub(super) fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.state;
        for &byte in bytes {
            let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
            crc = CRC32_TABLE[idx] ^ (crc >> 8);
        }
        self.state = crc;
    }

    pub(super) const fn finalize(self) -> u32 {
        !self.state
    }
}

pub(super) fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut hasher = Crc32Hasher::new();
    hasher.update(bytes);
    hasher.finalize()
}

/// Classification of an archive header entry before touching disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EntryDisposition {
    /// Safe media or subtitle path relative to `<download_dir>/.unpacked/`.
    Extract(PathBuf),
    /// Directory entry (nothing to extract).
    Directory,
    /// Blocked due to zip-slip (`..`, absolute path, drive prefix, null byte, or symlink).
    UnsafePath(String),
    /// Blocked due to dangerous executable/script extension.
    Dangerous(String),
    /// Benign non-media companion file (`.nfo`, `.jpg`, `.txt`, etc.) skipped cleanly.
    Ignored(String),
}

/// Validates and classifies an archive entry path across both Unix (`/`) and Windows (`\`)
/// separators, rejecting symlinks, traversal, drive roots, and executable extensions.
pub(super) fn classify_entry_path(raw_name: &str, is_symlink: bool) -> EntryDisposition {
    if is_symlink {
        return EntryDisposition::UnsafePath(raw_name.to_owned());
    }
    if raw_name.is_empty() || raw_name.contains('\0') {
        return EntryDisposition::UnsafePath(raw_name.to_owned());
    }
    if raw_name.starts_with('/') || raw_name.starts_with('\\') || has_windows_drive_prefix(raw_name)
    {
        return EntryDisposition::UnsafePath(raw_name.to_owned());
    }
    let is_trailing_dir = raw_name.ends_with('/') || raw_name.ends_with('\\');
    let clean = match sanitize_segments(raw_name) {
        Ok(path) => path,
        Err(()) => return EntryDisposition::UnsafePath(raw_name.to_owned()),
    };
    if clean.as_os_str().is_empty() || is_trailing_dir {
        return EntryDisposition::Directory;
    }
    classify_by_extension(raw_name, clean)
}

fn has_windows_drive_prefix(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn sanitize_segments(raw_name: &str) -> Result<PathBuf, ()> {
    let mut clean = PathBuf::new();
    for segment in raw_name.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".."
            || segment.eq_ignore_ascii_case(UNPACKED_DIR_NAME)
            || segment.eq_ignore_ascii_case(COMPLETE_MARKER_NAME)
            || segment.contains(':')
            || segment.chars().any(char::is_control)
        {
            return Err(());
        }
        let mut comps = Path::new(segment).components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(part)), None) => clean.push(part),
            _ => return Err(()),
        }
    }
    Ok(clean)
}

fn classify_by_extension(raw_name: &str, clean: PathBuf) -> EntryDisposition {
    let Some(ext) = clean.extension().and_then(|e| e.to_str()) else {
        return EntryDisposition::Ignored(raw_name.to_owned());
    };
    let lower = ext.to_ascii_lowercase();
    if DANGEROUS_EXTENSIONS.contains(&lower.as_str()) {
        EntryDisposition::Dangerous(raw_name.to_owned())
    } else if ALLOWED_EXTENSIONS.contains(&lower.as_str()) {
        EntryDisposition::Extract(clean)
    } else {
        EntryDisposition::Ignored(raw_name.to_owned())
    }
}

/// Detects Linux ELF (`\x7FELF`) or Windows PE (`MZ` + `PE\0\0`) binaries disguised
/// with a `.mkv` / `.mp4` / `.srt` media extension.
pub(super) fn has_disguised_executable_magic(header: &[u8]) -> bool {
    if header.starts_with(b"\x7FELF") {
        return true;
    }
    if header.starts_with(b"MZ") && header.len() >= 0x40 {
        let pe_offset =
            u32::from_le_bytes([header[0x3C], header[0x3D], header[0x3E], header[0x3F]]) as usize;
        if let Some(sig) = header.get(pe_offset..pe_offset.saturating_add(4)) {
            if sig == b"PE\0\0" {
                return true;
            }
        }
    }
    false
}

/// Running byte-quota and compression-ratio state across an archive unpack pass.
pub(super) struct StreamQuota<'a> {
    pub config: &'a UnpackConfig,
    pub total_extracted: &'a mut u64,
    pub compressed_hint: Option<u64>,
}

impl StreamQuota<'_> {
    pub(super) fn precheck_declared_sizes(
        &self,
        entry_name: &str,
        uncompressed_size: u64,
    ) -> Result<(), UnpackError> {
        if uncompressed_size > self.config.max_single_file_bytes {
            return Err(UnpackError::QuotaExceeded(format!(
                "entry '{entry_name}' declared size ({uncompressed_size} B) exceeds single-file cap ({} B)",
                self.config.max_single_file_bytes
            )));
        }
        if self.total_extracted.saturating_add(uncompressed_size)
            > self.config.max_total_extracted_bytes
        {
            return Err(UnpackError::QuotaExceeded(format!(
                "entry '{entry_name}' would exceed total extraction quota ({} B)",
                self.config.max_total_extracted_bytes
            )));
        }
        self.check_ratio(entry_name, uncompressed_size)
    }

    pub(super) fn record_chunk(
        &mut self,
        entry_name: &str,
        entry_written: u64,
        chunk_len: u64,
    ) -> Result<(), UnpackError> {
        if entry_written > self.config.max_single_file_bytes {
            return Err(UnpackError::QuotaExceeded(format!(
                "entry '{entry_name}' exceeded single-file byte quota ({} B)",
                self.config.max_single_file_bytes
            )));
        }
        *self.total_extracted = self.total_extracted.saturating_add(chunk_len);
        if *self.total_extracted > self.config.max_total_extracted_bytes {
            return Err(UnpackError::QuotaExceeded(format!(
                "archive exceeded max total extracted byte quota ({} B)",
                self.config.max_total_extracted_bytes
            )));
        }
        self.check_ratio(entry_name, entry_written)
    }

    fn check_ratio(&self, entry_name: &str, extracted: u64) -> Result<(), UnpackError> {
        let Some(compressed) = self.compressed_hint else {
            return Ok(());
        };
        if extracted < RATIO_GUARD_FLOOR_BYTES {
            return Ok(());
        }
        let max_allowed = compressed
            .max(1)
            .saturating_mul(self.config.max_compression_ratio);
        if extracted > max_allowed {
            return Err(UnpackError::QuotaExceeded(format!(
                "entry '{entry_name}' exceeded max compression ratio ({}:1)",
                self.config.max_compression_ratio
            )));
        }
        Ok(())
    }
}

pub(super) enum StreamCopyOutcome {
    Copied(u64),
    DisguisedExecutable(u64),
}

/// Symlink-safe RAII streaming writer for single-volume and multi-volume archive entries.
/// Uncommitted partial files are automatically unlinked on drop if extraction aborts.
pub(super) struct ActiveEntryWriter {
    pub entry_name: String,
    pub dest_path: PathBuf,
    file: Option<File>,
    crc: Crc32Hasher,
    entry_bytes: u64,
    checked_magic: bool,
    committed: bool,
}

impl Drop for ActiveEntryWriter {
    fn drop(&mut self) {
        self.file.take();
        if !self.committed {
            let _ = fs::remove_file(&self.dest_path);
        }
    }
}

impl ActiveEntryWriter {
    pub(super) fn create(
        unpacked_dir: &Path,
        rel_path: &Path,
        entry_name: String,
    ) -> Result<Self, UnpackError> {
        ensure_dir_no_symlink(unpacked_dir)?;
        let parent = ensure_rel_parents_no_symlink(unpacked_dir, rel_path)?;
        let file_name = rel_path
            .file_name()
            .ok_or_else(|| UnpackError::UnsafePath(entry_name.clone()))?;
        let (dest_path, file) = open_unique_exclusive(&parent, file_name)?;
        Ok(Self {
            entry_name,
            dest_path,
            file: Some(file),
            crc: Crc32Hasher::new(),
            entry_bytes: 0,
            checked_magic: false,
            committed: false,
        })
    }

    pub(super) fn write_stream<R: Read>(
        &mut self,
        archive_path: &Path,
        reader: &mut R,
        quota: &mut StreamQuota<'_>,
    ) -> Result<StreamCopyOutcome, UnpackError> {
        let mut buf = vec![0_u8; STREAM_BUF_SIZE];
        let mut copied_this_call = 0_u64;
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|err| map_read_error(archive_path, err))?;
            if n == 0 {
                return Ok(StreamCopyOutcome::Copied(copied_this_call));
            }
            copied_this_call = copied_this_call.saturating_add(n as u64);
            if !self.checked_magic {
                self.checked_magic = true;
                if has_disguised_executable_magic(&buf[..n]) {
                    return Ok(StreamCopyOutcome::DisguisedExecutable(copied_this_call));
                }
            }
            self.entry_bytes = self.entry_bytes.saturating_add(n as u64);
            quota.record_chunk(&self.entry_name, self.entry_bytes, n as u64)?;
            self.crc.update(&buf[..n]);
            if let Some(file) = self.file.as_mut() {
                file.write_all(&buf[..n]).map_err(|err| UnpackError::Io {
                    path: self.dest_path.clone(),
                    message: err.to_string(),
                })?;
            }
        }
    }

    pub(super) fn finish(mut self, expected_crc: Option<u32>) -> Result<PathBuf, UnpackError> {
        let actual_crc = self.crc.finalize();
        if let Some(expected) = expected_crc {
            if actual_crc != expected {
                return Err(UnpackError::CrcMismatch {
                    entry: self.entry_name.clone(),
                    expected,
                    actual: actual_crc,
                });
            }
        }
        if let Some(file) = self.file.as_mut() {
            file.flush().map_err(|err| UnpackError::Io {
                path: self.dest_path.clone(),
                message: err.to_string(),
            })?;
        }
        self.committed = true;
        Ok(self.dest_path.clone())
    }
}

fn map_read_error(archive_path: &Path, err: io::Error) -> UnpackError {
    match err.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => UnpackError::CorruptArchive {
            archive: archive_path.to_path_buf(),
            reason: err.to_string(),
        },
        _ => UnpackError::Io {
            path: archive_path.to_path_buf(),
            message: err.to_string(),
        },
    }
}

pub(super) fn ensure_dir_no_symlink(dir: &Path) -> Result<(), UnpackError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => Err(UnpackError::UnsafePath(format!(
            "refusing symlinked unpack directory {}",
            dir.display()
        ))),
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(UnpackError::UnsafePath(format!(
            "unpack target {} is not a directory",
            dir.display()
        ))),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|e| UnpackError::Io {
                path: dir.to_path_buf(),
                message: e.to_string(),
            })
        }
        Err(err) => Err(UnpackError::Io {
            path: dir.to_path_buf(),
            message: err.to_string(),
        }),
    }
}

fn ensure_rel_parents_no_symlink(
    unpacked_dir: &Path,
    rel_path: &Path,
) -> Result<PathBuf, UnpackError> {
    let mut cur = unpacked_dir.to_path_buf();
    if let Some(parent) = rel_path.parent() {
        for comp in parent.components() {
            let Component::Normal(part) = comp else {
                return Err(UnpackError::UnsafePath(rel_path.display().to_string()));
            };
            cur.push(part);
            ensure_dir_no_symlink(&cur)?;
        }
    }
    Ok(cur)
}

fn open_unique_exclusive(
    parent: &Path,
    file_name: &std::ffi::OsStr,
) -> Result<(PathBuf, File), UnpackError> {
    let base = Path::new(file_name);
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("extracted");
    let ext = base.extension().and_then(|e| e.to_str()).unwrap_or("");
    for attempt in 0..128_u32 {
        let candidate = if attempt == 0 {
            parent.join(file_name)
        } else if ext.is_empty() {
            parent.join(format!("{stem}_{attempt}"))
        } else {
            parent.join(format!("{stem}_{attempt}.{ext}"))
        };
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(UnpackError::Io {
                    path: candidate,
                    message: err.to_string(),
                })
            }
        }
    }
    Err(UnpackError::Io {
        path: parent.join(file_name),
        message: "too many colliding filenames in .unpacked directory".to_owned(),
    })
}
