//! Shared multi-volume stored-stream (`method == 0` / `0x30`) concatenator for RAR4 & RAR5.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use super::{
    safety::{
        classify_entry_path, ActiveEntryWriter, EntryDisposition, StreamCopyOutcome, StreamQuota,
    },
    UnpackConfig, UnpackError, UnpackReport,
};

/// Normalized file-block descriptor emitted by either the RAR4 or RAR5 header parser.
pub(super) struct RarFileChunk {
    pub raw_name: String,
    pub pack_size: u64,
    pub unpacked_size: u64,
    /// Full-file IEEE CRC32 (present on single-volume files and final split chunks).
    pub expected_crc32: Option<u32>,
    pub split_before: bool,
    pub split_after: bool,
    pub is_dir: bool,
    pub is_symlink: bool,
}

/// Borrowed handle to the open volume file currently being read.
pub(super) struct RarVolumeIo<'a> {
    pub path: &'a Path,
    pub file: &'a mut File,
    pub len: u64,
}

/// Shared extraction context passed across volume blocks.
pub(super) struct RarUnpackCtx<'a> {
    pub unpacked_dir: &'a Path,
    pub config: &'a UnpackConfig,
    pub report: &'a mut UnpackReport,
}

enum SplitMode {
    None,
    Skipping { name: String },
    Extracting(ActiveEntryWriter),
}

/// Tracks open split-file state across consecutive `.rar`/`.r00` or `.part01.rar`/`.part02.rar` volumes.
pub(super) struct RarMultiVolumeExtractor {
    mode: SplitMode,
    entries_seen: usize,
}

impl RarMultiVolumeExtractor {
    pub(super) fn new() -> Self {
        Self {
            mode: SplitMode::None,
            entries_seen: 0,
        }
    }

    pub(super) fn process_chunk(
        &mut self,
        vol: &mut RarVolumeIo<'_>,
        chunk: RarFileChunk,
        ctx: &mut RarUnpackCtx<'_>,
    ) -> Result<(), UnpackError> {
        if chunk.is_dir {
            return seek_checked(vol.file, vol.path, vol.len, chunk.pack_size);
        }
        if chunk.split_before {
            return self.continue_split_chunk(vol, chunk, ctx);
        }
        if !matches!(self.mode, SplitMode::None) {
            self.mode = SplitMode::None;
            return Err(UnpackError::CorruptArchive {
                archive: vol.path.to_path_buf(),
                reason: "previous volume declared split_after without continuation chunk"
                    .to_owned(),
            });
        }
        self.entries_seen = self.entries_seen.saturating_add(1);
        if self.entries_seen > ctx.config.max_entries {
            return Err(UnpackError::QuotaExceeded(format!(
                "RAR archive exceeded max_entries ({})",
                ctx.config.max_entries
            )));
        }
        self.start_new_chunk(vol, chunk, ctx)
    }

    fn continue_split_chunk(
        &mut self,
        vol: &mut RarVolumeIo<'_>,
        chunk: RarFileChunk,
        ctx: &mut RarUnpackCtx<'_>,
    ) -> Result<(), UnpackError> {
        let prev = std::mem::replace(&mut self.mode, SplitMode::None);
        match prev {
            SplitMode::None => Err(UnpackError::MissingVolume(vol.path.to_path_buf())),
            SplitMode::Skipping { name } => {
                if name != chunk.raw_name {
                    return Err(UnpackError::CorruptArchive {
                        archive: vol.path.to_path_buf(),
                        reason: format!(
                            "split continuation name mismatch: expected '{name}', got '{}'",
                            chunk.raw_name
                        ),
                    });
                }
                seek_checked(vol.file, vol.path, vol.len, chunk.pack_size)?;
                if chunk.split_after {
                    self.mode = SplitMode::Skipping { name };
                }
                Ok(())
            }
            SplitMode::Extracting(mut writer) => {
                if writer.entry_name != chunk.raw_name {
                    return Err(UnpackError::CorruptArchive {
                        archive: vol.path.to_path_buf(),
                        reason: format!(
                            "split continuation name mismatch: expected '{}', got '{}'",
                            writer.entry_name, chunk.raw_name
                        ),
                    });
                }
                self.pump_into_writer(vol, &chunk, &mut writer, ctx)?;
                self.finalize_or_keep(writer, &chunk, ctx.report)
            }
        }
    }

    fn start_new_chunk(
        &mut self,
        vol: &mut RarVolumeIo<'_>,
        chunk: RarFileChunk,
        ctx: &mut RarUnpackCtx<'_>,
    ) -> Result<(), UnpackError> {
        let rel_path = match classify_entry_path(&chunk.raw_name, chunk.is_symlink) {
            EntryDisposition::Directory => {
                return seek_checked(vol.file, vol.path, vol.len, chunk.pack_size);
            }
            EntryDisposition::UnsafePath(raw) => {
                ctx.report.rejected_unsafe_paths.push(raw);
                return self.skip_current(vol, chunk);
            }
            EntryDisposition::Dangerous(raw) => {
                ctx.report.rejected_dangerous_entries.push(raw);
                return self.skip_current(vol, chunk);
            }
            EntryDisposition::Ignored(raw) => {
                ctx.report.ignored_entries.push(raw);
                return self.skip_current(vol, chunk);
            }
            EntryDisposition::Extract(rel_path) => rel_path,
        };
        let quota = StreamQuota {
            config: ctx.config,
            total_extracted: &mut ctx.report.bytes_extracted,
            compressed_hint: None,
        };
        quota.precheck_declared_sizes(&chunk.raw_name, chunk.unpacked_size)?;
        let mut writer =
            ActiveEntryWriter::create(ctx.unpacked_dir, &rel_path, chunk.raw_name.clone())?;
        if self.pump_into_writer(vol, &chunk, &mut writer, ctx)? {
            self.finalize_or_keep(writer, &chunk, ctx.report)
        } else {
            Ok(())
        }
    }

    fn skip_current(
        &mut self,
        vol: &mut RarVolumeIo<'_>,
        chunk: RarFileChunk,
    ) -> Result<(), UnpackError> {
        seek_checked(vol.file, vol.path, vol.len, chunk.pack_size)?;
        if chunk.split_after {
            self.mode = SplitMode::Skipping {
                name: chunk.raw_name,
            };
        }
        Ok(())
    }

    fn pump_into_writer(
        &mut self,
        vol: &mut RarVolumeIo<'_>,
        chunk: &RarFileChunk,
        writer: &mut ActiveEntryWriter,
        ctx: &mut RarUnpackCtx<'_>,
    ) -> Result<bool, UnpackError> {
        let mut quota = StreamQuota {
            config: ctx.config,
            total_extracted: &mut ctx.report.bytes_extracted,
            compressed_hint: None,
        };
        let mut limited = (&mut *vol.file).take(chunk.pack_size);
        let outcome = writer.write_stream(vol.path, &mut limited, &mut quota)?;
        match outcome {
            StreamCopyOutcome::Copied(copied) => {
                if copied != chunk.pack_size {
                    return Err(UnpackError::CorruptArchive {
                        archive: vol.path.to_path_buf(),
                        reason: format!(
                            "truncated RAR payload for '{}': expected {} B, read {} B",
                            chunk.raw_name, chunk.pack_size, copied
                        ),
                    });
                }
                Ok(true)
            }
            StreamCopyOutcome::DisguisedExecutable(read_so_far) => {
                let remaining = chunk.pack_size.saturating_sub(read_so_far);
                seek_checked(vol.file, vol.path, vol.len, remaining)?;
                ctx.report
                    .rejected_dangerous_entries
                    .push(chunk.raw_name.clone());
                if chunk.split_after {
                    self.mode = SplitMode::Skipping {
                        name: chunk.raw_name.clone(),
                    };
                }
                Ok(false)
            }
        }
    }

    fn finalize_or_keep(
        &mut self,
        writer: ActiveEntryWriter,
        chunk: &RarFileChunk,
        report: &mut UnpackReport,
    ) -> Result<(), UnpackError> {
        if chunk.split_after {
            self.mode = SplitMode::Extracting(writer);
            Ok(())
        } else {
            let dest = writer.finish(chunk.expected_crc32)?;
            report.extracted_files.push(dest);
            Ok(())
        }
    }

    pub(super) fn finish_volume_set(&mut self, last_vol: &Path) -> Result<(), UnpackError> {
        let prev = std::mem::replace(&mut self.mode, SplitMode::None);
        match prev {
            SplitMode::None => Ok(()),
            SplitMode::Skipping { .. } | SplitMode::Extracting(_) => {
                Err(UnpackError::MissingVolume(last_vol.to_path_buf()))
            }
        }
    }
}

pub(super) fn seek_checked(
    file: &mut File,
    archive_path: &Path,
    file_len: u64,
    distance: u64,
) -> Result<(), UnpackError> {
    if distance == 0 {
        return Ok(());
    }
    let cur = file.stream_position().map_err(|e| UnpackError::Io {
        path: archive_path.to_path_buf(),
        message: e.to_string(),
    })?;
    let target = cur
        .checked_add(distance)
        .ok_or_else(|| UnpackError::CorruptArchive {
            archive: archive_path.to_path_buf(),
            reason: "RAR block size overflowed u64 file offset".to_owned(),
        })?;
    if target > file_len {
        return Err(UnpackError::CorruptArchive {
            archive: archive_path.to_path_buf(),
            reason: format!(
                "RAR block payload ({distance} B at offset {cur}) exceeds volume length ({file_len} B)"
            ),
        });
    }
    file.seek(SeekFrom::Start(target))
        .map_err(|e| UnpackError::Io {
            path: archive_path.to_path_buf(),
            message: e.to_string(),
        })?;
    Ok(())
}
