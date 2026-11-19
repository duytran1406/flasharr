//! Filtering: AND across facet kinds, OR within each facet.
//!
//! An empty facet (`Vec::new()` or `None`) means "no constraint" and matches
//! every row. A row passes when it matches at least one selected value in
//! every non-empty facet.

use super::TorrentRow;

/// Which string field the text filter searches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextField {
    Name,
    SavePath,
    InfoHash,
}

/// A case-insensitive substring search over one field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFilter {
    pub field: TextField,
    pub query: String,
}

/// A filter over torrent rows. Each facet is an OR-set; facets combine with AND.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// Selected state words. Empty means any state.
    pub states: Vec<String>,
    /// Selected categories. Empty means any category.
    pub categories: Vec<String>,
    /// Selected tags. Empty means any tag. A row with several tags matches if
    /// any of its tags is selected.
    pub tags: Vec<String>,
    /// Selected tracker hosts. Empty means any tracker.
    pub tracker_hosts: Vec<String>,
    /// Selected instances. Empty means any instance.
    pub instance_ids: Vec<crate::domain::ids::ClientId>,
    /// Optional case-insensitive substring search.
    pub text: Option<TextFilter>,
}

impl Filter {
    /// True when the row passes every active facet.
    pub fn matches(&self, row: &TorrentRow) -> bool {
        self.matches_states(row)
            && self.matches_categories(row)
            && self.matches_tags(row)
            && self.matches_trackers(row)
            && self.matches_instances(row)
            && self.matches_text(row)
    }

    fn matches_states(&self, row: &TorrentRow) -> bool {
        self.states.is_empty() || self.states.iter().any(|s| s == &row.state)
    }

    fn matches_categories(&self, row: &TorrentRow) -> bool {
        self.categories.is_empty() || self.categories.iter().any(|c| c == &row.category)
    }

    fn matches_tags(&self, row: &TorrentRow) -> bool {
        self.tags.is_empty()
            || row
                .tags
                .iter()
                .any(|tag| self.tags.iter().any(|selected| selected == tag))
    }

    fn matches_trackers(&self, row: &TorrentRow) -> bool {
        self.tracker_hosts.is_empty()
            || row
                .tracker_host
                .as_ref()
                .is_some_and(|host| self.tracker_hosts.iter().any(|selected| selected == host))
    }

    fn matches_instances(&self, row: &TorrentRow) -> bool {
        self.instance_ids.is_empty()
            || self
                .instance_ids
                .iter()
                .any(|selected| selected == &row.instance_id)
    }

    fn matches_text(&self, row: &TorrentRow) -> bool {
        let Some(filter) = &self.text else {
            return true;
        };
        let haystack = match filter.field {
            TextField::Name => &row.name,
            TextField::SavePath => &row.save_path,
            TextField::InfoHash => &row.hash,
        };
        haystack
            .to_lowercase()
            .contains(&filter.query.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ids::ClientId;

    fn row(hash: &str, state: &str, category: &str, tags: &[&str]) -> TorrentRow {
        TorrentRow {
            instance_id: ClientId::new("qbit").unwrap(),
            hash: hash.into(),
            name: "Some.Release".into(),
            size: 100,
            progress: 0.5,
            dlspeed: 0,
            upspeed: 0,
            eta: 0,
            state: state.into(),
            category: category.into(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
            tracker_host: Some("tracker.example".into()),
            save_path: "/data/downloads".into(),
            content_path: String::new(),
            downloaded: 50,
            amount_left: 50,
            num_seeds: 1,
            num_leechs: 1,
            added_on: 0,
            completion_on: 0,
        }
    }

    fn other_instance(hash: &str) -> TorrentRow {
        TorrentRow {
            instance_id: ClientId::new("qbit2").unwrap(),
            ..row(hash, "downloading", "tv", &[])
        }
    }

    #[test]
    fn empty_filter_matches_everything() {
        let filter = Filter::default();
        assert!(filter.matches(&row("a", "downloading", "tv", &[])));
        assert!(filter.matches(&other_instance("b")));
    }

    #[test]
    fn each_facet_in_isolation() {
        let r = row("aaa", "downloading", "tv", &["flasharr", "keep"]);

        assert!(Filter {
            states: vec!["downloading".into()],
            ..Default::default()
        }
        .matches(&r));
        assert!(!Filter {
            states: vec!["paused".into()],
            ..Default::default()
        }
        .matches(&r));

        assert!(Filter {
            categories: vec!["tv".into()],
            ..Default::default()
        }
        .matches(&r));
        assert!(!Filter {
            categories: vec!["movies".into()],
            ..Default::default()
        }
        .matches(&r));

        assert!(Filter {
            tags: vec!["keep".into()],
            ..Default::default()
        }
        .matches(&r));
        assert!(!Filter {
            tags: vec!["other".into()],
            ..Default::default()
        }
        .matches(&r));

        assert!(Filter {
            tracker_hosts: vec!["tracker.example".into()],
            ..Default::default()
        }
        .matches(&r));
        assert!(!Filter {
            tracker_hosts: vec!["other.example".into()],
            ..Default::default()
        }
        .matches(&r));

        let id = ClientId::new("qbit").unwrap();
        assert!(Filter {
            instance_ids: vec![id.clone()],
            ..Default::default()
        }
        .matches(&r));
        assert!(!Filter {
            instance_ids: vec![ClientId::new("nope").unwrap()],
            ..Default::default()
        }
        .matches(&r));
    }

    #[test]
    fn or_within_a_facet_any_selected_value_passes() {
        let r = row("aaa", "downloading", "tv", &["a", "b"]);
        let filter = Filter {
            states: vec!["paused".into(), "downloading".into()],
            ..Default::default()
        };
        assert!(filter.matches(&r));
    }

    #[test]
    fn and_across_facets_all_must_match() {
        let r = row("aaa", "downloading", "tv", &["keep"]);
        let pass = Filter {
            states: vec!["downloading".into()],
            categories: vec!["tv".into()],
            ..Default::default()
        };
        assert!(pass.matches(&r));

        let fail = Filter {
            states: vec!["downloading".into()],
            categories: vec!["movies".into()],
            ..Default::default()
        };
        assert!(!fail.matches(&r));
    }

    #[test]
    fn tag_matches_against_any_row_tag() {
        let r = row("aaa", "downloading", "tv", &["x", "y", "z"]);
        let filter = Filter {
            tags: vec!["y".into()],
            ..Default::default()
        };
        assert!(filter.matches(&r));
    }

    #[test]
    fn row_with_no_tracker_fails_a_tracker_filter() {
        let mut r = row("aaa", "downloading", "tv", &[]);
        r.tracker_host = None;
        let filter = Filter {
            tracker_hosts: vec!["tracker.example".into()],
            ..Default::default()
        };
        assert!(!filter.matches(&r));
    }

    #[test]
    fn text_filter_on_each_field() {
        let r = row("abcdef0123", "downloading", "tv", &[]);
        let name = TextFilter {
            field: TextField::Name,
            query: "release".into(),
        };
        let save = TextFilter {
            field: TextField::SavePath,
            query: "downloads".into(),
        };
        let hash = TextFilter {
            field: TextField::InfoHash,
            query: "cdef".into(),
        };

        assert!(Filter {
            text: Some(name),
            ..Default::default()
        }
        .matches(&r));
        assert!(Filter {
            text: Some(save),
            ..Default::default()
        }
        .matches(&r));
        assert!(Filter {
            text: Some(hash),
            ..Default::default()
        }
        .matches(&r));
    }

    #[test]
    fn text_filter_is_case_insensitive() {
        let r = row("abc", "downloading", "tv", &[]);
        let filter = Filter {
            text: Some(TextFilter {
                field: TextField::Name,
                query: "SOME.release".into(),
            }),
            ..Default::default()
        };
        assert!(filter.matches(&r));
    }

    #[test]
    fn text_filter_miss_fails() {
        let r = row("abc", "downloading", "tv", &[]);
        let filter = Filter {
            text: Some(TextFilter {
                field: TextField::Name,
                query: "missing".into(),
            }),
            ..Default::default()
        };
        assert!(!filter.matches(&r));
    }
}
