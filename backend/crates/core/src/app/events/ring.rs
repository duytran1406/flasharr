//! A bounded, per-topic history of recent events.

use std::{collections::VecDeque, sync::Arc};

use super::bus::Envelope;

/// The recent events of one topic and its sequence counter.
#[derive(Debug)]
pub(super) struct TopicRing {
    /// The sequence number the next event gets. Starts at 1; 0 means "none yet".
    next_seq: u64,
    events: VecDeque<Arc<Envelope>>,
    capacity: usize,
}

impl TopicRing {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            next_seq: 1,
            events: VecDeque::with_capacity(capacity.min(64)),
            capacity: capacity.max(1),
        }
    }

    /// Reserves the next sequence number.
    pub(super) fn next(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        seq
    }

    /// The newest sequence number handed out, 0 if none.
    pub(super) fn latest(&self) -> u64 {
        self.next_seq - 1
    }

    pub(super) fn push(&mut self, envelope: Arc<Envelope>) {
        if self.events.len() == self.capacity {
            self.events.pop_front();
        }
        self.events.push_back(envelope);
    }

    /// Events after `after`, or `None` when some of them are no longer kept.
    pub(super) fn after(&self, after: u64) -> Option<Vec<Arc<Envelope>>> {
        let latest = self.latest();
        if after > latest {
            return None;
        }
        if after == latest {
            return Some(Vec::new());
        }
        let oldest_kept = self.events.front().map_or(self.next_seq, |e| e.seq);
        if after + 1 < oldest_kept {
            return None;
        }
        Some(
            self.events
                .iter()
                .filter(|e| e.seq > after)
                .cloned()
                .collect(),
        )
    }
}
