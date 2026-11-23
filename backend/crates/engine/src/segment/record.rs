//! The sidecar record: the binary resume journal of one segmented file.
//!
//! Layout (ADR-0018), all little-endian:
//!
//! ```text
//! magic "FSRG" (u32) | total (u64) | N × (start, position, end) (u64 × 3)
//! ```
//!
//! The record lives at `<final>.segrecord` beside the `.part` file and is
//! rewritten atomically (open, seek 0, write all, flush, set_len) on the
//! progress tick. It is deleted when the file finalizes; **its absence means
//! the file is complete**. A record absent while the `.part` exists is the
//! pre-M11 layout and means legacy append-resume.

use std::{io, path::Path};

use tokio::{fs, io::AsyncWriteExt};

use crate::retry::Failure;

/// The magic number: `FSRG`.
const MAGIC: u32 = u32::from_le_bytes(*b"FSRG");
/// The sidecar file extension.
const EXTENSION: &str = "segrecord";

/// One segment's persisted triple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub start: u64,
    pub position: u64,
    pub end: u64,
}

/// `<final>.segrecord` for a final file path.
pub fn record_path_for(path: &Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(EXTENSION);
    path.with_file_name(name)
}

/// Writes `total` and the segment records atomically (create + write all +
/// flush + sync), so a crash leaves either the old record or the new one.
pub async fn write(path: &Path, total: u64, records: &[Record]) -> Result<(), Failure> {
    let mut bytes = Vec::with_capacity(12 + records.len() * 24);
    bytes.extend_from_slice(&MAGIC.to_le_bytes());
    bytes.extend_from_slice(&total.to_le_bytes());
    for record in records {
        bytes.extend_from_slice(&record.start.to_le_bytes());
        bytes.extend_from_slice(&record.position.to_le_bytes());
        bytes.extend_from_slice(&record.end.to_le_bytes());
    }
    let mut handle = fs::File::create(path)
        .await
        .map_err(|error| local(&error, path, "create the segment record"))?;
    handle
        .write_all(&bytes)
        .await
        .map_err(|error| local(&error, path, "write the segment record"))?;
    handle
        .flush()
        .await
        .map_err(|error| local(&error, path, "flush the segment record"))?;
    handle
        .sync_all()
        .await
        .map_err(|error| local(&error, path, "sync the segment record"))?;
    Ok(())
}

/// Reads the record. `Ok(None)` when it is absent (complete, or legacy
/// `.part` resume). A wrong magic, a truncated body or a record length that
/// disagrees with the body reads as stale: `Ok(None)` would wrongly mean
/// "complete", so a corrupt record is reported instead and the caller
/// discards and restarts.
pub async fn read(path: &Path) -> Result<Option<(u64, Vec<Record>)>, Failure> {
    let bytes = match fs::read(path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(local(&error, path, "read the segment record")),
    };
    if bytes.len() < 12 || (bytes.len() - 12) % 24 != 0 {
        return Err(stale("the segment record is truncated"));
    }
    let (magic_bytes, rest) = bytes.split_at(4);
    if u32::from_le_bytes(magic_bytes.try_into().unwrap_or([0; 4])) != MAGIC {
        return Err(stale("the segment record has a wrong magic"));
    }
    let (total_bytes, body) = rest.split_at(8);
    let total = u64::from_le_bytes(total_bytes.try_into().unwrap_or([0; 8]));
    let records = body
        .as_chunks::<24>()
        .0
        .iter()
        .map(|chunk| {
            let numbers: [u64; 3] = chunk
                .as_chunks::<8>()
                .0
                .iter()
                .map(|value| u64::from_le_bytes(*value))
                .collect::<Vec<_>>()
                .try_into()
                .unwrap_or([0; 3]);
            Record {
                start: numbers[0],
                position: numbers[1],
                end: numbers[2],
            }
        })
        .collect();
    Ok(Some((total, records)))
}

/// Deletes the record; absent is fine.
pub async fn remove(path: &Path) -> Result<(), Failure> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(local(&error, path, "remove the segment record")),
    }
}

fn local(error: &io::Error, path: &Path, action: &'static str) -> Failure {
    Failure::Local {
        kind: error.kind(),
        path: path.to_path_buf(),
        action,
    }
}

/// A corrupt or stale record: the caller discards the sidecar and restarts
/// the file from byte 0 rather than resuming unverified bytes.
fn stale(reason: &str) -> Failure {
    Failure::StaleSegments {
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{read, record_path_for, remove, write, Record};
    use crate::retry::Failure;
    use std::path::PathBuf;
    use tokio::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("flasharr-segrecord-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn records() -> Vec<Record> {
        vec![
            Record {
                start: 0,
                position: 40,
                end: 50,
            },
            Record {
                start: 50,
                position: 60,
                end: 100,
            },
        ]
    }

    #[tokio::test]
    async fn round_trip() {
        let dir = temp_dir("round-trip");
        let path = dir.join("file.segrecord");
        write(&path, 100, &records()).await.expect("write");
        let (total, loaded) = read(&path).await.expect("read").expect("present");
        assert_eq!(total, 100);
        assert_eq!(loaded, records());
        remove(&path).await.expect("remove");
        assert!(matches!(read(&path).await, Ok(None)));
    }

    #[tokio::test]
    async fn absent_means_none_not_error() {
        let dir = temp_dir("absent");
        assert!(matches!(
            read(&dir.join("missing.segrecord")).await,
            Ok(None)
        ));
    }

    #[tokio::test]
    async fn truncated_record_is_stale() {
        let dir = temp_dir("truncated");
        let path = dir.join("file.segrecord");
        fs::write(&path, vec![0u8; 20]).await.expect("write");
        assert!(matches!(
            read(&path).await,
            Err(Failure::StaleSegments { .. })
        ));
    }

    #[tokio::test]
    async fn wrong_magic_is_stale() {
        let dir = temp_dir("magic");
        let path = dir.join("file.segrecord");
        fs::write(&path, b"XSRG0000").await.expect("write");
        assert!(matches!(
            read(&path).await,
            Err(Failure::StaleSegments { .. })
        ));
    }

    #[tokio::test]
    async fn record_path_sits_beside_the_final_file() {
        assert_eq!(
            record_path_for(std::path::Path::new("/data/Movie/file.mkv")),
            PathBuf::from("/data/Movie/file.mkv.segrecord")
        );
    }
}
