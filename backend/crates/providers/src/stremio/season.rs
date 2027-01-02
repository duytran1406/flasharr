//! Season search: episode scheduling and coverage.

use std::collections::BTreeSet;

use super::streams::StreamCandidate;

/// How many episode requests run at once inside one wave.
const EPISODE_CONCURRENCY: usize = 6;

/// The first, middle and last episodes, sorted and deduped.
pub fn representative_seeds(targets: &BTreeSet<u32>) -> Vec<u32> {
    if targets.is_empty() {
        return Vec::new();
    }
    let values: Vec<u32> = targets.iter().copied().collect();
    let mut seeds = vec![
        values[0],
        values[values.len() / 2],
        values[values.len() - 1],
    ];
    seeds.sort_unstable();
    seeds.dedup();
    seeds
}

/// The uncovered and unqueried episodes for the next wave, up to `max`.
pub fn next_wave(
    targets: &BTreeSet<u32>,
    covered: &BTreeSet<u32>,
    queried: &BTreeSet<u32>,
    max: usize,
) -> Vec<u32> {
    targets
        .difference(covered)
        .filter(|episode| !queried.contains(episode))
        .copied()
        .take(max)
        .collect()
}

/// One episode search result: the episode number and the streams found.
pub struct EpisodeResult {
    pub episode: u32,
    pub streams: Vec<StreamCandidate>,
}

/// Runs episode searches concurrently with a cap, preserving order.
///
/// A failing episode contributes no streams; it does not fail the wave.
pub async fn search_episodes<F, Fut>(episodes: Vec<u32>, fetch: F) -> Vec<EpisodeResult>
where
    F: Fn(u32) -> Fut,
    Fut: std::future::Future<Output = Vec<StreamCandidate>>,
{
    use futures_util::stream::{self, StreamExt};

    let mut completed: Vec<(usize, EpisodeResult)> =
        stream::iter(episodes.into_iter().enumerate().map(|(order, episode)| {
            let future = fetch(episode);
            async move {
                let streams = future.await;
                (order, EpisodeResult { episode, streams })
            }
        }))
        .buffer_unordered(EPISODE_CONCURRENCY)
        .collect::<Vec<_>>()
        .await;

    completed.sort_by_key(|(order, _)| *order);
    completed.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_are_first_middle_last() {
        let targets: BTreeSet<u32> = [1, 2, 3, 4, 5, 6, 7, 8, 9].into_iter().collect();
        assert_eq!(representative_seeds(&targets), vec![1, 5, 9]);

        let short: BTreeSet<u32> = [1, 2, 3].into_iter().collect();
        assert_eq!(representative_seeds(&short), vec![1, 2, 3]);

        let single: BTreeSet<u32> = [5].into_iter().collect();
        assert_eq!(representative_seeds(&single), vec![5]);

        assert!(representative_seeds(&BTreeSet::new()).is_empty());
    }

    #[test]
    fn next_wave_skips_covered_and_queried() {
        let targets: BTreeSet<u32> = [1, 2, 3, 4, 5, 6].into_iter().collect();
        let covered: BTreeSet<u32> = [1, 2].into_iter().collect();
        let queried: BTreeSet<u32> = [1, 2, 3, 4, 5].into_iter().collect();
        let wave = next_wave(&targets, &covered, &queried, 6);
        assert_eq!(wave, vec![6]);
    }

    #[tokio::test]
    async fn search_episodes_preserves_order_and_caps_concurrency() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let max_concurrent = Arc::new(AtomicUsize::new(0));
        let current = Arc::new(AtomicUsize::new(0));

        let mc = Arc::clone(&max_concurrent);
        let cur = Arc::clone(&current);

        let results = search_episodes(vec![1, 2, 3, 4], move |episode| {
            let mc = Arc::clone(&mc);
            let cur = Arc::clone(&cur);
            async move {
                let n = cur.fetch_add(1, Ordering::SeqCst) + 1;
                mc.fetch_max(n, Ordering::SeqCst);
                tokio::task::yield_now().await;
                cur.fetch_sub(1, Ordering::SeqCst);
                vec![StreamCandidate {
                    info_hash: "a".repeat(40),
                    file_idx: Some(episode),
                    behavior_hints: Default::default(),
                    debrid: None,
                    playback_url: None,
                    proxy_headers: Vec::new(),
                    stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
                    is_hls: false,
                    is_dash: false,
                }]
            }
        })
        .await;

        assert_eq!(results.len(), 4);
        assert_eq!(
            results.iter().map(|r| r.episode).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert!(
            max_concurrent.load(Ordering::SeqCst) <= EPISODE_CONCURRENCY,
            "concurrency exceeded cap: {}",
            max_concurrent.load(Ordering::SeqCst)
        );
    }

    #[tokio::test]
    async fn search_episodes_keeps_an_episode_without_streams() {
        let results = search_episodes(vec![1, 2], move |episode| async move {
            if episode == 1 {
                vec![StreamCandidate {
                    info_hash: "b".repeat(40),
                    file_idx: Some(episode),
                    behavior_hints: Default::default(),
                    debrid: None,
                    playback_url: None,
                    proxy_headers: Vec::new(),
                    stream_format: flasharr_core::domain::locator::StreamFormat::Unknown,
                    is_hls: false,
                    is_dash: false,
                }]
            } else {
                Vec::new()
            }
        })
        .await;

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].streams.len(), 1);
        assert!(results[1].streams.is_empty());
    }
}
