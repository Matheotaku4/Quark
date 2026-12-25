//! Actions et événements : fournisseurs (installation, file, couvertures,
//! overlay), synchronisation cloud et dossier de sauvegarde.

use crate::app::{
    App, CloudConflictState, ConfirmState, Modal, ProviderInstallState, SavePathState,
};
use crate::extra_cloud::{self, CloudEvent, CloudJob};
use crate::extra_providers::{
    self, ProviderEvent, ProviderInstallOutcome, ProviderInstallProgress, ProviderInstallRequest,
};
use crate::i18n::{tf, tr};
use quark::config;
use quark::gog_saves;
use quark::providers::{
    cloud_saves, covers,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
};
use std::path::{Path, PathBuf};

impl App {
    // -----------------------------------------------------------------------
    // Fournisseurs : installation, mise à jour, réparation, file
    // -----------------------------------------------------------------------

    pub fn provider_record(&self, key: &ProviderGameKey) -> Option<ProviderGame> {
        self.library
            .provider_library
            .games
            .iter()
            .find(|game| &game.key == key)
            .cloned()
    }

    fn replace_provider_record(&mut self, record: ProviderGame) -> bool {
        let games = &mut self.library.provider_library.games;
        if let Some(existing) = games.iter_mut().find(|game| game.key == record.key) {
            *existing = record;
        } else {
            games.push(record);
        }
        true
    }

    fn set_record_state(&mut self, key: &ProviderGameKey, state: InstallState) {
        if let Some(record) = self
            .library
            .provider_library
            .games
            .iter_mut()
            .find(|game| &game.key == key)
        {
            record.install_state = state;
        }
        self.mark_dirty();
    }

    /// Ouvre la confirmation d'installation ou de mise à jour (taille, langue,
    /// DLC, destination), comme l'ancienne boîte de dialogue Tauri.
    pub fn open_provider_install(&mut self, key: &ProviderGameKey, update: bool) {
        let Some(record) = self.provider_record(key) else {
            return;
        };
        let destination = record
            .install_root
            .clone()
            .map(|path| path.display().to_string())
            .filter(|path| !path.trim().is_empty())
            .unwrap_or_else(|| {
                extra_providers::install_destination(&self.library.settings)
                    .display()
                    .to_string()
            });
        let language = record.install_language.clone().unwrap_or_default();
        let dlcs = if record.install_dlcs.is_empty() {
            None
        } else {
            Some(record.install_dlcs.iter().cloned().collect())
        };
        self.modal = Some(Modal::ProviderInstall(Box::new(ProviderInstallState {
            key: key.clone(),
            title: record.title.clone(),
            update,
            destination: destination.clone(),
            language: language.clone(),
            info: None,
            info_loading: true,
            dlcs,
        })));
        let requested_language = (!language.trim().is_empty()).then_some(language);
        self.jobs.provider_install_info(
            key.clone(),
            record,
            self.library.settings.clone(),
            Some(destination),
            requested_language,
        );
    }

    /// Valide la boîte d'installation : la demande entre dans la file.
    pub fn submit_provider_install(&mut self) {
        let Some(Modal::ProviderInstall(state)) = self.modal.take() else {
            return;
        };
        let info = match &state.info {
            Some(Ok(info)) => info.clone(),
            Some(Err(error)) => {
                let message = format!("{} : {error}", tr("toast.error"));
                self.modal = Some(Modal::ProviderInstall(state));
                self.toast(message, true);
                return;
            }
            None => {
                self.modal = Some(Modal::ProviderInstall(state));
                self.toast(tr("pv.infoLoading"), false);
                return;
            }
        };
        let dlcs: Vec<String> = match &state.dlcs {
            Some(selected) => info
                .dlcs
                .iter()
                .filter(|dlc| selected.contains(&dlc.id))
                .map(|dlc| dlc.id.clone())
                .collect(),
            None => info.dlcs.iter().map(|dlc| dlc.id.clone()).collect(),
        };
        let destination = if state.destination.trim().is_empty() {
            None
        } else {
            Some(state.destination.trim().to_string())
        };
        let language = if info.language.trim().is_empty() {
            None
        } else {
            Some(info.language.clone())
        };
        if let Some(record) = self
            .library
            .provider_library
            .games
            .iter_mut()
            .find(|record| record.key == state.key)
        {
            record.install_root = destination.as_ref().map(PathBuf::from);
            record.install_language = language.clone();
            record.install_dlcs = match &state.dlcs {
                Some(_) => dlcs.clone(),
                None => Vec::new(),
            };
        }
        self.mark_dirty();
        let _ = self.save_now();
        self.enqueue_provider_action(
            state.key,
            state.update,
            false,
            destination,
            language,
            Some(dlcs),
        );
    }

    /// Lance une réparation (mêmes règles que « Réparer » de l'ancienne version).
    pub fn repair_provider_game(&mut self, key: &ProviderGameKey) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.enqueue_provider_action(key.clone(), false, true, None, None, None);
    }

    fn enqueue_provider_action(
        &mut self,
        key: ProviderGameKey,
        update: bool,
        repair: bool,
        destination: Option<String>,
        language: Option<String>,
        dlcs: Option<Vec<String>>,
    ) {
        let Some(record) = self.provider_record(&key) else {
            self.toast(tr("toast.error"), true);
            return;
        };
        let request = ProviderInstallRequest {
            key: key.clone(),
            record,
            settings: self.library.settings.clone(),
            destination,
            update,
            repair,
            language,
            dlcs,
        };
        if self.provider_queue_paused {
            self.provider_queue_paused = false;
        }
        self.provider_queue.push(request);
        self.set_record_state(
            &key,
            if repair {
                InstallState::Repairing
            } else if update {
                InstallState::Updating
            } else {
                InstallState::Queued
            },
        );
        self.pump_provider_queue();
    }

    /// Démarre la demande suivante si aucun téléchargement n'est actif.
    pub fn pump_provider_queue(&mut self) {
        if self.provider_queue_paused || !self.provider_active.is_empty() {
            return;
        }
        if self.provider_queue.is_empty() {
            return;
        }
        let request = self.provider_queue.remove(0);
        let job_key = extra_providers::install_job_key(&request.key);
        self.provider_active = job_key.clone();
        self.provider_progress.insert(
            job_key,
            ProviderInstallProgress {
                key: extra_providers::install_job_key(&request.key),
                provider: request.key.provider,
                product_id: request.key.product_id.clone(),
                state: "installing".to_string(),
                title: request.record.title.clone(),
                percent: Some(0.0),
                stage: String::new(),
                speed: None,
                eta: None,
                written: None,
                total: None,
            },
        );
        self.set_record_state(
            &request.key,
            if request.repair {
                InstallState::Repairing
            } else if request.update {
                InstallState::Updating
            } else {
                InstallState::Installing
            },
        );
        self.jobs.provider_install(request);
    }

    pub fn pause_provider_queue(&mut self) {
        self.provider_queue_paused = true;
    }

    pub fn resume_provider_queue(&mut self) {
        self.provider_queue_paused = false;
        self.pump_provider_queue();
    }

    pub fn clear_finished_queue(&mut self) {
        self.provider_queue_open = false;
    }

    /// Retire une demande encore en attente (pas le téléchargement actif).
    pub fn remove_queued_provider(&mut self, key: &ProviderGameKey) {
        let before = self.provider_queue.len();
        self.provider_queue.retain(|request| &request.key != key);
        if self.provider_queue.len() == before {
            return;
        }
        let job_key = extra_providers::install_job_key(key);
        if self
            .provider_progress
            .get(&job_key)
            .is_some_and(|p| p.state == "installing")
        {
            self.provider_progress.remove(&job_key);
        }
        let installed = self
            .provider_record(key)
            .is_some_and(|record| record.install_path.as_deref().is_some_and(Path::is_dir));
        self.set_record_state(
            key,
            if installed {
                InstallState::Installed
            } else {
                InstallState::NotInstalled
            },
        );
    }

    /// Annule le téléchargement actif ou retire la demande en attente.
    pub fn cancel_provider_install(&mut self, key: &ProviderGameKey) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let job_key = extra_providers::install_job_key(key);
        if self.provider_active == job_key {
            self.jobs.provider_cancel(key.clone());
        } else {
            self.remove_queued_provider(key);
            self.toast(tr("pv.cancelled"), false);
        }
    }

    /// Exécute une action « Installer / Mettre à jour / Réparer / Désinstaller »
    /// sur un jeu de boutique (menu de la fiche et de Mes jeux).
    pub fn provider_primary_action(&mut self, key: &ProviderGameKey) {
        let Some(record) = self.provider_record(key) else {
            return;
        };
        let job_key = extra_providers::install_job_key(key);
        let busy = self.provider_active == job_key
            || self
                .provider_progress
                .get(&job_key)
                .is_some_and(|progress| progress.state == "installing")
            || self
                .library
                .provider_library
                .games
                .iter()
                .find(|game| &game.key == key)
                .is_some_and(|game| {
                    matches!(
                        game.install_state,
                        InstallState::Installing | InstallState::Updating | InstallState::Repairing
                    )
                });
        if record.install_state == InstallState::Installed {
            if let Some(record) = self.provider_record(key) {
                self.open_provider_game(&record);
            }
            return;
        }
        if busy {
            if let Some(record) = self.provider_record(key) {
                self.provider_queue_open = true;
                let _ = record;
            }
            return;
        }
        if record.key.provider == Provider::Steam {
            self.open_provider_install(key, false);
            return;
        }
        self.open_provider_install(key, false);
    }

    pub fn check_provider_updates(&mut self) {
        let records: Vec<ProviderGame> = self
            .library
            .provider_library
            .games
            .iter()
            .filter(|record| {
                matches!(record.key.provider, Provider::Epic | Provider::Gog)
                    && record.install_state == InstallState::Installed
            })
            .cloned()
            .collect();
        if records.is_empty() {
            self.provider_updates_checked = true;
            self.toast(tr("mygames.noUpdates"), false);
            return;
        }
        self.toast(tr("mygames.checkingUpdates"), false);
        self.jobs.provider_check_updates(records);
    }

    /// Demande les couvertures manquantes des jeux de boutique visibles.
    pub fn ensure_mygames_covers(&mut self) {
        if self.demo || self.provider_covers_busy {
            return;
        }
        let mut records = Vec::new();
        for record in &self.library.provider_library.games {
            if covers::cached(&record.key).is_some() {
                continue;
            }
            if record.key.provider == Provider::Steam {
                continue;
            }
            let job_key = extra_providers::install_job_key(&record.key);
            if self.provider_covers_asked.contains(&job_key) {
                continue;
            }
            records.push(record.clone());
            if records.len() >= 16 {
                break;
            }
        }
        if records.is_empty() {
            return;
        }
        for record in &records {
            self.provider_covers_asked
                .insert(extra_providers::install_job_key(&record.key));
        }
        self.provider_covers_busy = true;
        self.jobs.provider_ensure_covers(records);
    }

    pub fn ensure_overlay_status(&mut self) {
        if self.overlay_status.is_none() && !self.overlay_loading {
            self.overlay_loading = true;
            self.jobs.epic_overlay_status();
        }
    }

    pub fn install_epic_overlay(&mut self) {
        if self.overlay_busy {
            return;
        }
        self.overlay_busy = true;
        self.jobs.epic_overlay_install();
    }

    /// Installe un jeu de boutique (confirmation) ou demande la désinstallation.
    pub fn uninstall_provider(&mut self, key: &ProviderGameKey) {
        let job_key = extra_providers::install_job_key(key);
        if self.provider_active == job_key
            || self
                .provider_progress
                .get(&job_key)
                .is_some_and(|p| p.state == "installing")
        {
            self.toast(tr("pv.busyUninstall"), true);
            return;
        }
        if let Some(record) = self.provider_record(key) {
            if let Some(id) = record.quark_game_id.as_deref()
                && (self.running.contains_key(id) || self.launching.contains(id))
            {
                self.toast(tr("pv.runningUninstall"), true);
                return;
            }
            if let Some(path) = &record.install_path
                && self.running.values().any(|run| run.name == record.title)
            {
                let _ = path;
            }
        }
        self.jobs
            .provider_uninstall(self.library.clone(), key.clone());
    }

    fn progress_patch(&mut self, progress: ProviderInstallProgress) {
        let key = progress.key.clone();
        let finished = progress.state != "installing";
        self.provider_progress.insert(key.clone(), progress);
        if finished {
            let _ = key;
        }
    }

    pub fn on_provider_event(&mut self, event: ProviderEvent) {
        match event {
            ProviderEvent::InstallInfo { key, result } => {
                if let Some(Modal::ProviderInstall(state)) = self.modal.as_mut()
                    && state.key == key
                {
                    state.info_loading = false;
                    if let Ok(info) = &result {
                        if state.destination.trim().is_empty() {
                            state.destination = info.destination.clone();
                        }
                        if state.language.trim().is_empty() {
                            state.language = info.language.clone();
                        }
                        if state.dlcs.is_none() && !state.update {
                            state.dlcs = Some(info.dlcs.iter().map(|dlc| dlc.id.clone()).collect());
                        }
                    }
                    state.info = Some(result);
                } else if let Ok(info) = &result {
                    // Evénement arrivé après fermeture de la boîte : ignoré.
                    let _ = info;
                }
            }
            ProviderEvent::Progress(progress) => self.progress_patch(progress),
            ProviderEvent::InstallDone {
                key,
                title,
                repair,
                update,
                result,
            } => {
                let job_key = extra_providers::install_job_key(&key);
                if self.provider_active == job_key {
                    self.provider_active.clear();
                }
                match result {
                    Ok(ProviderInstallOutcome { record, note }) => {
                        self.replace_provider_record(record);
                        let linked = extra_providers::adopt_provider_game(&mut self.library, &key);
                        match linked {
                            Ok(game_id) => {
                                self.mark_dirty();
                                let _ = self.save_now();
                                let message = tf(
                                    if repair {
                                        "pv.repairDone"
                                    } else if update {
                                        "pv.updateDone"
                                    } else {
                                        "pv.installDone"
                                    },
                                    &[("name", &title)],
                                );
                                self.toast(message, false);
                                if let Some(note) = note {
                                    self.toast(note, false);
                                }
                                extra_cloud::sync_after_install(
                                    &self.jobs,
                                    &self.library,
                                    &game_id,
                                );
                            }
                            Err(error) => {
                                self.mark_dirty();
                                let _ = self.save_now();
                                self.toast(format!("{} : {error}", tr("toast.error")), true);
                            }
                        }
                    }
                    Err(error) => {
                        let installed = self.provider_record(&key).is_some_and(|record| {
                            record.install_path.as_deref().is_some_and(Path::is_dir)
                        });
                        self.set_record_state(
                            &key,
                            if installed {
                                InstallState::Installed
                            } else {
                                InstallState::Failed
                            },
                        );
                        let _ = self.save_now();
                        if error.contains("déjà en cours") && !self.provider_queue.is_empty() {
                            self.toast(error, true);
                        } else {
                            self.toast(format!("{} : {error}", tr("toast.error")), true);
                        }
                    }
                }
                self.pump_provider_queue();
            }
            ProviderEvent::Updates { result } => {
                self.provider_updates_checked = true;
                match result {
                    Ok(updates) => {
                        self.provider_updates.clear();
                        for update in updates {
                            self.provider_updates
                                .insert(extra_providers::install_job_key(&update.key), update);
                        }
                        let count = self.provider_updates.len();
                        if count == 0 {
                            self.toast(tr("mygames.noUpdates"), false);
                        } else {
                            self.toast(
                                tf("mygames.updatesFound", &[("n", &count.to_string())]),
                                false,
                            );
                        }
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            ProviderEvent::Uninstalled {
                key,
                linked_game_id,
                result,
            } => match result {
                Ok(record) => {
                    self.replace_provider_record(record);
                    extra_providers::unlink_provider_games(
                        &mut self.library,
                        &key,
                        linked_game_id.as_deref(),
                    );
                    self.provider_updates
                        .remove(&extra_providers::install_job_key(&key));
                    self.mark_dirty();
                    let _ = self.save_now();
                    self.toast(tr("pv.uninstalled"), false);
                }
                Err(error) => {
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
                }
            },
            ProviderEvent::Covers { updates } => {
                self.provider_covers_busy = false;
                let mut changed = false;
                for update in updates {
                    if let Some(url) = update.cover_url
                        && let Some(record) = self
                            .library
                            .provider_library
                            .games
                            .iter_mut()
                            .find(|game| game.key == update.key)
                        && record.cover_url.as_deref() != Some(url.as_str())
                    {
                        record.cover_url = Some(url);
                        changed = true;
                    }
                }
                if changed {
                    self.mark_dirty();
                }
            }
            ProviderEvent::CredentialsTested {
                provider: _,
                result,
            } => {
                self.provider_creds_testing = false;
                self.provider_test_result = Some(result.clone());
                match result {
                    Ok(message) => self.toast(message, false),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            ProviderEvent::CredentialsSaved { provider, result } => {
                self.provider_creds_testing = false;
                match result {
                    Ok(()) => {
                        self.toast(tr("pv.saved"), false);
                        if provider == Provider::Itch {
                            self.sync_all_providers();
                        }
                    }
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            ProviderEvent::OverlayStatus(status) => {
                self.overlay_loading = false;
                self.overlay_status = Some(status);
            }
            ProviderEvent::OverlayInstalled { result } => {
                self.overlay_busy = false;
                match result {
                    Ok(status) => {
                        self.overlay_status = Some(status);
                        self.toast(tr("pv.overlayInstalled"), false);
                    }
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            ProviderEvent::Cancelled { key, result } => match result {
                Ok(()) => {
                    self.toast(tr("pv.cancelling"), false);
                }
                Err(error) => {
                    let _ = key;
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
                }
            },
        }
    }

    // -----------------------------------------------------------------------
    // Cloud des sauvegardes
    // -----------------------------------------------------------------------

    pub fn open_cloud_conflict(&mut self, game_id: String, job: CloudJob, message: String) {
        self.conflict_job = Some(job.clone());
        self.conflict_game = Some(game_id.clone());
        self.conflict_message = message.clone();
        self.modal = Some(Modal::CloudConflict(CloudConflictState {
            game_id,
            job,
            message,
        }));
    }

    pub fn cloud_sync_now(&mut self, game_id: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(job) = extra_cloud::cloud_job(&self.library, game_id) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.cloud_busy = true;
        }
        self.cloud_jobs.insert(game_id.to_string(), job.clone());
        self.jobs.cloud_sync(game_id.to_string(), job);
    }

    pub fn refresh_cloud_panels(&mut self, game_id: &str) {
        if self.demo {
            if let Some(detail) = self.detail.as_mut()
                && detail.game_id == game_id
            {
                detail.cloud_journal = Some(Vec::new());
                detail.cloud_snapshots = Some(Vec::new());
                detail.cloud_busy = false;
            }
            return;
        }
        self.jobs.cloud_journal(game_id.to_string());
        self.jobs.cloud_snapshots(game_id.to_string());
    }

    pub fn load_cloud_panels_if_available(&mut self, game_id: &str) {
        let linked = self.library.provider_library.games.iter().any(|record| {
            record.quark_game_id.as_deref() == Some(game_id)
                && matches!(record.key.provider, Provider::Gog | Provider::Epic)
        });
        if self.active_provider_record(game_id).is_none() && !linked {
            return;
        }
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.cloud_busy = false;
        }
        self.refresh_cloud_panels(game_id);
    }

    pub fn resolve_cloud_conflict(&mut self, choice: &str) {
        let Some(Modal::CloudConflict(state)) = self.modal.take() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == state.game_id
        {
            detail.cloud_busy = true;
        }
        self.cloud_jobs
            .insert(state.game_id.clone(), state.job.clone());
        self.conflict_job = None;
        self.jobs
            .cloud_conflict_resolve(state.game_id, state.job, choice.to_string());
    }

    pub fn request_restore_cloud_snapshot(&mut self, game_id: &str, snapshot_id: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.request_confirm(ConfirmState {
            title: tr("cloud.restore").to_string(),
            body: tr("cloud.restoreBody").to_string(),
            confirm_label: tr("cloud.restore").to_string(),
            danger: true,
            action: crate::app::ConfirmAction::RestoreCloudSnapshot {
                game_id: game_id.to_string(),
                snapshot_id: snapshot_id.to_string(),
            },
        });
    }

    pub fn restore_cloud_snapshot(&mut self, game_id: &str, snapshot_id: &str) {
        let Some(job) = extra_cloud::cloud_job(&self.library, game_id) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.cloud_busy = true;
        }
        self.cloud_jobs.insert(game_id.to_string(), job.clone());
        self.jobs
            .cloud_snapshot_restore(game_id.to_string(), job, snapshot_id.to_string());
    }

    fn cloud_success(&mut self, game_id: &str, outcome: extra_cloud::CloudSyncOutcome) {
        let job = self
            .cloud_jobs
            .remove(game_id)
            .or_else(|| self.conflict_job.take());
        if let Some(job) = job
            && extra_cloud::apply_sync_success(
                &mut self.library,
                game_id,
                &job.record.key,
                outcome.timestamp,
            )
        {
            self.mark_dirty();
            let _ = self.save_now();
        }
        self.toast(outcome.message, false);
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.cloud_busy = false;
        }
        self.refresh_cloud_panels(game_id);
    }

    fn cloud_failure(&mut self, game_id: &str, error: String, allow_conflict: bool) {
        let job = self
            .cloud_jobs
            .remove(game_id)
            .or_else(|| extra_cloud::cloud_job(&self.library, game_id));
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.cloud_busy = false;
        }
        if allow_conflict
            && error.to_lowercase().contains("conflit")
            && let Some(job) = job
        {
            self.open_cloud_conflict(game_id.to_string(), job, error);
            return;
        }
        self.toast(format!("{} : {error}", tr("toast.error")), true);
    }

    pub fn on_cloud_event(&mut self, event: CloudEvent) {
        match event {
            CloudEvent::SyncDone { game_id, result } => match result {
                Ok(outcome) => self.cloud_success(&game_id, outcome),
                Err(error) => self.cloud_failure(&game_id, error, true),
            },
            CloudEvent::ConflictResolved { game_id, result } => match result {
                Ok(outcome) => self.cloud_success(&game_id, outcome),
                Err(error) => self.cloud_failure(&game_id, error, false),
            },
            CloudEvent::Journal { game_id, entries } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.cloud_journal = Some(entries);
                }
            }
            CloudEvent::Snapshots { game_id, snapshots } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.cloud_snapshots = Some(snapshots);
                }
            }
            CloudEvent::SnapshotRestored { game_id, result } => match result {
                Ok(outcome) => {
                    let job = self.cloud_jobs.remove(&game_id);
                    if let Some(job) = job
                        && extra_cloud::apply_snapshot_restored(
                            &mut self.library,
                            &game_id,
                            &job.record.key,
                        )
                    {
                        self.mark_dirty();
                        let _ = self.save_now();
                    }
                    self.toast(outcome.message, false);
                    if let Some(detail) = self.detail.as_mut()
                        && detail.game_id == game_id
                    {
                        detail.cloud_busy = false;
                    }
                    self.refresh_cloud_panels(&game_id);
                }
                Err(error) => self.cloud_failure(&game_id, error, false),
            },
            CloudEvent::BackgroundSync { game_id, result } => match result {
                Ok(outcome) => {
                    if let Some(record) = self
                        .library
                        .provider_library
                        .games
                        .iter()
                        .find(|game| game.quark_game_id.as_deref() == Some(game_id.as_str()))
                        .map(|game| game.key.clone())
                        && extra_cloud::apply_sync_success(
                            &mut self.library,
                            &game_id,
                            &record,
                            outcome.timestamp,
                        )
                    {
                        self.mark_dirty();
                        let _ = self.save_now();
                    }
                    if let Some(detail) = self.detail.as_mut()
                        && detail.game_id == game_id
                    {
                        self.refresh_cloud_panels(&game_id);
                    }
                }
                Err(error) => {
                    if error.to_lowercase().contains("conflit") {
                        if let Some(job) = extra_cloud::cloud_job(&self.library, &game_id) {
                            self.open_cloud_conflict(game_id, job, error);
                        }
                    } else {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            },
            CloudEvent::Notice { message, error } => self.toast(message, error),
        }
    }

    // -----------------------------------------------------------------------
    // Dossier de sauvegarde (détection et choix)
    // -----------------------------------------------------------------------

    /// Enregistrement de boutique de l'installation active : celui que la
    /// synchronisation cloud utilise et que la fiche affiche.
    pub fn active_provider_record(&self, id: &str) -> Option<ProviderGame> {
        let active = self.library.get(id)?.active_installation()?;
        let provider = active.provider?;
        let product_id = active.product_id.as_deref()?;
        self.library
            .provider_library
            .games
            .iter()
            .find(|record| {
                record.key.provider == provider
                    && record.key.product_id == product_id
                    && record.install_state == InstallState::Installed
                    && record
                        .install_path
                        .as_ref()
                        .is_some_and(|path| path.is_dir())
            })
            .cloned()
    }

    pub fn open_save_path_modal(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id) else {
            return;
        };
        let Some(record) = self.active_provider_record(game_id) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let settings = self.library.settings.clone();
        let prefix = game.wine_prefix_path(&settings);
        let prefix_missing = !prefix.join("drive_c").is_dir();
        let current =
            cloud_saves::save_path_for(Some(game), &record).map(|path| path.display().to_string());
        let candidates = if prefix_missing {
            Vec::new()
        } else {
            let presets =
                gog_saves::load_presets(&config::config_dir().join("gog-save-presets.json"));
            gog_saves::candidates(
                &game.name,
                &prefix,
                current.as_deref().map(Path::new),
                &presets,
            )
            .into_iter()
            .map(|candidate| {
                let label = candidate
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| candidate.path.display().to_string());
                (label, candidate.path.display().to_string())
            })
            .collect()
        };
        let message = prefix_missing.then(|| tr("saves.prefixMissing").to_string());
        self.modal = Some(Modal::SavePath(SavePathState {
            game_id: game_id.to_string(),
            name: game.name.clone(),
            input: current.clone().unwrap_or_default(),
            current,
            candidates,
            message,
            prefix_missing,
        }));
    }

    pub fn apply_save_path(&mut self, game_id: &str, raw: &str) {
        let expanded = config::expand_tilde(raw.trim());
        let path = match cloud_saves::validate_save_path(Path::new(&expanded)) {
            Ok(path) => path,
            Err(error) => {
                if let Some(Modal::SavePath(state)) = self.modal.as_mut() {
                    state.message = Some(format!("{} : {error}", tr("toast.error")));
                }
                return;
            }
        };
        let Some(key) = self
            .active_provider_record(game_id)
            .map(|record| record.key)
        else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let previous = self
            .library
            .installation_for_provider_mut(game_id, &key)
            .and_then(|installation| installation.save_path.replace(path.display().to_string()));
        if let Some(installation) = self.library.installation_for_provider_mut(game_id, &key) {
            installation.save_sync_ts = None;
        }
        if let Some(previous) = previous.map(PathBuf::from)
            && let Some(record) = self
                .library
                .provider_library
                .games
                .iter_mut()
                .find(|record| record.quark_game_id.as_deref() == Some(game_id))
        {
            record
                .custom_save_paths
                .retain(|candidate| candidate != &previous);
        }
        self.mark_dirty();
        let _ = self.save_now();
        self.modal = None;
        self.toast(tr("toast.saved"), false);
    }

    pub fn clear_save_path(&mut self, game_id: &str) {
        let Some(key) = self
            .active_provider_record(game_id)
            .map(|record| record.key)
        else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let saved = self
            .library
            .installation_for_provider_mut(game_id, &key)
            .and_then(|installation| installation.save_path.take())
            .map(PathBuf::from);
        if let Some(saved) = &saved
            && let Some(record) = self
                .library
                .provider_library
                .games
                .iter_mut()
                .find(|record| record.quark_game_id.as_deref() == Some(game_id))
        {
            record.custom_save_paths.retain(|path| path != saved);
        }
        self.mark_dirty();
        let _ = self.save_now();
        self.modal = None;
        self.toast(tr("toast.saved"), false);
    }
}
