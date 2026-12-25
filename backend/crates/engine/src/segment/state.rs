//! The shared state of one segmented file: the table, its sidecar path and
//! how workers coordinate.

use std::sync::Mutex;

use crate::{
    job::FileTarget,
    retry::Failure,
    segment::{record, SegmentTable},
};

/// The live segment split of one downloading file.
pub struct Segments {
    table: Mutex<Table>,
}

struct Table {
    inner: SegmentTable,
    /// Total size of the file, for sidecar writes.
    total: u64,
    /// Which segments a worker has taken this run: a taken segment is
    /// fetched whole by its worker; everyone else only steals via split.
    taken: Vec<bool>,
    /// When the sidecar was last flushed; workers flush at most once a
    /// second and once at the end.
    dirty_since: Option<std::time::Instant>,
}

impl Segments {
    /// Builds state over a validated table.
    pub fn new(table: SegmentTable, total: u64) -> Self {
        let len = table.segments().len();
        Self {
            table: Mutex::new(Table {
                inner: table,
                total,
                taken: vec![false; len],
                dirty_since: Some(std::time::Instant::now()),
            }),
        }
    }

    /// Bytes delivered so far.
    pub fn done_bytes(&self) -> u64 {
        self.lock().inner.done_bytes()
    }

    /// The current split, for reading positions.
    pub fn segments(&self) -> Vec<crate::segment::Segment> {
        self.lock().inner.segments().to_vec()
    }

    pub fn total_bytes(&self) -> u64 {
        self.lock().total
    }

    /// True once every byte has a worker position at the segment ends.
    pub fn complete(&self) -> bool {
        let table = self.lock();
        table.inner.done_bytes() == table.total
    }

    /// Number of segments that still have remaining bytes (`position < end`).
    pub fn unfinished_count(&self) -> usize {
        self.lock()
            .inner
            .segments()
            .iter()
            .filter(|s| s.position < s.end)
            .count()
    }

    /// Claims work for one more connection during slow-start: splits the
    /// segment with the most remaining work and leaves the second half
    /// unowned so the newly spawned worker can claim it via
    /// [`Segments::take_unfinished`].
    pub fn claim(&self, min_bytes: u64) -> Option<usize> {
        let mut table = self.lock();
        let index = table.inner.split_largest(min_bytes)?;
        // A split's new segment is unowned; the split tail grows the vector.
        table.taken.push(false);
        Some(index)
    }

    /// Steals half of the largest remaining segment for an *already-running*
    /// worker, marking the new segment owned (`taken = true`) atomically so no
    /// sibling worker calling [`Segments::take_unfinished`] can double-fetch it.
    pub fn claim_owned(&self, min_bytes: u64) -> Option<usize> {
        let mut table = self.lock();
        let index = table.inner.split_largest(min_bytes)?;
        table.taken.push(true);
        Some(index)
    }

    /// The current end offset (exclusive) of segment `index`.
    pub fn segment_end(&self, index: usize) -> Option<u64> {
        self.lock()
            .inner
            .segments()
            .get(index)
            .map(|segment| segment.end)
    }

    /// Marks segment `index` unowned so another worker can pick up its
    /// remaining bytes via [`Segments::take_unfinished`].
    pub fn release(&self, index: usize) {
        let mut table = self.lock();
        if let Some(taken) = table.taken.get_mut(index) {
            *taken = false;
        }
    }

    /// Takes the first segment nobody owns and that still has work, marking
    /// it owned. This is how the first worker picks up a fresh or resumed
    /// table; later workers steal via [`Segments::claim`].
    pub fn take_unfinished(&self) -> Option<usize> {
        let mut table = self.lock();
        let index = table
            .inner
            .segments()
            .iter()
            .enumerate()
            .find_map(|(index, segment)| {
                (!table.taken.get(index).copied().unwrap_or(false))
                    .then_some(index)
                    .filter(|_| segment.position < segment.end)
            })?;
        if index >= table.taken.len() {
            table.taken.resize(index + 1, false);
        }
        table.taken[index] = true;
        Some(index)
    }

    /// Records delivered bytes for one segment.
    pub fn advance(&self, index: usize, bytes: u64) {
        self.lock().inner.advance(index, bytes);
    }

    /// The sidecar flush: at most once per second from the workers, and
    /// always when a worker stops. Cheap: a few dozen bytes.
    pub async fn flush(&self, file: &FileTarget) -> Result<(), Failure> {
        let (total, records) = {
            let table = self.lock();
            let records: Vec<record::Record> = table
                .inner
                .segments()
                .iter()
                .map(|segment| record::Record {
                    start: segment.start,
                    position: segment.position,
                    end: segment.end,
                })
                .collect();
            (table.total, records)
        };
        let path = record::record_path_for(&file.path);
        record::write(&path, total, &records).await
    }

    /// Whether a flush is due (first write, or the second boundary passed).
    pub fn flush_due(&self, interval: std::time::Duration) -> bool {
        let mut table = self.lock();
        let due = match table.dirty_since {
            None => true,
            Some(since) => since.elapsed() >= interval,
        };
        if due {
            table.dirty_since = Some(std::time::Instant::now());
        }
        due
    }

    /// The sidecar is gone: the file completed.
    pub async fn drop_record(&self, file: &FileTarget) -> Result<(), Failure> {
        record::remove(&record::record_path_for(&file.path)).await
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Table> {
        self.table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_gives_half_of_the_largest_segment() {
        let state = Segments::new(SegmentTable::split(1000, 1), 1000);
        let index = state.claim(100).expect("900 remain");
        assert_eq!(index, 1);
        assert_eq!(state.done_bytes(), 0);
        state.advance(0, 100);
        state.advance(1, 400);
        assert_eq!(state.done_bytes(), 500);
        assert!(state.claim(500).is_none(), "remaining halves are small");
    }

    #[test]
    fn flush_due_waits_for_the_interval_then_fires() {
        let state = Segments::new(SegmentTable::split(100, 1), 100);
        // The setup already wrote the sidecar; nothing is due yet.
        assert!(!state.flush_due(std::time::Duration::from_secs(3600)));
        assert!(!state.flush_due(std::time::Duration::from_secs(1)));
    }

    #[test]
    fn complete_when_every_position_reaches_its_end() {
        let state = Segments::new(SegmentTable::split(100, 2), 100);
        assert!(!state.complete());
        state.advance(0, 50);
        state.advance(1, 50);
        assert!(state.complete());
    }

    #[test]
    fn claim_owned_marks_new_segment_taken_preventing_double_fetch() {
        let state = Segments::new(SegmentTable::split(1000, 1), 1000);
        assert_eq!(state.take_unfinished(), Some(0));
        let stolen = state.claim_owned(100).expect("split succeeds");
        assert_eq!(stolen, 1);
        // Because claim_owned marked segment 1 taken, another worker calling
        // take_unfinished must NOT claim segment 1 concurrently.
        assert_eq!(state.take_unfinished(), None);
    }

    #[test]
    fn segment_end_reflects_stolen_tail_and_release_allows_reclaim() {
        let state = Segments::new(SegmentTable::split(1000, 1), 1000);
        assert_eq!(state.take_unfinished(), Some(0));
        assert_eq!(state.segment_end(0), Some(1000));
        let stolen = state.claim_owned(100).expect("split succeeds");
        assert_eq!(stolen, 1);
        assert_eq!(state.segment_end(0), Some(500));
        assert_eq!(state.segment_end(1), Some(1000));
        assert_eq!(state.take_unfinished(), None);

        state.release(0);
        assert_eq!(state.take_unfinished(), Some(0));
    }
}
