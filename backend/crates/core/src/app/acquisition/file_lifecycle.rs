//! Serialized, checkpointed file work; never changes a running transfer's state.
use std::sync::Arc;

use super::{
    supervisor::{Applied, Supervisor},
    Downloaded,
};
use crate::{
    domain::{
        acquisition::{
            Acquisition, AcquisitionEvent, AcquisitionFile, AcquisitionFileState as State,
            AcquisitionFileTracking, AcquisitionState,
        },
        ids::AcquisitionId,
        plan::StepStatus,
        CoreError,
    },
    ports::{ClientItem, ImportStatus, SaveOutcome},
};

impl Supervisor {
    pub(super) fn file_lock(&self, id: &AcquisitionId) -> Arc<tokio::sync::Mutex<()>> {
        self.file_locks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(id.clone())
            .or_default()
            .clone()
    }

    pub(super) async fn merge_file_snapshot(
        &self,
        mut acquisition: Acquisition,
        item: &ClientItem,
    ) -> Result<Acquisition, CoreError> {
        let before = acquisition.clone();
        if let Some(resolved_title) = item.title.as_deref().map(str::trim).filter(|t| !t.is_empty())
        {
            if is_placeholder_torrent_title(&acquisition.title) {
                acquisition.title = resolved_title.chars().take(200).collect();
            }
        }
        let is_native_torrent = matches!(
            acquisition.plan.current().map(|step| &step.executor),
            Some(crate::domain::plan::Executor::Engine {
                transport: crate::domain::plan::Transport::NativeTorrent,
                ..
            })
        );
        let is_external = matches!(
            acquisition.plan.current().map(|step| &step.executor),
            Some(crate::domain::plan::Executor::External { .. })
        );
        // NativeTorrent supports early per-file placement; External clients (qBittorrent)
        // merge truthful per-file progress/status for UI visibility and wait for full completion
        // before placement.
        if item.files.is_empty() || (!is_native_torrent && !is_external) {
            if acquisition != before
                && self.repo.save_if_state(&acquisition, before.state).await? == SaveOutcome::Saved
            {
                self.publish_changed(&acquisition);
            }
            return Ok(acquisition);
        }
        for snapshot in &item.files {
            if snapshot.name.is_empty()
                || snapshot.name.contains('\\')
                || snapshot.name.contains('\0')
                || std::path::Path::new(&snapshot.name)
                    .components()
                    .any(|part| !matches!(part, std::path::Component::Normal(_)))
            {
                return Err(CoreError::invalid("Invalid download file path."));
            }
            let snap_base = base_name(&snapshot.name);
            let position = acquisition
                .files
                .iter()
                .position(|f| f.name == snapshot.name)
                .or_else(|| {
                    acquisition.files.iter().position(|f| {
                        f.tracking.is_none()
                            && base_name(&f.name) == snap_base
                            && match (f.size_bytes, snapshot.total_bytes) {
                                (Some(a), Some(b)) => a == b,
                                _ => true,
                            }
                    })
                });
            let position = position.unwrap_or_else(|| {
                acquisition.files.push(AcquisitionFile {
                    name: snapshot.name.clone(),
                    size_bytes: snapshot.total_bytes,
                    placed_path: None,
                    tracking: None,
                });
                acquisition.files.len() - 1
            });
            let file = &mut acquisition.files[position];
            file.name = snapshot.name.clone();
            file.size_bytes = snapshot.total_bytes.or(file.size_bytes);
            let tracking = file.tracking.get_or_insert(AcquisitionFileTracking {
                index: snapshot.index,
                done_bytes: 0,
                selected: snapshot.selected,
                ready: false,
                state: State::Pending,
                error: None,
                ticket: None,
                import_started_at: None,
            });
            tracking.index = snapshot.index;
            tracking.done_bytes = snapshot.done_bytes;
            tracking.selected = snapshot.selected;
            tracking.ready = snapshot.ready;
            if matches!(
                tracking.state,
                State::Pending | State::Downloading | State::Downloaded
            ) {
                tracking.state = if !snapshot.selected {
                    State::Skipped
                } else if snapshot.ready {
                    State::Downloaded
                } else {
                    State::Downloading
                };
            }
        }
        if let Some(folder) = &item.content_path {
            if let Some(step) = acquisition.plan.current_mut() {
                step.content_path = Some(folder.clone());
            }
        }
        if acquisition != before
            && self.repo.save_if_state(&acquisition, before.state).await? == SaveOutcome::Saved
        {
            self.publish_changed(&acquisition);
            if is_native_torrent {
                self.wake(&acquisition.id);
            }
        }
        if is_native_torrent
            && acquisition.files.iter().any(|f| {
                f.tracking.as_ref().is_some_and(|t| {
                    t.selected
                        && t.ready
                        && !matches!(t.state, State::Imported | State::Skipped | State::Failed)
                })
            })
        {
            self.wake(&acquisition.id);
        }
        Ok(acquisition)
    }

    pub(super) async fn drive_files(&self, mut acquisition: Acquisition) -> Result<(), CoreError> {
        if !matches!(
            acquisition.state,
            AcquisitionState::Downloading | AcquisitionState::Placing
        ) {
            return Ok(());
        }
        let Some(folder) = acquisition
            .plan
            .current()
            .and_then(|s| s.content_path.clone())
        else {
            return Ok(());
        };
        for index in 0..acquisition.files.len() {
            let Some(tracking) = acquisition.files[index].tracking.as_ref() else {
                continue;
            };
            if !tracking.selected
                || !tracking.ready
                || matches!(
                    tracking.state,
                    State::Imported | State::Skipped | State::Failed
                )
            {
                continue;
            }
            let result = self.drive_file(&mut acquisition, index, &folder).await;
            if let Err(error) = result {
                let tracking = acquisition.files[index]
                    .tracking
                    .as_mut()
                    .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?;
                tracking.state = State::Failed;
                tracking.error = Some(error.message().to_owned());
                self.checkpoint_files(&acquisition).await?;
            }
        }
        if acquisition.state == AcquisitionState::Placing {
            let selected: Vec<_> = acquisition
                .files
                .iter()
                .filter_map(|f| f.tracking.as_ref())
                .filter(|t| t.selected)
                .collect();
            if selected
                .iter()
                .all(|t| matches!(t.state, State::Imported | State::Skipped))
            {
                let applied = self
                    .apply(&acquisition, AcquisitionEvent::PlacedWithoutImport, |a| {
                        a.plan.post_mut().placement = StepStatus::Done;
                        a.plan.post_mut().import = StepStatus::Done;
                        a.error = None;
                    })
                    .await?;
                if let Applied::Saved(done) = applied {
                    self.after_completed(&done).await;
                }
                return Ok(());
            }
            if selected.iter().any(|t| t.state == State::Failed)
                && selected
                    .iter()
                    .all(|t| matches!(t.state, State::Imported | State::Skipped | State::Failed))
            {
                let message = selected
                    .iter()
                    .find_map(|t| t.error.clone())
                    .unwrap_or_else(|| "A file could not be imported.".into());
                self.apply(&acquisition, AcquisitionEvent::Fail, |a| {
                    a.plan.post_mut().import = StepStatus::Failed {
                        reason: message.clone(),
                    };
                    a.error = Some(CoreError::permanent(message));
                })
                .await?;
                return Ok(());
            }
        }
        // Poll pending imports after restart too; no background transfer submission.
        self.schedule(
            &acquisition.id,
            self.after(std::time::Duration::from_secs(8)),
        );
        Ok(())
    }

    async fn drive_file(
        &self,
        acquisition: &mut Acquisition,
        index: usize,
        folder: &str,
    ) -> Result<(), CoreError> {
        if acquisition.files[index].placed_path.is_none() {
            let mut single = acquisition.clone();
            for (position, file) in single.files.iter_mut().enumerate() {
                if position != index {
                    if let Some(tracking) = file.tracking.as_mut() {
                        tracking.ready = false;
                    }
                }
            }
            let outcome = self
                .placement
                .place(
                    &single,
                    &Downloaded {
                        folder: folder.into(),
                    },
                )
                .await?;
            let placed = outcome
                .files
                .into_iter()
                .find(|f| f.name == acquisition.files[index].name)
                .ok_or_else(|| CoreError::permanent("Placement did not return this file."))?;
            acquisition.files[index].placed_path = placed.placed_path;
            self.checkpoint_files(acquisition).await?;
        }
        let Some(path) = acquisition.files[index].placed_path.clone() else {
            acquisition.files[index]
                .tracking
                .as_mut()
                .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?
                .state = State::Skipped;
            self.checkpoint_files(acquisition).await?;
            return Ok(());
        };
        let Some(service) = self.import.as_ref().filter(|service| {
            acquisition.target.is_some() && service.supports(acquisition.media.as_ref())
        }) else {
            acquisition.files[index]
                .tracking
                .as_mut()
                .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?
                .state = State::Imported;
            self.checkpoint_files(acquisition).await?;
            return Ok(());
        };
        if acquisition.files[index]
            .tracking
            .as_ref()
            .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?
            .ticket
            .is_none()
        {
            let tracking = acquisition.files[index]
                .tracking
                .as_mut()
                .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?;
            tracking.state = State::Importing;
            tracking
                .import_started_at
                .get_or_insert(self.now().millis());
            self.checkpoint_files(acquisition).await?;
            let ticket = service.request_file(acquisition, path).await?;
            acquisition.files[index]
                .tracking
                .as_mut()
                .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?
                .ticket = Some(ticket.0);
            self.checkpoint_files(acquisition).await?;
        }
        let tracking = acquisition.files[index]
            .tracking
            .as_ref()
            .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?;
        let ticket = tracking
            .ticket
            .clone()
            .ok_or_else(|| CoreError::permanent("File import ticket checkpoint is missing."))?;
        let started = tracking.import_started_at.unwrap_or(self.now().millis());
        match service.poll_file(acquisition, ticket).await {
            Ok(ImportStatus::Imported) => {
                let tracking = acquisition.files[index]
                    .tracking
                    .as_mut()
                    .ok_or_else(|| CoreError::permanent("File tracking checkpoint is missing."))?;
                tracking.state = State::Imported;
                tracking.error = None;
                self.checkpoint_files(acquisition).await?;
            }
            Ok(ImportStatus::Failed { message }) => return Err(CoreError::permanent(message)),
            _ if self.now().millis().saturating_sub(started)
                >= crate::app::import::confirm::DEADLINE_MS =>
            {
                return Err(CoreError::permanent("File import confirmation timed out."))
            }
            _ => {}
        }
        Ok(())
    }

    async fn checkpoint_files(&self, acquisition: &Acquisition) -> Result<(), CoreError> {
        match self
            .repo
            .save_if_state(acquisition, acquisition.state)
            .await?
        {
            SaveOutcome::Saved => {
                self.publish_changed(acquisition);
                Ok(())
            }
            SaveOutcome::StateChanged { .. } => Err(CoreError::transient(
                "Acquisition changed while importing a file.",
            )),
        }
    }

    /// Resets one import checkpoint, retaining its placed file and shared job.
    pub async fn retry_file_import(
        &self,
        id: &AcquisitionId,
        name: &str,
    ) -> Result<Acquisition, CoreError> {
        let lock = self.file_lock(id);
        let _guard = lock.lock().await;
        let mut acquisition = self
            .repo
            .get(id)
            .await?
            .ok_or_else(|| CoreError::not_found("Acquisition"))?;
        let expected = acquisition.state;
        if !matches!(
            expected,
            AcquisitionState::Downloading | AcquisitionState::Placing | AcquisitionState::Failed
        ) {
            return Err(CoreError::invalid(
                "This acquisition cannot retry a file import.",
            ));
        }
        let file = acquisition
            .files
            .iter_mut()
            .find(|file| file.name == name)
            .ok_or_else(|| CoreError::not_found("Acquisition file"))?;
        let tracking = file
            .tracking
            .as_mut()
            .filter(|t| t.selected && t.ready && t.state == State::Failed)
            .ok_or_else(|| {
                CoreError::invalid("Only a failed, selected, downloaded file can retry import.")
            })?;
        tracking.state = State::Downloaded;
        tracking.ticket = None;
        tracking.error = None;
        tracking.import_started_at = None;
        if expected == AcquisitionState::Failed {
            acquisition.state = AcquisitionState::Placing;
        }
        acquisition.error = None;
        if self.repo.save_if_state(&acquisition, expected).await? != SaveOutcome::Saved {
            return Err(CoreError::transient("Acquisition changed; retry again."));
        }
        self.publish_changed(&acquisition);
        self.wake(id);
        Ok(acquisition)
    }
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn is_placeholder_torrent_title(title: &str) -> bool {
    let trimmed = title.trim();
    if trimmed.eq_ignore_ascii_case("torrent") {
        return true;
    }
    if let Some(rest) = trimmed
        .strip_prefix("Torrent ")
        .or_else(|| trimmed.strip_prefix("torrent "))
    {
        return (6..=40).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_hexdigit());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::{
            acquisition::{
                test_support::{test_config, Harness},
                PipelineParts,
            },
            import::service::{ImportParts, ImportService},
        },
        domain::media::{MediaKind, Target},
        ports::{AcquisitionRepo, ClientFileSnapshot, ClientItemState, ImportTicket, LibraryKind},
        testing::FakeLibraryManager,
    };

    fn snapshot(name: &str, ready: bool) -> ClientFileSnapshot {
        ClientFileSnapshot {
            name: name.into(),
            index: None,
            total_bytes: Some(100),
            done_bytes: if ready { 100 } else { 20 },
            selected: true,
            ready,
        }
    }

    async fn setup() -> (
        Harness,
        Arc<Supervisor>,
        Arc<FakeLibraryManager>,
        Acquisition,
    ) {
        let h = Harness::new();
        let mut acquisition = h.downloading().await;
        acquisition.media = Some(crate::domain::media::MediaRef {
            kind: MediaKind::Series,
            ids: Default::default(),
            title: "Show".into(),
            year: None,
        });
        acquisition.target = Some(Target::Season { season: 1 });
        acquisition.files.clear();
        if let Some(step) = acquisition.plan.current_mut() {
            if let crate::domain::plan::Executor::Engine { transport, .. } = &mut step.executor {
                *transport = crate::domain::plan::Transport::NativeTorrent;
            }
        }
        h.repo
            .save_if_state(&acquisition, AcquisitionState::Downloading)
            .await
            .unwrap();
        let library = Arc::new(FakeLibraryManager::new(LibraryKind::Sonarr));
        let import = Arc::new(ImportService::new(ImportParts {
            repo: h.repo.clone(),
            libraries: vec![library.clone()],
            clock: h.clock.clone(),
            bus: h.bus.clone(),
        }));
        let supervisor = Supervisor::new(
            PipelineParts {
                repo: h.repo.clone(),
                providers: h.providers.clone(),
                placement: h.placement.clone(),
                import: Some(import),
                clock: h.clock.clone(),
                bus: h.bus.clone(),
            },
            test_config(),
        );
        (h, supervisor, library, acquisition)
    }

    #[tokio::test]
    async fn imports_ready_file_while_sibling_downloads_resumes_without_duplicate_import() {
        let (h, supervisor, library, acquisition) = setup().await;
        library.imports.push(Ok(ImportTicket("first".into())));
        library.statuses.push(Ok(ImportStatus::Imported));
        h.placement.results.push(Ok(super::super::PlacementOutcome {
            import_needed: true,
            files: vec![AcquisitionFile {
                name: "Show.S01E01.mkv".into(),
                size_bytes: Some(100),
                placed_path: Some("/library/Show.S01E01.mkv".into()),
                tracking: None,
            }],
        }));
        let mut item = h.item(&acquisition.id, ClientItemState::Downloading, 120);
        item.files = vec![
            snapshot("Show.S01E01.mkv", true),
            snapshot("Show.S01E02.mkv", false),
        ];
        supervisor.on_client_item(item.clone()).await.unwrap();
        supervisor.advance(&acquisition.id).await.unwrap();
        let saved = h.get(&acquisition.id).await;
        assert_eq!(saved.state, AcquisitionState::Downloading);
        assert_eq!(
            saved.files[0].tracking.as_ref().unwrap().state,
            State::Imported
        );
        assert_eq!(
            saved.files[1].tracking.as_ref().unwrap().state,
            State::Downloading
        );
        // A fresh worker with only persisted checkpoints must skip confirmed files.
        let supervisor = Supervisor::new(
            PipelineParts {
                repo: h.repo.clone(),
                providers: h.providers.clone(),
                placement: h.placement.clone(),
                import: Some(Arc::new(ImportService::new(ImportParts {
                    repo: h.repo.clone(),
                    libraries: vec![library.clone()],
                    clock: h.clock.clone(),
                    bus: h.bus.clone(),
                }))),
                clock: h.clock.clone(),
                bus: h.bus.clone(),
            },
            test_config(),
        );
        supervisor.on_client_item(item.clone()).await.unwrap();
        supervisor.advance(&acquisition.id).await.unwrap();
        assert_eq!(library.import_calls.count(), 1);
        supervisor.pause(&acquisition.id).await.unwrap();
        supervisor.resume(&acquisition.id).await.unwrap();
        h.client.snapshots.push(Ok(vec![item.clone()]));
        supervisor.advance(&acquisition.id).await.unwrap();
        let resumed = h.get(&acquisition.id).await;
        assert_eq!(
            resumed.files[0].tracking.as_ref().unwrap().state,
            State::Imported
        );
        assert_eq!(resumed.files[0].placed_path, saved.files[0].placed_path);
        assert_eq!(library.import_calls.count(), 1);
        library.imports.push(Ok(ImportTicket("second".into())));
        library.statuses.push(Ok(ImportStatus::Imported));
        h.placement.results.push(Ok(super::super::PlacementOutcome {
            import_needed: true,
            files: vec![AcquisitionFile {
                name: "Show.S01E02.mkv".into(),
                size_bytes: Some(100),
                placed_path: Some("/library/Show.S01E02.mkv".into()),
                tracking: None,
            }],
        }));
        item.files[1] = snapshot("Show.S01E02.mkv", true);
        item.state = ClientItemState::Finished;
        supervisor.on_client_item(item).await.unwrap();
        supervisor.advance(&acquisition.id).await.unwrap();
        assert_eq!(h.state(&acquisition.id).await, AcquisitionState::Completed);
        assert_eq!(library.import_calls.count(), 2);
    }
    #[tokio::test]
    async fn file_import_failure_does_not_stop_sibling_retry_never_resubmits_transfer() {
        let (h, supervisor, library, acquisition) = setup().await;
        library
            .imports
            .push(Err(CoreError::permanent("library unavailable")));
        h.placement.results.push(Ok(super::super::PlacementOutcome {
            import_needed: true,
            files: vec![AcquisitionFile {
                name: "Show.S01E01.mkv".into(),
                size_bytes: Some(100),
                placed_path: Some("/library/one.mkv".into()),
                tracking: None,
            }],
        }));
        let mut item = h.item(&acquisition.id, ClientItemState::Downloading, 120);
        item.files = vec![
            snapshot("Show.S01E01.mkv", true),
            snapshot("Show.S01E02.mkv", false),
        ];
        supervisor.on_client_item(item.clone()).await.unwrap();
        supervisor.advance(&acquisition.id).await.unwrap();
        let failed = h.get(&acquisition.id).await;
        assert_eq!(failed.state, AcquisitionState::Downloading);
        assert_eq!(
            failed.files[0].tracking.as_ref().unwrap().state,
            State::Failed
        );
        assert_eq!(
            failed.files[1].tracking.as_ref().unwrap().state,
            State::Downloading
        );
        library
            .imports
            .push(Ok(ImportTicket("sibling-file".into())));
        library.statuses.push(Ok(ImportStatus::Imported));
        h.placement.results.push(Ok(super::super::PlacementOutcome {
            import_needed: true,
            files: vec![AcquisitionFile {
                name: "Show.S01E02.mkv".into(),
                size_bytes: Some(100),
                placed_path: Some("/library/two.mkv".into()),
                tracking: None,
            }],
        }));
        item.files[1] = snapshot("Show.S01E02.mkv", true);
        supervisor.on_client_item(item).await.unwrap();
        supervisor.advance(&acquisition.id).await.unwrap();
        let sibling_done = h.get(&acquisition.id).await;
        assert_eq!(
            sibling_done.files[0].tracking.as_ref().unwrap().state,
            State::Failed
        );
        assert_eq!(
            sibling_done.files[1].tracking.as_ref().unwrap().state,
            State::Imported
        );
        assert_eq!(sibling_done.state, AcquisitionState::Downloading);
        let submits = h.client.submit_calls.count();
        supervisor
            .retry_file_import(&acquisition.id, "Show.S01E01.mkv")
            .await
            .unwrap();
        library
            .imports
            .push(Ok(ImportTicket("retried-file".into())));
        library.statuses.push(Ok(ImportStatus::Imported));
        supervisor.advance(&acquisition.id).await.unwrap();
        let retried = h.get(&acquisition.id).await;
        assert_eq!(retried.state, AcquisitionState::Downloading);
        assert_eq!(
            retried.files[0].tracking.as_ref().unwrap().state,
            State::Imported
        );
        assert_eq!(retried.files[1], sibling_done.files[1]);
        assert_eq!(h.client.submit_calls.count(), submits);
        assert_eq!(h.placement.calls.count(), 2);
    }
    #[tokio::test]
    async fn http_snapshots_do_not_enable_early_import() {
        let h = Harness::new();
        let acquisition = h.downloading().await;
        let mut item = h.item(&acquisition.id, ClientItemState::Downloading, 120);
        item.files = vec![snapshot("movie.mkv", true)];
        h.supervisor.on_client_item(item).await.unwrap();
        h.supervisor.advance(&acquisition.id).await.unwrap();
        let saved = h.get(&acquisition.id).await;
        assert_eq!(saved.state, AcquisitionState::Downloading);
        assert!(saved.files.iter().all(|file| file.tracking.is_none()));
        assert_eq!(h.placement.calls.count(), 0);
    }
    #[tokio::test]
    async fn pending_ticket_survives_worker_restart_and_deadline_does_not_reset() {
        let (h, supervisor, library, acquisition) = setup().await;
        library
            .imports
            .push(Ok(ImportTicket("pending-file".into())));
        library.statuses.set_default(Ok(ImportStatus::Pending));
        h.placement.results.push(Ok(super::super::PlacementOutcome {
            import_needed: true,
            files: vec![AcquisitionFile {
                name: "Show.S01E01.mkv".into(),
                size_bytes: Some(100),
                placed_path: Some("/library/one.mkv".into()),
                tracking: None,
            }],
        }));
        let mut item = h.item(&acquisition.id, ClientItemState::Downloading, 120);
        item.files = vec![
            snapshot("Show.S01E01.mkv", true),
            snapshot("Show.S01E02.mkv", false),
        ];
        supervisor.on_client_item(item.clone()).await.unwrap();
        supervisor.advance(&acquisition.id).await.unwrap();
        let before = h.get(&acquisition.id).await;
        let tracking = before.files[0].tracking.as_ref().unwrap();
        assert_eq!(tracking.state, State::Importing);
        let started = tracking.import_started_at.unwrap();
        let supervisor = Supervisor::new(
            PipelineParts {
                repo: h.repo.clone(),
                providers: h.providers.clone(),
                placement: h.placement.clone(),
                import: Some(Arc::new(ImportService::new(ImportParts {
                    repo: h.repo.clone(),
                    libraries: vec![library.clone()],
                    clock: h.clock.clone(),
                    bus: h.bus.clone(),
                }))),
                clock: h.clock.clone(),
                bus: h.bus.clone(),
            },
            test_config(),
        );
        supervisor.advance(&acquisition.id).await.unwrap();
        assert_eq!(library.import_calls.count(), 1);
        h.clock.advance(std::time::Duration::from_millis(
            crate::app::import::confirm::DEADLINE_MS as u64,
        ));
        supervisor.advance(&acquisition.id).await.unwrap();
        let after = h.get(&acquisition.id).await;
        let tracking = after.files[0].tracking.as_ref().unwrap();
        assert_eq!(tracking.import_started_at, Some(started));
        assert_eq!(tracking.state, State::Failed);
        assert_eq!(after.state, AcquisitionState::Downloading);
        assert_eq!(library.import_calls.count(), 1);
    }
    #[tokio::test]
    async fn explicit_placement_retry_resets_only_failed_file_without_transfer_submit() {
        let (h, supervisor, _, acquisition) = setup().await;
        let mut item = h.item(&acquisition.id, ClientItemState::Finished, 200);
        item.files = vec![
            snapshot("Show.S01E01.mkv", true),
            snapshot("Show.S01E02.mkv", true),
        ];
        supervisor.on_client_item(item).await.unwrap();
        let mut failed = h.get(&acquisition.id).await;
        failed.state = AcquisitionState::Failed;
        failed.plan.post_mut().placement = StepStatus::Failed {
            reason: "placement failed".into(),
        };
        failed.files[0].tracking.as_mut().unwrap().state = State::Failed;
        failed.files[1].tracking.as_mut().unwrap().state = State::Imported;
        failed.files[1].placed_path = Some("/library/two.mkv".into());
        h.repo
            .save_if_state(&failed, AcquisitionState::Placing)
            .await
            .unwrap();
        let submits = h.client.submit_calls.count();
        let retried = supervisor.retry_placement(&acquisition.id).await.unwrap();
        assert_eq!(retried.state, AcquisitionState::Placing);
        assert_eq!(
            retried.files[0].tracking.as_ref().unwrap().state,
            State::Downloaded
        );
        assert_eq!(retried.files[1], failed.files[1]);
        assert_eq!(h.client.submit_calls.count(), submits);
    }

    #[tokio::test]
    async fn updates_placeholder_title_and_merges_prepopulated_files_without_duplicates() {
        let (h, supervisor, _, mut acquisition) = setup().await;
        acquisition.title = "Torrent a0452fd1".to_owned();
        acquisition.files = vec![AcquisitionFile {
            name: "E01.mkv".to_owned(),
            size_bytes: Some(100),
            placed_path: None,
            tracking: None,
        }];
        h.repo
            .save_if_state(&acquisition, AcquisitionState::Downloading)
            .await
            .unwrap();

        let mut item = h.item(&acquisition.id, ClientItemState::Downloading, 0);
        item.title = Some("Pursuit of Jade S01 2026".to_owned());
        item.files = Vec::new();
        supervisor.on_client_item(item.clone()).await.unwrap();
        assert_eq!(h.get(&acquisition.id).await.title, "Pursuit of Jade S01 2026");

        item.files = vec![snapshot("Season 1/E01.mkv", false)];
        supervisor.on_client_item(item).await.unwrap();
        let updated = h.get(&acquisition.id).await;
        assert_eq!(updated.files.len(), 1);
        assert_eq!(updated.files[0].name, "Season 1/E01.mkv");
        assert!(updated.files[0].tracking.is_some());
    }

    #[tokio::test]
    async fn external_client_merges_per_file_progress_and_skips_unselected_without_early_place() {
        use crate::ports::DownloadClient;
        let (h, supervisor, _, mut acquisition) = setup().await;
        if let Some(step) = acquisition.plan.current_mut() {
            step.executor = crate::domain::plan::Executor::External {
                client: h.client.id(),
            };
        }
        acquisition.files = vec![
            AcquisitionFile {
                name: "01.mp4".to_owned(),
                size_bytes: Some(1000),
                placed_path: None,
                tracking: None,
            },
            AcquisitionFile {
                name: "02.mp4".to_owned(),
                size_bytes: Some(500),
                placed_path: None,
                tracking: None,
            },
        ];
        h.repo
            .save_if_state(&acquisition, AcquisitionState::Downloading)
            .await
            .unwrap();

        let mut item = h.item(&acquisition.id, ClientItemState::Downloading, 0);
        item.files = vec![
            ClientFileSnapshot {
                name: "01.mp4".into(),
                index: Some(0),
                total_bytes: Some(1000),
                done_bytes: 917,
                selected: true,
                ready: false,
            },
            ClientFileSnapshot {
                name: "02.mp4".into(),
                index: Some(1),
                total_bytes: Some(500),
                done_bytes: 0,
                selected: false,
                ready: false,
            },
        ];
        supervisor.on_client_item(item).await.unwrap();
        let updated = h.get(&acquisition.id).await;
        assert_eq!(updated.state, AcquisitionState::Downloading);
        assert_eq!(updated.files[0].tracking.as_ref().unwrap().done_bytes, 917);
        assert_eq!(
            updated.files[0].tracking.as_ref().unwrap().state,
            State::Downloading
        );
        assert_eq!(
            updated.files[1].tracking.as_ref().unwrap().state,
            State::Skipped
        );
        assert!(updated.files[0].placed_path.is_none());
    }
}
