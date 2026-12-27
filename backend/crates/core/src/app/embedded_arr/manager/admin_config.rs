//! Configuration, health, disk-space, status, and scheduled-task operations on
//! [`EmbeddedLibraryManager`].

use std::path::Path;

use crate::{
    domain::{time::Timestamp, CoreError},
    ports::{
        Collection, CommandTicket, DelayProfile, DiskSpace, InstanceHealth, InstanceStatus,
        LibraryKind, QualityProfile, RootFolder, ScheduledTask, Tag,
    },
};

use super::{
    super::store_port::{CatalogCollection, CatalogDelayProfile, CatalogQualityProfile},
    EmbeddedLibraryManager,
};

/// Virtual capacity baseline (1 TiB) used when no OS `statvfs` [`super::DiskSpaceProbe`]
/// is attached, subtracting actual tracked file bytes measured via `FileOps::list_files`.
const VIRTUAL_VOLUME_BYTES: i64 = 1_099_511_627_776;

const SCHEDULED_TASKS: &[(&str, &str, i64)] = &[
    ("rss_sync", "15 minutes", 15 * 60_000),
    ("wanted_search", "30 minutes", 30 * 60_000),
    ("air_date_gates", "1 minute", 60_000),
    ("metadata_refresh", "12 hours", 12 * 3_600_000),
    ("library_rescan", "24 hours", 24 * 3_600_000),
];

impl EmbeddedLibraryManager {
    pub(super) async fn root_folders_impl(&self) -> Result<Vec<RootFolder>, CoreError> {
        let rows = self.store.list_root_folders(self.kind).await?;
        let mut out = Vec::with_capacity(rows.len());
        for rf in rows {
            let free_space = self
                .compute_folder_space(&rf.path)
                .await
                .ok()
                .map(|(free, _)| free);
            out.push(RootFolder {
                id: rf.id,
                path: rf.path,
                free_space,
            });
        }
        Ok(out)
    }

    pub(super) async fn add_root_folder_impl(&self, path: &str) -> Result<RootFolder, CoreError> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("Root folder path must not be empty."));
        }
        if trimmed.contains('\0') {
            return Err(CoreError::invalid(
                "Root folder path must not contain NUL bytes.",
            ));
        }
        let candidate = Path::new(trimmed);
        if !candidate.is_absolute() {
            return Err(CoreError::invalid(
                "Root folder path must be an absolute directory path.",
            ));
        }
        let mut has_normal = false;
        for component in candidate.components() {
            match component {
                std::path::Component::ParentDir | std::path::Component::Prefix(_) => {
                    return Err(CoreError::invalid(
                        "Root folder path must not contain '..' traversal segments.",
                    ));
                }
                std::path::Component::Normal(_) => has_normal = true,
                std::path::Component::RootDir | std::path::Component::CurDir => {}
            }
        }
        if !has_normal {
            return Err(CoreError::invalid(
                "Root folder path cannot be the filesystem root '/'.",
            ));
        }
        self.files.create_dir_all(candidate).await?;
        let row = self
            .store
            .add_root_folder(self.kind, trimmed, self.now_ms())
            .await?;
        let (free_space, _) = self.compute_folder_space(&row.path).await?;
        Ok(RootFolder {
            id: row.id,
            path: row.path,
            free_space: Some(free_space),
        })
    }

    pub(super) async fn remove_root_folder_impl(&self, id: i64) -> Result<(), CoreError> {
        let Some(rf) = self.store.get_root_folder(id).await? else {
            return Err(CoreError::not_found(format!(
                "Root folder {id} does not exist."
            )));
        };
        if rf.kind != self.kind {
            return Err(CoreError::not_found(format!(
                "Root folder {id} does not belong to {:?}.",
                self.kind
            )));
        }
        if self.store.remove_root_folder(id).await? {
            Ok(())
        } else {
            Err(CoreError::not_found(format!(
                "Root folder {id} does not exist."
            )))
        }
    }

    pub(super) async fn quality_profiles_impl(&self) -> Result<Vec<QualityProfile>, CoreError> {
        let rows = self.store.list_quality_profiles(self.kind).await?;
        Ok(rows
            .into_iter()
            .map(|p| QualityProfile {
                id: p.id,
                name: p.name,
                items: p.items,
            })
            .collect())
    }

    pub(super) async fn save_quality_profile_impl(
        &self,
        profile: &QualityProfile,
    ) -> Result<QualityProfile, CoreError> {
        let name = profile.name.trim();
        if name.is_empty() {
            return Err(CoreError::invalid(
                "Quality profile name must not be empty.",
            ));
        }
        if profile.items.is_empty() {
            return Err(CoreError::invalid(
                "Quality profile must allow at least one quality rung.",
            ));
        }
        let existing = if profile.id > 0 {
            self.store.get_quality_profile(profile.id).await?
        } else {
            None
        };
        let cutoff = existing
            .as_ref()
            .map(|e| e.cutoff_quality.clone())
            .filter(|c| profile.items.iter().any(|i| i.eq_ignore_ascii_case(c)))
            .or_else(|| profile.items.last().cloned())
            .unwrap_or_else(|| "WEB-DL-1080p".to_owned());

        let mut rules = existing
            .as_ref()
            .and_then(|e| crate::app::embedded_arr::profiles::ProfileRules::from_rules_json(&e.rules_json).ok())
            .unwrap_or_default();
        rules.name = name.to_owned();
        if let Some(q) = crate::app::embedded_arr::profiles::QualityRung::parse_flexible(&cutoff) {
            rules.cutoff_quality = q;
        }
        let parsed_rungs: Vec<crate::app::embedded_arr::profiles::QualityRung> = profile
            .items
            .iter()
            .filter_map(|item| crate::app::embedded_arr::profiles::QualityRung::parse_flexible(item))
            .collect();
        if !parsed_rungs.is_empty() {
            rules.allowed_qualities = parsed_rungs;
        }
        rules.upgrade_allowed = existing.as_ref().is_none_or(|e| e.upgrade_allowed);
        let rules_json = serde_json::to_string(&rules).map_err(|_| {
            CoreError::invalid("Could not serialize quality profile rules.")
        })?;

        let record = CatalogQualityProfile {
            id: profile.id,
            kind: existing.as_ref().and_then(|e| e.kind),
            name: name.to_owned(),
            cutoff_quality: cutoff,
            upgrade_allowed: existing.as_ref().is_none_or(|e| e.upgrade_allowed),
            items: profile.items.clone(),
            rules_json,
            is_default: existing.as_ref().is_some_and(|e| e.is_default),
            created_at: 0,
            updated_at: 0,
        };
        let saved = self
            .store
            .save_quality_profile(&record, self.now_ms())
            .await?;
        Ok(QualityProfile {
            id: saved.id,
            name: saved.name,
            items: saved.items,
        })
    }

    pub(super) async fn delete_quality_profile_impl(&self, id: i64) -> Result<(), CoreError> {
        if self.store.delete_quality_profile(id).await? {
            Ok(())
        } else {
            Err(CoreError::not_found(format!(
                "Quality profile {id} does not exist."
            )))
        }
    }

    pub(super) async fn delay_profiles_impl(&self) -> Result<Vec<DelayProfile>, CoreError> {
        let rows = self.store.list_delay_profiles().await?;
        Ok(rows
            .into_iter()
            .map(|d| DelayProfile {
                id: d.id,
                name: d.name,
                delay_seconds: d.delay_seconds,
                preferred_protocol: d.preferred_protocol,
            })
            .collect())
    }

    pub(super) async fn save_delay_profile_impl(
        &self,
        profile: &DelayProfile,
    ) -> Result<DelayProfile, CoreError> {
        let name = profile.name.trim();
        if name.is_empty() {
            return Err(CoreError::invalid("Delay profile name must not be empty."));
        }
        let proto = if profile.preferred_protocol.trim().is_empty() {
            "debrid_direct".to_owned()
        } else {
            profile.preferred_protocol.trim().to_owned()
        };
        let saved = self
            .store
            .save_delay_profile(
                &CatalogDelayProfile {
                    id: profile.id,
                    name: name.to_owned(),
                    preferred_protocol: proto,
                    delay_seconds: profile.delay_seconds,
                    created_at: 0,
                    updated_at: 0,
                },
                self.now_ms(),
            )
            .await?;
        Ok(DelayProfile {
            id: saved.id,
            name: saved.name,
            delay_seconds: saved.delay_seconds,
            preferred_protocol: saved.preferred_protocol,
        })
    }

    pub(super) async fn delete_delay_profile_impl(&self, id: i64) -> Result<(), CoreError> {
        if self.store.delete_delay_profile(id).await? {
            Ok(())
        } else {
            Err(CoreError::not_found(format!(
                "Delay profile {id} does not exist."
            )))
        }
    }

    pub(super) async fn tags_impl(&self) -> Result<Vec<Tag>, CoreError> {
        let rows = self.store.list_tags().await?;
        Ok(rows
            .into_iter()
            .map(|t| Tag {
                id: t.id,
                label: t.label,
            })
            .collect())
    }

    pub(super) async fn add_tag_impl(&self, label: &str) -> Result<Tag, CoreError> {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("Tag label must not be empty."));
        }
        let saved = self.store.ensure_tag(trimmed, self.now_ms()).await?;
        Ok(Tag {
            id: saved.id,
            label: saved.label,
        })
    }

    pub(super) async fn rename_tag_impl(&self, id: i64, label: &str) -> Result<Tag, CoreError> {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("Tag label must not be empty."));
        }
        let updated = self
            .store
            .rename_tag(id, trimmed)
            .await?
            .ok_or_else(|| CoreError::not_found(format!("Tag {id} does not exist.")))?;
        Ok(Tag {
            id: updated.id,
            label: updated.label,
        })
    }

    pub(super) async fn remove_tag_impl(&self, id: i64) -> Result<(), CoreError> {
        if self.store.remove_tag(id).await? {
            Ok(())
        } else {
            Err(CoreError::not_found(format!("Tag {id} does not exist.")))
        }
    }

    pub(super) async fn collections_impl(&self) -> Result<Vec<Collection>, CoreError> {
        if self.kind == LibraryKind::Sonarr {
            return Ok(Vec::new());
        }
        let rows = self.store.list_collections().await?;
        Ok(rows.into_iter().map(collection_to_port).collect())
    }

    pub(super) async fn update_collection_impl(
        &self,
        collection: &Collection,
    ) -> Result<Collection, CoreError> {
        if self.kind == LibraryKind::Sonarr {
            return Err(CoreError::invalid(
                "Series library manager does not support movie collections.",
            ));
        }
        let title = collection.title.trim();
        if title.is_empty() {
            return Err(CoreError::invalid("Collection title must not be empty."));
        }
        let record = CatalogCollection {
            id: collection.id,
            tmdb_id: collection.tmdb_id.unwrap_or(0),
            title: title.to_owned(),
            monitored: true,
            root_folder_id: None,
            quality_profile_id: None,
            overview: None,
            poster: None,
            movie_ids: collection.movie_ids.clone(),
            updated_at: self.now_ms(),
        };
        let saved = self
            .store
            .update_collection(&record, self.now_ms())
            .await?
            .ok_or_else(|| {
                CoreError::not_found(format!("Collection {} does not exist.", collection.id))
            })?;
        Ok(collection_to_port(saved))
    }

    pub(super) async fn bulk_update_collections_impl(
        &self,
        ids: &[i64],
    ) -> Result<usize, CoreError> {
        if self.kind == LibraryKind::Sonarr || ids.is_empty() {
            return Ok(0);
        }
        self.store
            .bulk_touch_collections(ids, true, self.now_ms())
            .await
    }

    pub(super) async fn disk_space_impl(&self) -> Result<Vec<DiskSpace>, CoreError> {
        let roots = self.store.list_root_folders(self.kind).await?;
        let mut spaces = Vec::with_capacity(roots.len());
        for rf in roots {
            let (free_space, total_space) = self.compute_folder_space(&rf.path).await?;
            spaces.push(DiskSpace {
                path: rf.path,
                free_space,
                total_space,
            });
        }
        Ok(spaces)
    }

    async fn compute_folder_space(&self, folder_path: &str) -> Result<(i64, i64), CoreError> {
        let path = Path::new(folder_path);
        if let Some(probe) = &self.disk_probe {
            return probe.probe(path);
        }
        if !self.files.exists(path).await? {
            return Ok((0, VIRTUAL_VOLUME_BYTES));
        }
        let used: u64 = self
            .files
            .list_files(path)
            .await?
            .into_iter()
            .map(|(_, sz)| sz)
            .sum();
        let used_i64 = i64::try_from(used).unwrap_or(i64::MAX);
        let total = VIRTUAL_VOLUME_BYTES.max(used_i64);
        let free = (total - used_i64).max(0);
        Ok((free, total))
    }

    pub(super) async fn health_impl(&self) -> Result<Vec<InstanceHealth>, CoreError> {
        let mut issues = Vec::new();
        let roots = self.store.list_root_folders(self.kind).await?;
        if roots.is_empty() {
            issues.push(InstanceHealth {
                source: "RootFolderCheck".to_owned(),
                message: format!("No {} root folder is configured.", self.kind.path()),
                kind: "warning".to_owned(),
            });
        } else {
            for rf in roots {
                if !self.files.exists(Path::new(&rf.path)).await? {
                    issues.push(InstanceHealth {
                        source: "RootFolderCheck".to_owned(),
                        message: format!("Root folder '{}' does not exist on disk.", rf.path),
                        kind: "error".to_owned(),
                    });
                }
            }
        }
        if self
            .store
            .list_quality_profiles(self.kind)
            .await?
            .is_empty()
        {
            issues.push(InstanceHealth {
                source: "QualityProfileCheck".to_owned(),
                message: "No quality profiles are configured.".to_owned(),
                kind: "warning".to_owned(),
            });
        }
        Ok(issues)
    }

    pub(super) async fn status_impl(&self) -> Result<InstanceStatus, CoreError> {
        Ok(InstanceStatus {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build_time: None,
            os: Some(std::env::consts::OS.to_owned()),
            branch: Some("embedded-arr".to_owned()),
        })
    }

    pub(super) async fn tasks_impl(&self) -> Result<Vec<ScheduledTask>, CoreError> {
        let now_ms = self.now_ms();
        let runs = self.task_runs.lock().map(|g| g.clone()).unwrap_or_default();
        let auto_runs: std::collections::HashMap<String, i64> = self
            .automation
            .as_ref()
            .and_then(|trigger| trigger.scheduled_tasks())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|t| t.last_execution.map(|ts| (t.name, ts.millis())))
            .collect();
        Ok(SCHEDULED_TASKS
            .iter()
            .map(|(name, interval_label, period_ms)| {
                let mgr_last = runs.get(*name).copied();
                let auto_last = auto_runs.get(*name).copied();
                let last_ms = match (mgr_last, auto_last) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                let next_ms = last_ms
                    .map(|l| l.saturating_add(*period_ms))
                    .unwrap_or_else(|| now_ms.saturating_add(*period_ms));
                ScheduledTask {
                    name: (*name).to_owned(),
                    interval: Some((*interval_label).to_owned()),
                    last_execution: last_ms.map(Timestamp),
                    next_execution: Some(Timestamp(next_ms)),
                }
            })
            .collect())
    }

    pub(super) async fn run_task_impl(&self, task_name: &str) -> Result<CommandTicket, CoreError> {
        let trimmed = task_name.trim();
        let valid = SCHEDULED_TASKS.iter().any(|(name, _, _)| *name == trimmed);
        if !valid {
            return Err(CoreError::invalid(format!(
                "Task '{trimmed}' is not a valid embedded scheduled task."
            )));
        }

        let now_ms = self.now_ms();
        match trimmed {
            "air_date_gates" => {
                self.store.promote_due_air_date_gates(now_ms).await?;
            }
            "wanted_search" => {
                self.store.promote_due_air_date_gates(now_ms).await?;
            }
            "metadata_refresh" => {
                self.run_metadata_refresh_sweep().await?;
            }
            _ => {}
        }

        if let Ok(mut guard) = self.task_runs.lock() {
            guard.insert(trimmed.to_owned(), now_ms);
        }

        if let Some(trigger) = &self.automation {
            return trigger.trigger_task(self.kind, trimmed).await;
        }
        Ok(self.next_command_ticket(trimmed))
    }

    async fn run_metadata_refresh_sweep(&self) -> Result<(), CoreError> {
        if self.metadata.is_none() {
            return Ok(());
        }
        match self.kind {
            LibraryKind::Radarr => {
                for m in self.store.list_movies().await? {
                    if m.monitored {
                        let _ = self.refresh_impl(m.id).await?;
                    }
                }
            }
            LibraryKind::Sonarr => {
                for s in self.store.list_series().await? {
                    if s.monitored {
                        let _ = self.refresh_impl(s.id).await?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn collection_to_port(c: CatalogCollection) -> Collection {
    Collection {
        id: c.id,
        title: c.title,
        tmdb_id: (c.tmdb_id > 0).then_some(c.tmdb_id),
        movie_ids: c.movie_ids,
    }
}
