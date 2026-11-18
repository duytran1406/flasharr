//! Facet counts for the sidebar: one pass over the rows.

use std::collections::HashMap;

use super::TorrentRow;
use crate::domain::ids::ClientId;

/// Counts per facet value, plus the total row count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facets {
    pub states: HashMap<String, usize>,
    pub categories: HashMap<String, usize>,
    /// Each tag counted separately, so a row with three tags increments three.
    pub tags: HashMap<String, usize>,
    pub trackers: HashMap<String, usize>,
    pub instances: HashMap<ClientId, usize>,
    pub total: usize,
}

/// Builds facets in a single pass over `rows`.
pub fn build_facets<'a>(rows: impl Iterator<Item = &'a TorrentRow>) -> Facets {
    let mut facets = Facets::default();
    for row in rows {
        facets.total += 1;
        *facets.states.entry(row.state.clone()).or_default() += 1;
        *facets.categories.entry(row.category.clone()).or_default() += 1;
        for tag in &row.tags {
            *facets.tags.entry(tag.clone()).or_default() += 1;
        }
        if let Some(host) = &row.tracker_host {
            *facets.trackers.entry(host.clone()).or_default() += 1;
        }
        *facets.instances.entry(row.instance_id.clone()).or_default() += 1;
    }
    facets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        hash: &str,
        instance: &str,
        state: &str,
        category: &str,
        tags: &[&str],
        tracker: Option<&str>,
    ) -> TorrentRow {
        TorrentRow {
            instance_id: ClientId::new(instance).unwrap(),
            hash: hash.into(),
            name: String::new(),
            size: 0,
            progress: 0.0,
            dlspeed: 0,
            upspeed: 0,
            eta: 0,
            state: state.into(),
            category: category.into(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
            tracker_host: tracker.map(|t| t.to_string()),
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
    fn empty_input_yields_zero_total() {
        let f = build_facets(std::iter::empty());
        assert_eq!(f.total, 0);
        assert!(f.states.is_empty());
    }

    #[test]
    fn counts_are_correct() {
        let rows = [
            row("a", "qbit", "downloading", "tv", &["x"], Some("t1")),
            row("b", "qbit", "downloading", "tv", &["x", "y"], Some("t1")),
            row("c", "qbit2", "paused", "movies", &[], Some("t2")),
            row("d", "qbit2", "paused", "movies", &["y"], None),
        ];
        let f = build_facets(rows.iter());

        assert_eq!(f.total, 4);
        assert_eq!(f.states.get("downloading"), Some(&2));
        assert_eq!(f.states.get("paused"), Some(&2));
        assert_eq!(f.categories.get("tv"), Some(&2));
        assert_eq!(f.categories.get("movies"), Some(&2));
        assert_eq!(f.tags.get("x"), Some(&2));
        assert_eq!(f.tags.get("y"), Some(&2));
        assert_eq!(f.trackers.get("t1"), Some(&2));
        assert_eq!(f.trackers.get("t2"), Some(&1));
        assert_eq!(f.instances.get(&ClientId::new("qbit").unwrap()), Some(&2));
        assert_eq!(f.instances.get(&ClientId::new("qbit2").unwrap()), Some(&2));
    }

    #[test]
    fn row_with_three_tags_increments_three_counters() {
        let rows = [row(
            "a",
            "qbit",
            "downloading",
            "tv",
            &["p", "q", "r"],
            None,
        )];
        let f = build_facets(rows.iter());
        assert_eq!(f.tags.len(), 3);
        assert_eq!(f.tags.get("p"), Some(&1));
        assert_eq!(f.tags.get("q"), Some(&1));
        assert_eq!(f.tags.get("r"), Some(&1));
    }

    #[test]
    fn total_matches_input_length() {
        let rows: Vec<TorrentRow> = (0..7)
            .map(|i| row(&format!("h{i}"), "qbit", "s", "c", &[], None))
            .collect();
        assert_eq!(build_facets(rows.iter()).total, rows.len());
    }
}
