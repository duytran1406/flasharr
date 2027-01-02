//! One engine job: the files of one acquisition and their byte counters.

use std::{
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
};

use flasharr_core::{
    domain::{
        ids::{AcquisitionId, ProviderId},
        media::Target,
    },
    ports::{ClientJob, DirectLink, JobPayload},
};

use crate::retry::Failure;

/// One file to fetch and where it goes.
#[derive(Debug)]
pub struct FileTarget {
    /// The current link; replaced when the resolver hands out a fresh one.
    pub link: Mutex<DirectLink>,
    /// The final path. Bytes go to [`FileTarget::part_path`] first.
    pub path: PathBuf,
    /// Bytes on disk for this file, including what an earlier run left.
    pub done: AtomicU64,
    /// True only after transfer completion and finalization, never from file length.
    pub ready: AtomicBool,
    /// The size, from the provider or the server; 0 while unknown.
    pub size: AtomicU64,
    /// The transfer-mode probe result, taken once per attempt run.
    probed: Mutex<Option<crate::segment::probe::Probe>>,
}

impl FileTarget {
    pub fn new(link: DirectLink, path: PathBuf) -> Self {
        Self {
            size: AtomicU64::new(link.size_bytes.unwrap_or(0)),
            link: Mutex::new(link),
            path,
            done: AtomicU64::new(0),
            ready: AtomicBool::new(false),
            probed: Mutex::new(None),
        }
    }

    /// The probe result, probing once when the link allows it. `Ok(None)`
    /// when the link is single-use: no request is spent on a probe.
    pub async fn probed_or(
        &self,
        ctx: &crate::transfer::Transfer<'_>,
    ) -> Result<Option<crate::segment::probe::Probe>, Failure> {
        let cached = self
            .probed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .copied();
        if let Some(probe) = cached {
            return Ok(Some(probe));
        }
        if !self.link().reusable {
            return Ok(None);
        }
        let current_link = self.link();
        let probe = crate::segment::probe::probe_with_headers(
            ctx.http,
            current_link.url.expose(),
            &current_link.headers,
            ctx.idle_timeout,
            ctx.cancel,
        )
        .await?;
        // The HTTP answer is the size authority over the provider's claim.
        if let Some(total) = probe.total.filter(|total| *total > 0) {
            self.size.store(total, Ordering::Relaxed);
        }
        *self
            .probed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(probe);
        Ok(Some(probe))
    }

    /// The file the bytes are written to until the transfer is complete.
    pub fn part_path(&self) -> PathBuf {
        part_path_for(&self.path)
    }

    /// The current link.
    pub fn link(&self) -> DirectLink {
        self.link
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Replaces the link after a refresh and clears any cached probe from the
    /// previous URL so the next attempt probes the new endpoint.
    pub fn set_link(&self, link: DirectLink) {
        *self
            .link
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = link;
        self.clear_probe();
    }

    /// Marks segmented `Range` mode unusable for the current link while
    /// keeping any known total size, so the next attempt falls back to the
    /// single stream without spending another probe request.
    pub fn disable_range(&self) {
        let mut guard = self
            .probed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let total = guard
            .and_then(|probe| probe.total)
            .or_else(|| Some(self.size.load(Ordering::Relaxed)).filter(|size| *size > 0));
        *guard = Some(crate::segment::probe::Probe {
            total,
            range_ok: false,
        });
    }

    /// Clears the cached transfer-mode probe so the next attempt probes the
    /// server again (for example after a remote size change).
    pub fn clear_probe(&self) {
        *self
            .probed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

/// `<path>.part`, next to the final file.
pub fn part_path_for(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// What an engine job is: built once at submit, shared by the runner and the
/// scheduler.
#[derive(Debug)]
pub struct Job {
    pub acquisition: AcquisitionId,
    pub resolver: Option<ProviderId>,
    /// The acquisition's folder: download root plus the job's folder.
    pub folder: PathBuf,
    pub files: Vec<Arc<FileTarget>>,
    /// What was asked for: links (HTTP) or a torrent (native BT).
    pub payload: JobPayload,
    /// Optional episode/season scope so native BT downloads only matching files.
    pub target: Option<Target>,
    /// Optional explicit torrent-relative file paths selected from a pack.
    pub selected_files: Vec<String>,
    /// Bytes on disk for a torrent job, sampled from rqbit's stats.
    pub bt_done: Arc<AtomicU64>,
    /// The torrent's total size, sampled from rqbit's stats.
    pub bt_total: Arc<AtomicU64>,
    /// Live chunk-level download speed in bytes/sec from rqbit's estimator.
    pub bt_speed: Arc<AtomicU64>,
}

impl Job {
    /// Builds the job, checking that every path stays inside `root`.
    pub fn from_client_job(job: &ClientJob, root: &Path) -> Result<Self, Failure> {
        let folder = root.join(relative_path(&job.folder, "folder")?);
        match &job.payload {
            payload @ JobPayload::Torrent(_) => Ok(Self {
                acquisition: job.acquisition.clone(),
                resolver: job.resolver.clone(),
                folder,
                // The torrent engine manages its own staging folder; the
                // engine has no per-file targets for it.
                files: Vec::new(),
                payload: payload.clone(),
                target: job.target,
                selected_files: job.selected_files.clone(),
                bt_done: Arc::new(AtomicU64::new(0)),
                bt_total: Arc::new(AtomicU64::new(0)),
                bt_speed: Arc::new(AtomicU64::new(0)),
            }),
            JobPayload::Links(links) => {
                if links.is_empty() {
                    return Err(Failure::InvalidPath("The job has no files.".to_owned()));
                }
                let mut files = Vec::with_capacity(links.len());
                for link in links {
                    let path = folder.join(relative_path(&link.file_name, "file name")?);
                    files.push(Arc::new(FileTarget::new(link.clone(), path)));
                }
                Ok(Self {
                    acquisition: job.acquisition.clone(),
                    resolver: job.resolver.clone(),
                    folder,
                    files,
                    payload: job.payload.clone(),
                    target: job.target,
                    selected_files: job.selected_files.clone(),
                    bt_done: Arc::new(AtomicU64::new(0)),
                    bt_total: Arc::new(AtomicU64::new(0)),
                    bt_speed: Arc::new(AtomicU64::new(0)),
                })
            }
        }
    }

    /// Bytes on disk over all files.
    pub fn done_bytes(&self) -> u64 {
        if matches!(self.payload, JobPayload::Torrent(_)) {
            return self.bt_done.load(Ordering::Relaxed);
        }
        self.files
            .iter()
            .map(|file| file.done.load(Ordering::Relaxed))
            .sum()
    }

    /// Total size when every file's size is known.
    pub fn total_bytes(&self) -> Option<u64> {
        if matches!(self.payload, JobPayload::Torrent(_)) {
            let total = self.bt_total.load(Ordering::Relaxed);
            return (total > 0).then_some(total);
        }
        self.files
            .iter()
            .map(|file| Some(file.size.load(Ordering::Relaxed)).filter(|size| *size > 0))
            .sum()
    }

    /// Live chunk-level download speed for native torrent jobs.
    pub fn bt_speed_bps(&self) -> Option<u64> {
        matches!(self.payload, JobPayload::Torrent(_))
            .then(|| self.bt_speed.load(Ordering::Relaxed))
    }

    /// Bytes still to fetch, for queue order; `None` when a size is unknown.
    pub fn remaining_bytes(&self) -> Option<u64> {
        self.total_bytes()
            .map(|total| total.saturating_sub(self.done_bytes()))
    }
}

/// A non-empty relative path with no `..`, no root and no prefix.
fn relative_path(value: &str, what: &str) -> Result<PathBuf, Failure> {
    let path = Path::new(value);
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Failure::InvalidPath(format!(
                    "The {what} \"{value}\" would leave the download folder."
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() && what == "file name" {
        return Err(Failure::InvalidPath("A file has no name.".to_owned()));
    }
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::locator::SensitiveUrl;

    use super::*;

    fn client_job(folder: &str, names: &[&str]) -> ClientJob {
        let links = names
            .iter()
            .map(|name| DirectLink {
                url: SensitiveUrl::new("http://host/f"),
                file_name: (*name).to_owned(),
                size_bytes: Some(10),
                expires_at: None,
                reusable: false,
                checksum: None,
                headers: Vec::new(),
                stream_kind: flasharr_core::ports::DirectLinkKind::File,
            })
            .collect();
        ClientJob {
            acquisition: AcquisitionId::new("a1").unwrap(),
            payload: JobPayload::Links(links),
            folder: folder.to_owned(),
            label: "flasharr".to_owned(),
            resolver: None,
            target: None,
            selected_files: Vec::new(),
        }
    }

    #[test]
    fn files_go_under_the_root_and_folder() {
        let job = Job::from_client_job(
            &client_job("Movie (2010)", &["sub/a.mkv"]),
            Path::new("/dl"),
        )
        .unwrap();
        assert_eq!(job.files[0].path, Path::new("/dl/Movie (2010)/sub/a.mkv"));
        assert_eq!(
            job.files[0].part_path(),
            Path::new("/dl/Movie (2010)/sub/a.mkv.part")
        );
        assert_eq!(job.total_bytes(), Some(10));
    }

    #[test]
    fn paths_that_leave_the_root_are_rejected() {
        for (folder, name) in [
            ("../etc", "a.mkv"),
            ("/etc", "a.mkv"),
            ("ok", "../../a.mkv"),
            ("ok", "/etc/passwd"),
            ("ok", ""),
        ] {
            let result = Job::from_client_job(&client_job(folder, &[name]), Path::new("/dl"));
            assert!(
                matches!(result, Err(Failure::InvalidPath(_))),
                "{folder} {name}"
            );
        }
    }

    #[test]
    fn an_unknown_size_makes_the_total_unknown() {
        let mut job = client_job("f", &["a", "b"]);
        if let JobPayload::Links(links) = &mut job.payload {
            links[1].size_bytes = None;
        }
        let job = Job::from_client_job(&job, Path::new("/dl")).unwrap();
        assert_eq!(job.total_bytes(), None);
        assert_eq!(job.remaining_bytes(), None);
    }
}
