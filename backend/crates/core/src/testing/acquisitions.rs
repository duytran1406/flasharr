//! An in-memory acquisition store with the same rules as the SQLite one.

use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

use async_trait::async_trait;

use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionState},
        event::Progress,
        ids::AcquisitionId,
        locator::{Locator, TorrentSource},
        CoreError,
    },
    ports::{AcquisitionFilter, AcquisitionRepo, PageRequest, SaveOutcome},
};

use super::script::lock;

const CURSOR_PREFIX: &str = "offset:";

/// The duplicate-detection key this fake uses for a locator: the info hash for a
/// torrent whose hash is known, otherwise the kind and the full location.
pub fn default_locator_key(locator: &Locator) -> String {
    match locator {
        Locator::HostedFile { url } => format!("file:{}", url.expose()),
        Locator::HostedFolder { url } => format!("folder:{}", url.expose()),
        Locator::Torrent {
            info_hash: Some(hash),
            ..
        } => format!("btih:{hash}"),
        Locator::Torrent {
            info_hash: None,
            source: TorrentSource::Magnet { uri },
        } => {
            format!("magnet:{}", uri.expose())
        }
        Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl { url },
        } => {
            format!("torrent:{}", url.expose())
        }
        Locator::DebridItem {
            provider,
            remote_id,
        } => format!("debrid:{provider}:{remote_id}"),
    }
}

struct Stored {
    acquisition: Acquisition,
    progress: Option<Progress>,
    /// Insertion order, to break ties between equal creation times.
    seq: u64,
}

/// Acquisitions in memory. `save_if_state` is a real compare-and-set.
pub struct InMemoryAcquisitionRepo {
    rows: Mutex<BTreeMap<AcquisitionId, Stored>>,
    next_seq: AtomicU64,
    locator_key: fn(&Locator) -> String,
}

impl Default for InMemoryAcquisitionRepo {
    fn default() -> Self {
        Self {
            rows: Mutex::new(BTreeMap::new()),
            next_seq: AtomicU64::new(0),
            locator_key: default_locator_key,
        }
    }
}

impl InMemoryAcquisitionRepo {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the locator key used by `find_active_by_locator`.
    pub fn with_locator_key(mut self, locator_key: fn(&Locator) -> String) -> Self {
        self.locator_key = locator_key;
        self
    }

    /// The last progress recorded for an acquisition.
    pub fn progress(&self, id: &AcquisitionId) -> Option<Progress> {
        lock(&self.rows).get(id).and_then(|stored| stored.progress)
    }
}

fn matches(filter: &AcquisitionFilter, acquisition: &Acquisition) -> bool {
    let state_ok = filter.states.is_empty() || filter.states.contains(&acquisition.state);
    let origin_ok = filter
        .origin
        .is_none_or(|origin| origin == acquisition.origin);
    let text_ok = filter.text.as_ref().is_none_or(|text| {
        acquisition
            .title
            .to_lowercase()
            .contains(&text.to_lowercase())
    });
    state_ok && origin_ok && text_ok
}

fn parse_cursor(cursor: Option<&str>) -> Result<usize, CoreError> {
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    cursor
        .strip_prefix(CURSOR_PREFIX)
        .and_then(|offset| offset.parse().ok())
        .ok_or_else(|| CoreError::invalid("unknown cursor"))
}

#[async_trait]
impl AcquisitionRepo for InMemoryAcquisitionRepo {
    async fn insert(&self, acquisition: &Acquisition) -> Result<(), CoreError> {
        let mut rows = lock(&self.rows);
        if rows.contains_key(&acquisition.id) {
            return Err(CoreError::invalid(format!(
                "acquisition {} exists",
                acquisition.id
            )));
        }
        let seq = self.next_seq.fetch_add(1, Ordering::SeqCst);
        let stored = Stored {
            acquisition: acquisition.clone(),
            progress: None,
            seq,
        };
        rows.insert(acquisition.id.clone(), stored);
        Ok(())
    }

    async fn get(&self, id: &AcquisitionId) -> Result<Option<Acquisition>, CoreError> {
        Ok(lock(&self.rows)
            .get(id)
            .map(|stored| stored.acquisition.clone()))
    }

    async fn save_if_state(
        &self,
        acquisition: &Acquisition,
        expected: AcquisitionState,
    ) -> Result<SaveOutcome, CoreError> {
        let mut rows = lock(&self.rows);
        let Some(stored) = rows.get_mut(&acquisition.id) else {
            return Err(CoreError::not_found(format!(
                "acquisition {}",
                acquisition.id
            )));
        };
        if stored.acquisition.state != expected {
            return Ok(SaveOutcome::StateChanged {
                actual: stored.acquisition.state,
            });
        }
        stored.acquisition = acquisition.clone();
        Ok(SaveOutcome::Saved)
    }

    async fn record_progress(
        &self,
        id: &AcquisitionId,
        progress: Progress,
    ) -> Result<(), CoreError> {
        let mut rows = lock(&self.rows);
        let stored = rows
            .get_mut(id)
            .ok_or_else(|| CoreError::not_found(format!("acquisition {id}")))?;
        stored.progress = Some(progress);
        Ok(())
    }

    async fn list(
        &self,
        filter: &AcquisitionFilter,
        page: &PageRequest,
    ) -> Result<(Vec<Acquisition>, Option<String>), CoreError> {
        if page.limit == 0 {
            return Err(CoreError::invalid("limit must be at least 1"));
        }
        let offset = parse_cursor(page.cursor.as_deref())?;
        let limit = usize::try_from(page.limit).unwrap_or(usize::MAX);
        let rows = lock(&self.rows);
        let mut matching: Vec<&Stored> = rows
            .values()
            .filter(|stored| matches(filter, &stored.acquisition))
            .collect();
        matching.sort_by(|a, b| {
            b.acquisition
                .created_at
                .cmp(&a.acquisition.created_at)
                .then(b.seq.cmp(&a.seq))
        });
        let items: Vec<Acquisition> = matching
            .iter()
            .skip(offset)
            .take(limit)
            .map(|stored| stored.acquisition.clone())
            .collect();
        let end = offset.saturating_add(limit);
        let next = (end < matching.len()).then(|| format!("{CURSOR_PREFIX}{end}"));
        Ok((items, next))
    }

    async fn find_active_by_locator(
        &self,
        locator_key: &str,
    ) -> Result<Vec<Acquisition>, CoreError> {
        let rows = lock(&self.rows);
        Ok(rows
            .values()
            .map(|stored| &stored.acquisition)
            .filter(|acquisition| !acquisition.state.is_finished())
            .filter(|acquisition| (self.locator_key)(&acquisition.locator) == locator_key)
            .cloned()
            .collect())
    }

    async fn delete(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        lock(&self.rows).remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        acquisition::Origin,
        ids::ClientId,
        info_hash::InfoHash,
        locator::SensitiveUrl,
        plan::{Executor, Plan},
        time::Timestamp,
        ErrorClass,
    };

    fn acquisition(id: &str, title: &str, created: i64, state: AcquisitionState) -> Acquisition {
        let hash = InfoHash::parse("6162636465666768696a6b6c6d6e6f7071727374").unwrap();
        let locator = Locator::Torrent {
            info_hash: Some(hash),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new("magnet:?xt=urn:btih:x"),
            },
        };
        let client = ClientId::new("qbit").unwrap();
        Acquisition {
            id: AcquisitionId::new(id).unwrap(),
            origin: Origin::Ui,
            title: title.into(),
            media: None,
            target: None,
            locator,
            state,
            plan: Plan::new(vec![Executor::External { client }]).unwrap(),
            error: None,
            created_at: Timestamp(created),
            updated_at: Timestamp(created),
        }
    }

    #[tokio::test]
    async fn save_if_state_is_a_compare_and_set() {
        let repo = InMemoryAcquisitionRepo::new();
        let queued = acquisition("a1", "Film", 1, AcquisitionState::Queued);
        repo.insert(&queued).await.unwrap();
        assert_eq!(
            repo.insert(&queued).await.unwrap_err().class(),
            &ErrorClass::Invalid
        );

        let paused = Acquisition {
            state: AcquisitionState::Paused,
            ..queued.clone()
        };
        let saved = repo
            .save_if_state(&paused, AcquisitionState::Queued)
            .await
            .unwrap();
        assert_eq!(saved, SaveOutcome::Saved);

        let worker = Acquisition {
            state: AcquisitionState::Resolving,
            ..queued.clone()
        };
        let lost = repo
            .save_if_state(&worker, AcquisitionState::Queued)
            .await
            .unwrap();
        assert_eq!(
            lost,
            SaveOutcome::StateChanged {
                actual: AcquisitionState::Paused
            }
        );
        let stored = repo.get(&queued.id).await.unwrap().unwrap();
        assert_eq!(
            stored.state,
            AcquisitionState::Paused,
            "the losing write changed nothing"
        );

        let missing = acquisition("zz", "x", 1, AcquisitionState::Queued);
        let error = repo
            .save_if_state(&missing, AcquisitionState::Queued)
            .await
            .unwrap_err();
        assert_eq!(error.class(), &ErrorClass::NotFound);
    }

    #[tokio::test]
    async fn list_filters_orders_newest_first_and_pages() {
        let repo = InMemoryAcquisitionRepo::new();
        for (id, title, created, state) in [
            ("a1", "Alpha", 10, AcquisitionState::Completed),
            ("a2", "Beta", 20, AcquisitionState::Downloading),
            ("a3", "Gamma alpha", 30, AcquisitionState::Downloading),
            ("a4", "Delta", 30, AcquisitionState::Failed),
        ] {
            repo.insert(&acquisition(id, title, created, state))
                .await
                .unwrap();
        }
        let all = AcquisitionFilter::default();
        let first = PageRequest {
            limit: 3,
            cursor: None,
        };
        let (items, next) = repo.list(&all, &first).await.unwrap();
        let ids: Vec<&str> = items.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            ["a4", "a3", "a2"],
            "newest first, later insert first on ties"
        );
        let second = PageRequest {
            limit: 3,
            cursor: next,
        };
        let (rest, end) = repo.list(&all, &second).await.unwrap();
        assert_eq!((rest.len(), end), (1, None));

        let filter = AcquisitionFilter {
            states: vec![AcquisitionState::Downloading],
            origin: Some(Origin::Ui),
            text: Some("ALPHA".into()),
        };
        let (found, _) = repo.list(&filter, &first).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id.as_str(), "a3");

        let bad = PageRequest {
            limit: 3,
            cursor: Some("garbage".into()),
        };
        assert_eq!(
            repo.list(&all, &bad).await.unwrap_err().class(),
            &ErrorClass::Invalid
        );
        let zero = PageRequest {
            limit: 0,
            cursor: None,
        };
        assert!(repo.list(&all, &zero).await.is_err());
    }

    #[tokio::test]
    async fn duplicates_are_found_among_unfinished_only() {
        let repo = InMemoryAcquisitionRepo::new();
        let active = acquisition("a1", "Film", 1, AcquisitionState::Downloading);
        let done = acquisition("a2", "Film", 2, AcquisitionState::Completed);
        repo.insert(&active).await.unwrap();
        repo.insert(&done).await.unwrap();
        let key = default_locator_key(&active.locator);
        assert_eq!(key, "btih:6162636465666768696a6b6c6d6e6f7071727374");
        let found = repo.find_active_by_locator(&key).await.unwrap();
        assert_eq!(
            found.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["a1"]
        );
    }

    #[tokio::test]
    async fn progress_is_recorded_and_delete_is_idempotent() {
        let repo = InMemoryAcquisitionRepo::new();
        let item = acquisition("a1", "Film", 1, AcquisitionState::Downloading);
        repo.insert(&item).await.unwrap();
        let progress = Progress {
            done_bytes: 5,
            total_bytes: Some(10),
            bytes_per_sec: 2,
        };
        repo.record_progress(&item.id, progress).await.unwrap();
        assert_eq!(repo.progress(&item.id), Some(progress));
        repo.delete(&item.id).await.unwrap();
        repo.delete(&item.id).await.unwrap();
        assert_eq!(repo.get(&item.id).await.unwrap(), None);
        let error = repo.record_progress(&item.id, progress).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::NotFound);
    }
}
