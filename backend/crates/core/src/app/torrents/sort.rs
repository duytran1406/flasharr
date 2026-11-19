//! Sorting torrent rows by any column, with a stable tie-break on hash.

use std::cmp::Ordering;

use super::{TorrentRow, ETA_INFINITY};

/// Which column to sort by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Progress,
    DlSpeed,
    UlSpeed,
    Eta,
    State,
    Category,
    AddedOn,
    CompletedOn,
    Downloaded,
    AmountLeft,
    Seeds,
    Leechs,
    Tag,
    SavePath,
    Tracker,
}

/// Ascending or descending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

/// A sort specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub dir: SortDir,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            key: SortKey::AddedOn,
            dir: SortDir::Desc,
        }
    }
}

/// Sorts `rows` in place by `sort`, breaking ties on hash ascending.
pub fn apply_sort(rows: &mut [TorrentRow], sort: Sort) {
    rows.sort_by(|a, b| {
        let primary = compare(a, b, sort.key);
        let ordered = match sort.dir {
            SortDir::Asc => primary,
            SortDir::Desc => primary.reverse(),
        };
        ordered.then_with(|| a.hash.cmp(&b.hash))
    });
}

fn compare(a: &TorrentRow, b: &TorrentRow, key: SortKey) -> Ordering {
    match key {
        SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        SortKey::Size => a.size.cmp(&b.size),
        SortKey::Progress => a.progress.total_cmp(&b.progress),
        SortKey::DlSpeed => a.dlspeed.cmp(&b.dlspeed),
        SortKey::UlSpeed => a.upspeed.cmp(&b.upspeed),
        SortKey::Eta => eta_cmp(a.eta, b.eta),
        SortKey::State => a.state.to_lowercase().cmp(&b.state.to_lowercase()),
        SortKey::Category => a.category.to_lowercase().cmp(&b.category.to_lowercase()),
        SortKey::AddedOn => ts_cmp(a.added_on, b.added_on),
        SortKey::CompletedOn => ts_cmp(a.completion_on, b.completion_on),
        SortKey::Downloaded => a.downloaded.cmp(&b.downloaded),
        SortKey::AmountLeft => a.amount_left.cmp(&b.amount_left),
        SortKey::Seeds => a.num_seeds.cmp(&b.num_seeds),
        SortKey::Leechs => a.num_leechs.cmp(&b.num_leechs),
        SortKey::Tag => first_tag(a).cmp(first_tag(b)),
        SortKey::SavePath => a.save_path.to_lowercase().cmp(&b.save_path.to_lowercase()),
        SortKey::Tracker => a
            .tracker_host
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .cmp(&b.tracker_host.as_deref().unwrap_or("").to_lowercase()),
    }
}

fn first_tag(row: &TorrentRow) -> &str {
    row.tags.first().map(|s| s.as_str()).unwrap_or("")
}

/// ETA: values at or above ETA_INFINITY mean "no ETA" and sort last when ascending.
fn eta_cmp(a: i64, b: i64) -> Ordering {
    let a_inf = a >= ETA_INFINITY;
    let b_inf = b >= ETA_INFINITY;
    match (a_inf, b_inf) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.cmp(&b),
    }
}

/// Timestamps: 0 or negative means unknown, sorts last when ascending.
fn ts_cmp(a: i64, b: i64) -> Ordering {
    let a_missing = a <= 0;
    let b_missing = b <= 0;
    match (a_missing, b_missing) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.cmp(&b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ids::ClientId;

    fn row(hash: &str) -> TorrentRow {
        TorrentRow {
            instance_id: ClientId::new("qbit").unwrap(),
            hash: hash.into(),
            name: String::new(),
            size: 0,
            progress: 0.0,
            dlspeed: 0,
            upspeed: 0,
            eta: 0,
            state: String::new(),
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

    #[test]
    fn tie_break_on_hash_when_primary_equal() {
        let mut rows = vec![
            TorrentRow {
                size: 100,
                hash: "ccc".into(),
                ..row("ccc")
            },
            TorrentRow {
                size: 100,
                hash: "aaa".into(),
                ..row("aaa")
            },
            TorrentRow {
                size: 100,
                hash: "bbb".into(),
                ..row("bbb")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Size,
                dir: SortDir::Asc,
            },
        );
        let hashes: Vec<_> = rows.iter().map(|r| r.hash.as_str()).collect();
        assert_eq!(hashes, vec!["aaa", "bbb", "ccc"]);
    }

    #[test]
    fn tie_break_on_hash_desc_reverses_primary_keeps_hash_asc() {
        let mut rows = vec![
            TorrentRow {
                size: 100,
                hash: "ccc".into(),
                ..row("ccc")
            },
            TorrentRow {
                size: 200,
                hash: "aaa".into(),
                ..row("aaa")
            },
            TorrentRow {
                size: 100,
                hash: "bbb".into(),
                ..row("bbb")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Size,
                dir: SortDir::Desc,
            },
        );
        let hashes: Vec<_> = rows.iter().map(|r| r.hash.as_str()).collect();
        // 200 first, then the two 100s tie-broken by hash ascending.
        assert_eq!(hashes, vec!["aaa", "bbb", "ccc"]);
    }

    #[test]
    fn sort_by_name_case_insensitive() {
        let mut rows = vec![
            TorrentRow {
                name: "Zebra".into(),
                hash: "z".into(),
                ..row("z")
            },
            TorrentRow {
                name: "alpha".into(),
                hash: "a".into(),
                ..row("a")
            },
            TorrentRow {
                name: "Beta".into(),
                hash: "b".into(),
                ..row("b")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Name,
                dir: SortDir::Asc,
            },
        );
        let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "Beta", "Zebra"]);
    }

    #[test]
    fn sort_by_progress_uses_total_cmp() {
        let mut rows = vec![
            TorrentRow {
                progress: 0.5,
                hash: "b".into(),
                ..row("b")
            },
            TorrentRow {
                progress: 0.1,
                hash: "a".into(),
                ..row("a")
            },
            TorrentRow {
                progress: 0.9,
                hash: "c".into(),
                ..row("c")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Progress,
                dir: SortDir::Asc,
            },
        );
        let p: Vec<_> = rows.iter().map(|r| r.progress).collect();
        assert_eq!(p, vec![0.1, 0.5, 0.9]);
    }

    #[test]
    fn eta_infinity_sorts_last_ascending() {
        let mut rows = vec![
            TorrentRow {
                eta: ETA_INFINITY,
                hash: "inf".into(),
                ..row("inf")
            },
            TorrentRow {
                eta: 100,
                hash: "h100".into(),
                ..row("h100")
            },
            TorrentRow {
                eta: 50,
                hash: "h50".into(),
                ..row("h50")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Eta,
                dir: SortDir::Asc,
            },
        );
        let etas: Vec<_> = rows.iter().map(|r| r.eta).collect();
        assert_eq!(etas, vec![50, 100, ETA_INFINITY]);
    }

    #[test]
    fn eta_infinity_sorts_first_descending() {
        let mut rows = vec![
            TorrentRow {
                eta: 50,
                hash: "h50".into(),
                ..row("h50")
            },
            TorrentRow {
                eta: ETA_INFINITY,
                hash: "inf".into(),
                ..row("inf")
            },
            TorrentRow {
                eta: 100,
                hash: "h100".into(),
                ..row("h100")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Eta,
                dir: SortDir::Desc,
            },
        );
        let etas: Vec<_> = rows.iter().map(|r| r.eta).collect();
        assert_eq!(etas, vec![ETA_INFINITY, 100, 50]);
    }

    #[test]
    fn timestamp_zero_sorts_last_ascending() {
        let mut rows = vec![
            TorrentRow {
                added_on: 0,
                hash: "z".into(),
                ..row("z")
            },
            TorrentRow {
                added_on: 200,
                hash: "b".into(),
                ..row("b")
            },
            TorrentRow {
                added_on: 100,
                hash: "a".into(),
                ..row("a")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::AddedOn,
                dir: SortDir::Asc,
            },
        );
        let ts: Vec<_> = rows.iter().map(|r| r.added_on).collect();
        assert_eq!(ts, vec![100, 200, 0]);
    }

    #[test]
    fn sort_by_tag_uses_first_tag_alphabetically() {
        let mut rows = vec![
            TorrentRow {
                tags: vec!["zebra".into()],
                hash: "z".into(),
                ..row("z")
            },
            TorrentRow {
                tags: vec![],
                hash: "empty".into(),
                ..row("empty")
            },
            TorrentRow {
                tags: vec!["alpha".into(), "beta".into()],
                hash: "a".into(),
                ..row("a")
            },
        ];
        apply_sort(
            &mut rows,
            Sort {
                key: SortKey::Tag,
                dir: SortDir::Asc,
            },
        );
        let hashes: Vec<_> = rows.iter().map(|r| r.hash.as_str()).collect();
        // empty string sorts first, then alpha, then zebra
        assert_eq!(hashes, vec!["empty", "a", "z"]);
    }

    #[test]
    fn each_numeric_key_orders_correctly() {
        for (key, set, expected_asc) in [
            (SortKey::Size, vec![300i64, 100, 200], vec![100, 200, 300]),
            (SortKey::Downloaded, vec![3, 1, 2], vec![1, 2, 3]),
            (SortKey::AmountLeft, vec![30, 10, 20], vec![10, 20, 30]),
            (SortKey::Seeds, vec![5, 1, 3], vec![1, 3, 5]),
            (SortKey::Leechs, vec![8, 2, 4], vec![2, 4, 8]),
            (SortKey::DlSpeed, vec![999, 1, 500], vec![1, 500, 999]),
            (SortKey::UlSpeed, vec![77, 7, 777], vec![7, 77, 777]),
        ] {
            let mut rows: Vec<TorrentRow> = set
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let mut r = row(&format!("h{i}"));
                    match key {
                        SortKey::Size => r.size = *v,
                        SortKey::Downloaded => r.downloaded = *v,
                        SortKey::AmountLeft => r.amount_left = *v,
                        SortKey::Seeds => r.num_seeds = *v,
                        SortKey::Leechs => r.num_leechs = *v,
                        SortKey::DlSpeed => r.dlspeed = *v,
                        SortKey::UlSpeed => r.upspeed = *v,
                        _ => {}
                    }
                    r
                })
                .collect();
            apply_sort(
                &mut rows,
                Sort {
                    key,
                    dir: SortDir::Asc,
                },
            );
            let got: Vec<i64> = rows
                .iter()
                .map(|r| match key {
                    SortKey::Size => r.size,
                    SortKey::Downloaded => r.downloaded,
                    SortKey::AmountLeft => r.amount_left,
                    SortKey::Seeds => r.num_seeds,
                    SortKey::Leechs => r.num_leechs,
                    SortKey::DlSpeed => r.dlspeed,
                    SortKey::UlSpeed => r.upspeed,
                    _ => 0,
                })
                .collect();
            assert_eq!(got, expected_asc, "key {key:?} asc");
        }
    }
}
