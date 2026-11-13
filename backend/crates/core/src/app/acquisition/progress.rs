//! Progress held in memory between database writes.
//!
//! Clients report progress up to once a second per job. The supervisor keeps the
//! newest value here, publishes it on the event bus, and writes it to the store
//! on a timer and with every state change (`specs/acquisition.md` rules 49, 50).
//! The figure never goes backwards: bug B-RT-13.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use crate::domain::{event::Progress, ids::AcquisitionId};

#[derive(Debug, Clone, Copy)]
struct Entry {
    progress: Progress,
    /// True when the stored copy is older than this one.
    dirty: bool,
}

/// The newest progress of every acquisition that is moving bytes.
#[derive(Debug, Default)]
pub struct ProgressBuffer {
    entries: Mutex<HashMap<AcquisitionId, Entry>>,
}

impl ProgressBuffer {
    /// Records a report. Returns the progress to publish, or `None` when the
    /// report changes nothing. Bytes done never decrease; a total that was known
    /// stays known.
    pub fn observe(&self, id: &AcquisitionId, reported: Progress) -> Option<Progress> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let merged = match entries.get(id) {
            Some(entry) => Progress {
                done_bytes: reported.done_bytes.max(entry.progress.done_bytes),
                total_bytes: reported.total_bytes.or(entry.progress.total_bytes),
                bytes_per_sec: reported.bytes_per_sec,
            },
            None => reported,
        };
        if entries
            .get(id)
            .is_some_and(|entry| entry.progress == merged)
        {
            return None;
        }
        entries.insert(
            id.clone(),
            Entry {
                progress: merged,
                dirty: true,
            },
        );
        Some(merged)
    }

    /// The newest progress, to put into a state change that is being saved.
    pub fn latest(&self, id: &AcquisitionId) -> Option<Progress> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|entry| entry.progress)
    }

    /// Progress not yet written to the store; marks it as written.
    pub fn take_dirty(&self) -> Vec<(AcquisitionId, Progress)> {
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries
            .iter_mut()
            .filter(|(_, entry)| entry.dirty)
            .map(|(id, entry)| {
                entry.dirty = false;
                (id.clone(), entry.progress)
            })
            .collect()
    }

    /// Marks the newest progress as written, because a save carried it.
    pub fn mark_saved(&self, id: &AcquisitionId) {
        if let Some(entry) = self
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(id)
        {
            entry.dirty = false;
        }
    }

    /// Forgets an acquisition that finished, was removed, or starts over.
    pub fn forget(&self, id: &AcquisitionId) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> AcquisitionId {
        AcquisitionId::new("a1").unwrap()
    }

    fn progress(done: u64, total: Option<u64>, speed: u64) -> Progress {
        Progress {
            done_bytes: done,
            total_bytes: total,
            bytes_per_sec: speed,
        }
    }

    #[test]
    fn bytes_done_never_go_backwards_and_a_known_total_stays_known() {
        let buffer = ProgressBuffer::default();
        let first = buffer
            .observe(&id(), progress(500, Some(1_000), 50))
            .unwrap();
        assert_eq!(first.done_bytes, 500);
        let lower = buffer.observe(&id(), progress(300, None, 10)).unwrap();
        assert_eq!(lower.done_bytes, 500);
        assert_eq!(lower.total_bytes, Some(1_000));
        assert_eq!(lower.bytes_per_sec, 10);
        assert_eq!(buffer.latest(&id()).unwrap().done_bytes, 500);
    }

    #[test]
    fn an_identical_report_is_not_news() {
        let buffer = ProgressBuffer::default();
        assert!(buffer.observe(&id(), progress(1, None, 1)).is_some());
        assert!(buffer.observe(&id(), progress(1, None, 1)).is_none());
    }

    #[test]
    fn dirty_progress_is_taken_once_and_marked_saved_by_a_save() {
        let buffer = ProgressBuffer::default();
        buffer.observe(&id(), progress(10, None, 1));
        let taken = buffer.take_dirty();
        assert_eq!(taken.len(), 1);
        assert!(buffer.take_dirty().is_empty());
        buffer.observe(&id(), progress(20, None, 1));
        buffer.mark_saved(&id());
        assert!(buffer.take_dirty().is_empty());
        buffer.forget(&id());
        assert!(buffer.latest(&id()).is_none());
    }
}
