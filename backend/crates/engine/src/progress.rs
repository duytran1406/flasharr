//! Progress as subscribers see it.
//!
//! The legacy engine reported the average speed since the session started, so a
//! stall showed only slowly (bug B-RT-12), and spawned one write per report, so
//! values could arrive out of order (B-RT-13). Here one ticker samples every job
//! once per interval, however many subscribers listen (B-RT-05); speed is the
//! rate over the last [`SPEED_WINDOW`]; reported bytes never decrease.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use flasharr_core::domain::event::Progress;

/// How often progress is sampled and, when it changed, published.
pub const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);
/// The window speed is measured over. After a stall of this long, speed is 0.
pub const SPEED_WINDOW: Duration = Duration::from_secs(3);

/// The progress of one job as last published, and the samples behind its speed.
#[derive(Debug, Default)]
pub struct Tracker {
    samples: VecDeque<(Instant, u64)>,
    reported_bytes: u64,
    last_published: Option<Progress>,
}

impl Tracker {
    /// Takes a sample of the bytes on disk and returns the progress to show.
    ///
    /// When a server ignored a resume request and the file restarted from zero,
    /// the shown byte count holds at its highest value until the new transfer
    /// passes it: subscribers never see progress go backwards.
    pub fn sample(&mut self, now: Instant, bytes_on_disk: u64, total: Option<u64>) -> Progress {
        self.samples.push_back((now, bytes_on_disk));
        while self
            .samples
            .front()
            .is_some_and(|(at, _)| now.saturating_duration_since(*at) > SPEED_WINDOW)
        {
            self.samples.pop_front();
        }
        self.reported_bytes = self.reported_bytes.max(bytes_on_disk);
        Progress {
            done_bytes: self.reported_bytes,
            total_bytes: total,
            bytes_per_sec: self.speed(now),
        }
    }

    /// Bytes per second over the window, from the oldest sample still in it.
    fn speed(&self, now: Instant) -> u64 {
        let (Some(&(first_at, first)), Some(&(_, last))) =
            (self.samples.front(), self.samples.back())
        else {
            return 0;
        };
        let elapsed = now.saturating_duration_since(first_at).as_secs_f64();
        if elapsed <= 0.0 || last <= first {
            return 0;
        }
        ((last - first) as f64 / elapsed) as u64
    }

    /// `Some(progress)` when it differs from what was last published.
    pub fn publish_if_changed(&mut self, progress: Progress) -> Option<Progress> {
        if self.last_published == Some(progress) {
            return None;
        }
        self.last_published = Some(progress);
        Some(progress)
    }

    /// The speed last published, 0 before the first.
    pub fn last_speed(&self) -> u64 {
        self.last_published
            .map_or(0, |progress| progress.bytes_per_sec)
    }

    /// Raises the shown byte count to `bytes_on_disk` if that is higher, and
    /// returns it. For state changes published outside the ticker.
    pub fn observe(&mut self, bytes_on_disk: u64) -> u64 {
        self.reported_bytes = self.reported_bytes.max(bytes_on_disk);
        self.reported_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_000_000;

    #[test]
    fn speed_is_the_recent_rate_and_falls_to_zero_after_a_stall() {
        let start = Instant::now();
        let mut tracker = Tracker::default();
        let mut bytes = 0;
        let mut at = start;
        for _ in 0..10 {
            bytes += 2 * MB;
            at += Duration::from_secs(1);
            tracker.sample(at, bytes, None);
        }
        let running = tracker.sample(at, bytes, None).bytes_per_sec;
        assert!(
            (running as i64 - 2 * MB as i64).abs() < (MB / 10) as i64,
            "{running}"
        );
        // A stall of 10 s: speed is near zero within 3 s (B-RT-12).
        let mut after_stall = Vec::new();
        for _ in 0..10 {
            at += Duration::from_secs(1);
            after_stall.push(tracker.sample(at, bytes, None).bytes_per_sec);
        }
        assert!(after_stall[2] < MB / 2, "{after_stall:?}");
        assert_eq!(after_stall[3..], [0; 7]);
    }

    #[test]
    fn reported_bytes_never_decrease() {
        let start = Instant::now();
        let mut tracker = Tracker::default();
        let shown: Vec<u64> = [100, 250, 0, 120, 300]
            .iter()
            .enumerate()
            .map(|(second, bytes)| {
                tracker
                    .sample(start + Duration::from_secs(second as u64), *bytes, None)
                    .done_bytes
            })
            .collect();
        assert_eq!(shown, vec![100, 250, 250, 250, 300]);
    }

    #[test]
    fn unchanged_progress_is_not_published_twice() {
        let mut tracker = Tracker::default();
        let progress = Progress {
            done_bytes: 5,
            total_bytes: Some(10),
            bytes_per_sec: 0,
        };
        assert!(tracker.publish_if_changed(progress).is_some());
        assert!(tracker.publish_if_changed(progress).is_none());
    }
}
