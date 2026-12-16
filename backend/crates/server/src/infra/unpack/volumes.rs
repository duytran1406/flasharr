//! Archive head detection and multi-volume RAR ordering (`.zip`, `.rar`, `.partNN.rar`, `.r00`..).

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use super::UnpackError;

pub(super) const RAR4_MAGIC: &[u8; 7] = b"Rar!\x1A\x07\x00";
pub(super) const RAR5_MAGIC: &[u8; 8] = b"Rar!\x1A\x07\x01\x00";

/// Supported archive container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Rar4,
    Rar5,
}

/// Detected archive head with its ordered volume sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveHead {
    pub head: PathBuf,
    pub kind: ArchiveKind,
    pub volumes: Vec<PathBuf>,
}

/// True when `dir` currently contains `.part` or `.segrecord` in-progress transfer files.
pub(super) fn dir_has_active_partial_files(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".part") || lower.ends_with(".segrecord") {
            return true;
        }
    }
    false
}

/// True when `ext` (without leading dot) is a classic RAR continuation extension (`r00`..`t99`).
pub(super) fn is_numbered_rar_extension(ext: &str) -> bool {
    classic_rar_volume_index(ext).is_some_and(|idx| idx >= 1)
}

fn classic_rar_volume_index(ext: &str) -> Option<u32> {
    if ext.eq_ignore_ascii_case("rar") {
        return Some(0);
    }
    let bytes = ext.as_bytes();
    if bytes.len() != 3 || !bytes[1].is_ascii_digit() || !bytes[2].is_ascii_digit() {
        return None;
    }
    let bank = match bytes[0].to_ascii_lowercase() {
        b'r' => 0_u32,
        b's' => 100_u32,
        b't' => 200_u32,
        _ => return None,
    };
    let num = u32::from(bytes[1] - b'0') * 10 + u32::from(bytes[2] - b'0');
    Some(1 + bank + num)
}

fn classic_rar_ext_for_index(idx: u32) -> String {
    if idx == 0 {
        return "rar".to_owned();
    }
    let zero_based = idx - 1;
    let letter = match zero_based / 100 {
        0 => 'r',
        1 => 's',
        _ => 't',
    };
    format!("{letter}{:02}", zero_based % 100)
}

struct PartRarGroup {
    orig_stem: String,
    width: usize,
    parts: Vec<(u32, PathBuf)>,
}

struct ClassicRarGroup {
    orig_stem: String,
    parts: Vec<(u32, PathBuf)>,
}

/// Discovers all archive sets directly inside `dir` (non-recursive; symlinks skipped).
pub(super) fn discover_archives_in_dir(dir: &Path) -> Result<Vec<ArchiveHead>, UnpackError> {
    let file_paths = regular_files_in_dir(dir)?;
    let mut zips = Vec::new();
    let mut part_groups: BTreeMap<String, PartRarGroup> = BTreeMap::new();
    let mut classic_groups: BTreeMap<String, ClassicRarGroup> = BTreeMap::new();

    for path in file_paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        classify_candidate_file(
            &path,
            name,
            &mut zips,
            &mut part_groups,
            &mut classic_groups,
        );
    }

    let mut heads = Vec::new();
    for zip_path in zips {
        heads.push(ArchiveHead {
            head: zip_path.clone(),
            kind: ArchiveKind::Zip,
            volumes: vec![zip_path],
        });
    }
    for (_, group) in part_groups {
        heads.push(build_part_rar_set(
            dir,
            &group.orig_stem,
            group.width,
            group.parts,
        )?);
    }
    for (_, group) in classic_groups {
        heads.push(build_classic_rar_set(dir, &group.orig_stem, group.parts)?);
    }
    heads.sort_by(|a, b| a.head.cmp(&b.head));
    Ok(heads)
}

fn regular_files_in_dir(dir: &Path) -> Result<Vec<PathBuf>, UnpackError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(UnpackError::Io {
                path: dir.to_path_buf(),
                message: err.to_string(),
            })
        }
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| UnpackError::Io {
                path: dir.to_path_buf(),
                message: e.to_string(),
            })?
            .path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_symlink() && meta.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn classify_candidate_file(
    path: &Path,
    name: &str,
    zips: &mut Vec<PathBuf>,
    part_groups: &mut BTreeMap<String, PartRarGroup>,
    classic_groups: &mut BTreeMap<String, ClassicRarGroup>,
) {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return;
    };
    if stem.is_empty() {
        return;
    }
    if ext.eq_ignore_ascii_case("zip") {
        zips.push(path.to_path_buf());
        return;
    }
    if ext.eq_ignore_ascii_case("rar") {
        if let Some((base_stem, width, part_num)) = parse_part_suffix(stem) {
            let key = base_stem.to_ascii_lowercase();
            let entry = part_groups.entry(key).or_insert_with(|| PartRarGroup {
                orig_stem: base_stem.to_owned(),
                width,
                parts: Vec::new(),
            });
            entry.parts.push((part_num, path.to_path_buf()));
            return;
        }
    }
    if let Some(vol_idx) = classic_rar_volume_index(ext) {
        let key = stem.to_ascii_lowercase();
        let entry = classic_groups
            .entry(key)
            .or_insert_with(|| ClassicRarGroup {
                orig_stem: stem.to_owned(),
                parts: Vec::new(),
            });
        entry.parts.push((vol_idx, path.to_path_buf()));
    }
}

fn parse_part_suffix(stem: &str) -> Option<(&str, usize, u32)> {
    let (base, suffix) = stem.rsplit_once('.')?;
    if base.is_empty() || suffix.len() < 5 {
        return None;
    }
    let (prefix, digits) = suffix.split_at(4);
    if !prefix.eq_ignore_ascii_case("part") || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num: u32 = digits.parse().ok()?;
    if num == 0 {
        return None;
    }
    Some((base, digits.len(), num))
}

fn build_part_rar_set(
    dir: &Path,
    orig_stem: &str,
    width: usize,
    mut parts: Vec<(u32, PathBuf)>,
) -> Result<ArchiveHead, UnpackError> {
    parts.sort_by_key(|(idx, _)| *idx);
    parts.dedup_by_key(|(idx, _)| *idx);
    for (pos, (num, _)) in parts.iter().enumerate() {
        let expected = (pos as u32) + 1;
        if *num != expected {
            let missing_name = format!("{orig_stem}.part{expected:0width$}.rar");
            return Err(UnpackError::MissingVolume(dir.join(missing_name)));
        }
    }
    let volumes: Vec<PathBuf> = parts.into_iter().map(|(_, p)| p).collect();
    let head = volumes
        .first()
        .cloned()
        .ok_or_else(|| UnpackError::MissingVolume(dir.join(format!("{orig_stem}.part01.rar"))))?;
    let kind = sniff_rar_magic(&head)?;
    Ok(ArchiveHead {
        head,
        kind,
        volumes,
    })
}

fn build_classic_rar_set(
    dir: &Path,
    orig_stem: &str,
    mut parts: Vec<(u32, PathBuf)>,
) -> Result<ArchiveHead, UnpackError> {
    parts.sort_by_key(|(idx, _)| *idx);
    parts.dedup_by_key(|(idx, _)| *idx);
    let Some(&(first_idx, _)) = parts.first() else {
        return Err(UnpackError::MissingVolume(
            dir.join(format!("{orig_stem}.rar")),
        ));
    };
    if first_idx > 1 {
        return Err(UnpackError::MissingVolume(
            dir.join(format!("{orig_stem}.rar")),
        ));
    }
    for (offset, (idx, _)) in parts.iter().enumerate() {
        let expected = first_idx + (offset as u32);
        if *idx != expected {
            let ext = classic_rar_ext_for_index(expected);
            return Err(UnpackError::MissingVolume(
                dir.join(format!("{orig_stem}.{ext}")),
            ));
        }
    }
    let volumes: Vec<PathBuf> = parts.into_iter().map(|(_, p)| p).collect();
    let head = volumes
        .first()
        .cloned()
        .ok_or_else(|| UnpackError::MissingVolume(dir.join(format!("{orig_stem}.rar"))))?;
    let kind = sniff_rar_magic(&head)?;
    Ok(ArchiveHead {
        head,
        kind,
        volumes,
    })
}

pub(super) fn sniff_rar_magic(path: &Path) -> Result<ArchiveKind, UnpackError> {
    let mut file = File::open(path).map_err(|e| UnpackError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    let mut sig = [0_u8; 8];
    let n = file.read(&mut sig).map_err(|e| UnpackError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    })?;
    if n >= 8 && &sig == RAR5_MAGIC {
        Ok(ArchiveKind::Rar5)
    } else if n >= 7 && &sig[..7] == RAR4_MAGIC {
        Ok(ArchiveKind::Rar4)
    } else {
        Err(UnpackError::CorruptArchive {
            archive: path.to_path_buf(),
            reason: "unrecognized RAR signature (expected RAR v4 or RAR v5 magic)".to_owned(),
        })
    }
}
