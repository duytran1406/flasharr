//! Segmented multi-connection transfers (M11).
//!
//! One file is split into segments that independent workers fetch with
//! `Range` requests, writing at absolute offsets into a pre-allocated
//! `.part` file. Crash-recovery state lives in a binary sidecar record
//! beside the `.part` ([`record`]), rewritten atomically on the progress
//! tick; the sidecar's absence means the file is complete.
//!
//! Segment and sidecar state are executor-owned recovery data: never domain
//! state, never the store (ADR-0018).

pub mod probe;
pub mod record;
pub mod state;
pub mod workers;

/// The transfer mode one attempt picked for a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Segments over a pre-allocated part with a sidecar record.
    Segmented,
    /// The legacy single stream, appending to a plain `.part`.
    Single,
}

/// One range of the file still to fetch or currently being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start: u64,
    /// The next byte this segment has not delivered.
    pub position: u64,
    /// One past the last byte of the segment (exclusive).
    pub end: u64,
}

impl Segment {
    /// The bytes this segment still has to deliver.
    pub fn remaining(&self) -> u64 {
        self.end - self.position
    }
}

/// The segment split of one file, guarded for the workers and the ticker.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SegmentTable {
    segments: Vec<Segment>,
}

impl SegmentTable {
    /// Splits `[0, total)` into `n` contiguous segments. `total == 0` or
    /// `n == 0` yields an empty table.
    pub fn split(total: u64, n: usize) -> Self {
        if total == 0 || n == 0 {
            return Self {
                segments: Vec::new(),
            };
        }
        let n = n.min(usize::try_from(total).unwrap_or(usize::MAX));
        let chunk = total / n as u64;
        let rest = total % n as u64;
        let mut segments = Vec::with_capacity(n);
        let mut start = 0;
        for index in 0..n {
            let extra = u64::from(index < rest as usize);
            let end = start + chunk + extra;
            segments.push(Segment {
                start,
                position: start,
                end,
            });
            start = end;
        }
        Self { segments }
    }

    /// Rebuilds a table from sidecar records, validating each segment
    /// (`start <= position <= end <= total`) and that they tile `[0, total)`
    /// with no gap or overlap. Any disagreement is a stale sidecar: the
    /// caller discards and restarts.
    pub fn restore(records: &[record::Record], total: u64) -> Option<Self> {
        let mut sorted = records.to_vec();
        sorted.sort_unstable_by_key(|r| (r.start, r.end));
        let mut segments = Vec::with_capacity(sorted.len());
        let mut cursor = 0;
        for entry in &sorted {
            let (start, position, end) = (entry.start, entry.position, entry.end);
            if start != cursor || start > position || position > end || end > total {
                return None;
            }
            segments.push(Segment {
                start,
                position,
                end,
            });
            cursor = end;
        }
        if cursor != total {
            return None;
        }
        Some(Self { segments })
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Bytes delivered so far.
    pub fn done_bytes(&self) -> u64 {
        self.segments.iter().map(|s| s.position - s.start).sum()
    }

    /// Advances one segment's position after a completed write.
    pub fn advance(&mut self, index: usize, bytes: u64) {
        if let Some(segment) = self.segments.get_mut(index) {
            segment.position = (segment.position + bytes).min(segment.end);
        }
    }

    /// Splits the segment with the most remaining work, giving the second
    /// half to a new segment appended at the end. Returns the new segment's
    /// index, or `None` when nothing has at least `min_bytes` left.
    pub fn split_largest(&mut self, min_bytes: u64) -> Option<usize> {
        let (index, remaining) = self
            .segments
            .iter()
            .enumerate()
            .map(|(index, s)| (index, s.remaining()))
            .max_by_key(|&(_, remaining)| remaining)?;
        let segment = self.segments[index];
        let mid = segment.position + remaining / 2;
        if segment.end - mid < min_bytes {
            return None;
        }
        self.segments[index].end = mid;
        self.segments.push(Segment {
            start: mid,
            position: mid,
            end: segment.end,
        });
        Some(self.segments.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{record::Record, Segment, SegmentTable};

    #[test]
    fn split_tiles_the_file() {
        for total in [0u64, 1, 7, 1024, 9999] {
            for n in 1..=8usize {
                let table = SegmentTable::split(total, n);
                let segments = table.segments();
                assert!(segments.len() <= n.max(1));
                let mut cursor = 0;
                for segment in segments {
                    assert_eq!(segment.start, cursor);
                    assert_eq!(segment.position, segment.start);
                    assert!(segment.end > segment.start);
                    cursor = segment.end;
                }
                assert_eq!(cursor, total, "total {total}, n {n}");
            }
        }
    }

    #[test]
    fn done_bytes_tracks_advance() {
        let mut table = SegmentTable::split(100, 2);
        table.advance(0, 30);
        table.advance(1, 20);
        assert_eq!(table.done_bytes(), 50);
        // A worker cannot advance past its own segment's end.
        table.advance(0, 100);
        assert_eq!(table.done_bytes(), 70);
    }

    #[test]
    fn split_largest_steals_half() {
        let mut table = SegmentTable::split(1000, 1);
        table.advance(0, 100);
        let new_index = table.split_largest(100).expect("900 remain");
        let segments = table.segments();
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].end, 550);
        assert_eq!(
            segments[new_index],
            Segment {
                start: 550,
                position: 550,
                end: 1000
            }
        );
    }

    #[test]
    fn split_largest_respects_the_floor() {
        let mut table = SegmentTable::split(100, 1);
        assert_eq!(table.split_largest(512), None);
        table.advance(0, 90);
        assert_eq!(table.split_largest(512), None);
    }

    #[test]
    fn restore_accepts_a_valid_tiling() {
        let records = vec![
            Record {
                start: 0,
                position: 40,
                end: 50,
            },
            Record {
                start: 50,
                position: 50,
                end: 100,
            },
        ];
        let table = SegmentTable::restore(&records, 100).expect("valid");
        assert_eq!(table.done_bytes(), 40);
    }

    #[test]
    fn restore_rejects_gaps_overlaps_and_bad_positions() {
        // gap
        let bad = vec![
            Record {
                start: 0,
                position: 0,
                end: 40,
            },
            Record {
                start: 50,
                position: 50,
                end: 100,
            },
        ];
        assert_eq!(SegmentTable::restore(&bad, 100), None);
        // overlap
        let bad = vec![
            Record {
                start: 0,
                position: 0,
                end: 60,
            },
            Record {
                start: 50,
                position: 50,
                end: 100,
            },
        ];
        assert_eq!(SegmentTable::restore(&bad, 100), None);
        // position past end
        let bad = vec![Record {
            start: 0,
            position: 60,
            end: 50,
        }];
        assert_eq!(SegmentTable::restore(&bad, 100), None);
        // does not reach total
        let bad = vec![Record {
            start: 0,
            position: 0,
            end: 40,
        }];
        assert_eq!(SegmentTable::restore(&bad, 100), None);
        // end past total
        let bad = vec![Record {
            start: 0,
            position: 0,
            end: 120,
        }];
        assert_eq!(SegmentTable::restore(&bad, 100), None);
    }

    #[test]
    fn empty_table_means_complete_zero_size_file() {
        let table = SegmentTable::split(0, 4);
        assert!(table.is_empty());
        assert_eq!(table.done_bytes(), 0);
    }

    #[test]
    fn restore_accepts_out_of_order_split_largest_segments() {
        let total = 4 * 1024 * 1024;
        let mut table = SegmentTable::split(total, 1);
        assert!(table.split_largest(65_536).is_some());
        assert!(table.split_largest(65_536).is_some());
        assert!(table.split_largest(65_536).is_some());
        assert_eq!(table.segments().len(), 4);
        table.advance(0, 131_072);
        table.advance(2, 65_536);
        let expected_done = table.done_bytes();

        let records: Vec<Record> = table
            .segments()
            .iter()
            .map(|s| Record {
                start: s.start,
                position: s.position,
                end: s.end,
            })
            .collect();
        // Prove split_largest produces out-of-order start offsets for >=3 segments
        assert!(records.windows(2).any(|w| w[0].start > w[1].start));

        let restored = SegmentTable::restore(&records, total).expect("valid 4-segment sidecar");
        assert_eq!(restored.segments().len(), 4);
        assert_eq!(restored.done_bytes(), expected_done);
        for pair in restored.segments().windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
    }
}
