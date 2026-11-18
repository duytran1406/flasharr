//! A query is filter + sort + window, applied in one call over an iterator.
//!
//! The pipeline is: filter → facet counts (over the filtered set) → sort →
//! window. Facets are built over every row that passed the filter, not just
//! the page, so the sidebar reflects the current filter.

use super::{apply_sort, build_facets, Facets, Filter, Sort, TorrentRow};

/// Default number of rows per page.
pub const DEFAULT_LIMIT: usize = 50;
/// Hard cap on rows per page. [`Query::apply`] clamps any larger limit.
pub const MAX_LIMIT: usize = 200;

/// Pagination window, applied after filter and sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub offset: usize,
    /// Requested page size. Capped at [`MAX_LIMIT`] by [`Query::apply`].
    pub limit: usize,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: DEFAULT_LIMIT,
        }
    }
}

/// Filter, sort and window as one unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub filter: Filter,
    pub sort: Sort,
    pub window: Window,
}

impl Query {
    /// A query with a default sort (added-on, newest first) and window.
    pub fn new(filter: Filter) -> Self {
        Self {
            filter,
            sort: Sort::default(),
            window: Window::default(),
        }
    }

    /// Applies filter, facet counts, sort and window over `rows`.
    ///
    /// Returns the rows in the requested page, facets over every row that
    /// passed the filter, and the post-filter total (for pagination).
    ///
    /// `window.limit` is capped at [`MAX_LIMIT`].
    pub fn apply(
        &self,
        rows: impl Iterator<Item = TorrentRow>,
    ) -> (Vec<TorrentRow>, Facets, usize) {
        let mut kept: Vec<TorrentRow> = rows.filter(|row| self.filter.matches(row)).collect();
        let facets = build_facets(kept.iter());
        let total = kept.len();
        apply_sort(&mut kept, self.sort);
        let limit = self.window.limit.min(MAX_LIMIT);
        let page = kept
            .into_iter()
            .skip(self.window.offset)
            .take(limit)
            .collect();
        (page, facets, total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::torrents::{SortDir, SortKey, ETA_INFINITY};
    use crate::domain::ids::ClientId;

    fn row(hash: &str, size: i64, state: &str) -> TorrentRow {
        TorrentRow {
            instance_id: ClientId::new("qbit").unwrap(),
            hash: hash.into(),
            name: hash.into(),
            size,
            progress: 0.0,
            dlspeed: 0,
            upspeed: 0,
            eta: 0,
            state: state.into(),
            category: String::new(),
            tags: Vec::new(),
            tracker_host: None,
            save_path: String::new(),
            content_path: String::new(),
            downloaded: 0,
            amount_left: 0,
            num_seeds: 0,
            num_leechs: 0,
            added_on: 0,
            completion_on: 0,
        }
    }

    fn rows(n: usize) -> Vec<TorrentRow> {
        (0..n)
            .map(|i| {
                row(
                    &format!("{i:04}"),
                    i64::try_from(i).unwrap_or(0) * 10,
                    if i % 2 == 0 { "downloading" } else { "paused" },
                )
            })
            .collect()
    }

    #[test]
    fn window_defaults() {
        let w = Window::default();
        assert_eq!(w.offset, 0);
        assert_eq!(w.limit, DEFAULT_LIMIT);
    }

    #[test]
    fn total_is_post_filter_count() {
        let q = Query {
            filter: Filter {
                states: vec!["downloading".into()],
                ..Default::default()
            },
            sort: Sort::default(),
            window: Window::default(),
        };
        let (page, _facets, total) = q.apply(rows(10).into_iter());
        assert_eq!(total, 5);
        assert_eq!(page.len(), 5);
    }

    #[test]
    fn offset_skips_rows() {
        let q = Query {
            filter: Filter::default(),
            sort: Sort {
                key: SortKey::Size,
                dir: SortDir::Asc,
            },
            window: Window {
                offset: 2,
                limit: 3,
            },
        };
        let (page, _facets, total) = q.apply(rows(10).into_iter());
        assert_eq!(total, 10);
        assert_eq!(page.len(), 3);
        // Sorted by size asc: hashes 0000..0009. Offset 2 skips 0000, 0001.
        assert_eq!(page.first().map(|r| r.hash.as_str()), Some("0002"));
    }

    #[test]
    fn limit_caps_rows() {
        let q = Query {
            filter: Filter::default(),
            sort: Sort::default(),
            window: Window {
                offset: 0,
                limit: 4,
            },
        };
        let (page, _facets, total) = q.apply(rows(10).into_iter());
        assert_eq!(page.len(), 4);
        assert_eq!(total, 10);
    }

    #[test]
    fn limit_is_clamped_to_max() {
        let q = Query {
            filter: Filter::default(),
            sort: Sort::default(),
            window: Window {
                offset: 0,
                limit: 9999,
            },
        };
        // More than MAX_LIMIT rows; the page must stop at MAX_LIMIT.
        let (page, _facets, total) = q.apply(rows(MAX_LIMIT + 10).into_iter());
        assert_eq!(page.len(), MAX_LIMIT);
        assert_eq!(total, MAX_LIMIT + 10);
    }

    #[test]
    fn facets_are_built_over_filtered_rows() {
        let q = Query {
            filter: Filter {
                states: vec!["paused".into()],
                ..Default::default()
            },
            sort: Sort::default(),
            window: Window::default(),
        };
        let (_page, facets, total) = q.apply(rows(10).into_iter());
        assert_eq!(total, 5);
        assert_eq!(facets.total, 5);
        assert_eq!(facets.states.get("paused"), Some(&5));
        assert!(!facets.states.contains_key("downloading"));
    }

    #[test]
    fn filter_sort_window_compose() {
        let q = Query {
            filter: Filter {
                states: vec!["downloading".into()],
                ..Default::default()
            },
            sort: Sort {
                key: SortKey::Size,
                dir: SortDir::Desc,
            },
            window: Window {
                offset: 1,
                limit: 2,
            },
        };
        let (page, _facets, total) = q.apply(rows(10).into_iter());
        // Downloading rows are sizes 0,20,40,60,80. Desc: 80,60,40,20,0.
        // Offset 1, limit 2 → 60,40.
        assert_eq!(total, 5);
        assert_eq!(page.len(), 2);
        let sizes: Vec<i64> = page.iter().map(|r| r.size).collect();
        assert_eq!(sizes, vec![60, 40]);
    }

    #[test]
    fn twenty_thousand_rows_stay_within_bound() {
        // 20,000 rows with deterministic, index-derived values (no rand crate).
        let inst_a = ClientId::new("qbit-a").unwrap();
        let inst_b = ClientId::new("qbit-b").unwrap();
        let states = ["downloading", "paused", "uploading", "stalledUP"];
        let categories = ["tv", "movies", "music", "books", "other"];
        let tag_pool = ["keep", "flasharr", "drop", "seed", "archive", "x", "y"];
        let rows: Vec<TorrentRow> = (0..20_000)
            .map(|i| {
                let tags = vec![
                    tag_pool[i % tag_pool.len()].to_string(),
                    tag_pool[(i + 2) % tag_pool.len()].to_string(),
                    tag_pool[(i + 4) % tag_pool.len()].to_string(),
                ];
                TorrentRow {
                    instance_id: if i % 3 == 0 {
                        inst_a.clone()
                    } else {
                        inst_b.clone()
                    },
                    hash: format!("{i:040x}"),
                    name: format!("Release.{i}.mkv"),
                    size: (i as i64 * 7919) % 50_000_000,
                    progress: f64::from(u32::try_from(i % 100).unwrap_or(0)) / 100.0,
                    dlspeed: (i as i64 * 13) % 1_000_000,
                    upspeed: (i as i64 * 17) % 500_000,
                    eta: if i % 7 == 0 {
                        ETA_INFINITY
                    } else {
                        i as i64 % 3600
                    },
                    state: states[i % states.len()].into(),
                    category: categories[i % categories.len()].into(),
                    tags,
                    tracker_host: Some(format!("tracker{}.example", i % 5)),
                    save_path: "/data/downloads".into(),
                    content_path: String::new(),
                    downloaded: (i as i64 * 31) % 25_000_000,
                    amount_left: (i as i64 * 37) % 25_000_000,
                    num_seeds: (i as i64 * 41) % 500,
                    num_leechs: (i as i64 * 43) % 500,
                    added_on: 1_700_000_000 + i as i64,
                    completion_on: if i % 4 == 0 { 0 } else { 1_700_500_000 },
                }
            })
            .collect();

        let q = Query {
            filter: Filter {
                states: vec!["downloading".into(), "paused".into()],
                categories: vec!["tv".into(), "movies".into(), "music".into()],
                tags: vec![
                    "keep".into(),
                    "flasharr".into(),
                    "drop".into(),
                    "seed".into(),
                    "archive".into(),
                ],
                ..Default::default()
            },
            sort: Sort {
                key: SortKey::Size,
                dir: SortDir::Desc,
            },
            window: Window {
                offset: 0,
                limit: 50,
            },
        };

        let start = std::time::Instant::now();
        let (page, facets, total) = q.apply(rows.into_iter());
        let elapsed = start.elapsed();

        assert_eq!(page.len(), 50);
        assert!(total > 0);
        assert_eq!(facets.total, total);
        // The page is sorted descending by size.
        let sizes: Vec<i64> = page.iter().map(|r| r.size).collect();
        let mut sorted = sizes.clone();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(sizes, sorted);

        // Bound: 100 ms for the full pipeline (filter + facets + sort + window)
        // over 20k rows. Measured on this machine: ~26 ms in debug, ~2 ms in
        // release. 100 ms leaves margin for slower CI hosts and debug builds.
        assert!(
            elapsed < std::time::Duration::from_millis(100),
            "query over 20k rows took {elapsed:?}, bound is 100ms"
        );
    }
}
