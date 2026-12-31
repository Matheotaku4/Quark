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
use quark::download_queue::{
    CancelOutcome, DownloadQueue, FinishOutcome, PauseOutcome, QueueEntry, QueueState,
    RESTART_PUMP_MS,
};
use quark::gog_saves;
use quark::providers::{
    cloud_saves, covers,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
        self.save_background();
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
        let entry = QueueEntry {
            provider: key.provider,
            product_id: key.product_id.clone(),
            title: record.title.clone(),
            destination,
            steam_app_id: (key.provider == Provider::Steam)
                .then(|| key.product_id.parse::<u32>().ok())
                .flatten(),
            update,
            repair,
            language,
            dlcs,
            priority: 0,
            state: QueueState::Queued,
            error: String::new(),
            added_at: config::now_ts(),
            started_at: None,
        };
        self.provider_queue.enqueue(entry);
        let Some(stored) = self.provider_queue.get(key.provider, &key.product_id) else {
            self.toast(tr("toast.error"), true);
            return;
        };
        let active = stored.is_active();
        if !active {
            self.set_record_state(&key, InstallState::Queued);
        }
        self.save_download_queue();
        self.toast(
            tr(if repair {
                "pv.repairQueued"
            } else {
                "pv.queuedToast"
            }),
            false,
        );
        self.pump_provider_queue();
    }

    fn save_download_queue(&mut self) {
        if self.demo {
            return;
        }
        if let Err(error) = self.provider_queue.save() {
            if !self.queue_save_failed {
                self.queue_save_failed = true;
                self.toast(format!("{} : {error}", tr("toast.error")), true);
            }
        } else {
            self.queue_save_failed = false;
        }
    }

    /// Charge la file persistante au démarrage et remet en attente les entrées
    /// restées actives après une fermeture brutale.
    pub fn load_download_queue(&mut self) {
        if self.demo {
            return;
        }
        let mut queue = DownloadQueue::load();
        let rewritten = queue.resume_after_restart();
        self.provider_queue = queue;
        self.sync_provider_queue_records();
        let has_queued = self
            .provider_queue
            .entries()
            .iter()
            .any(|entry| entry.state == QueueState::Queued);
        if has_queued {
            self.provider_pump_at = Some(Instant::now() + Duration::from_millis(RESTART_PUMP_MS));
        }
        if rewritten {
            self.save_download_queue();
        }
    }

    /// Aligne l'état affiché des fiches de boutique sur la file chargée.
    pub fn sync_provider_queue_records(&mut self) {
        let entries = self.provider_queue.entries().to_vec();
        let mut changed = false;
        for entry in entries {
            let Some(record) = self
                .library
                .provider_library
                .games
                .iter_mut()
                .find(|record| {
                    record.key.provider == entry.provider
                        && record.key.product_id == entry.product_id
                })
            else {
                continue;
            };
            let installed = record.install_path.as_deref().is_some_and(Path::is_dir);
            let target = match entry.state {
                QueueState::Queued => InstallState::Queued,
                QueueState::Running | QueueState::Pausing => InstallState::Installing,
                QueueState::Paused => {
                    if installed {
                        InstallState::Installed
                    } else {
                        InstallState::NotInstalled
                    }
                }
                QueueState::Failed => {
                    if installed {
                        InstallState::Installed
                    } else {
                        InstallState::Failed
                    }
                }
                QueueState::Done => {
                    if installed {
                        InstallState::Installed
                    } else {
                        record.install_state
                    }
                }
            };
            if record.install_state != target {
                record.install_state = target;
                changed = true;
            }
        }
        if changed {
            self.mark_dirty();
        }
    }

    /// Démarre la file une fois le délai de reprise écoulé (appelé par `tick`).
    pub fn queue_tick(&mut self) {
        if let Some(due) = self.provider_pump_at
            && Instant::now() >= due
        {
            self.provider_pump_at = None;
            self.pump_provider_queue();
        }
    }

    fn provider_installed(&self, key: &ProviderGameKey) -> bool {
        self.provider_record(key)
            .is_some_and(|record| record.install_path.as_deref().is_some_and(Path::is_dir))
    }

    /// Démarre la demande la plus prioritaire si aucun téléchargement n'est
    /// actif. La demande d'installation est reconstruite depuis la fiche et les
    /// réglages courants.
    pub fn pump_provider_queue(&mut self) {
        if !self.provider_active.is_empty() || self.provider_queue.is_busy() {
            return;
        }
        loop {
            let Some(entry) = self.provider_queue.start_next(config::now_ts()) else {
                return;
            };
            self.provider_pump_at = None;
            let key = ProviderGameKey {
                provider: entry.provider,
                product_id: entry.product_id.clone(),
            };
            let Some(record) = self.provider_record(&key) else {
                self.provider_queue.finish(
                    entry.provider,
                    &entry.product_id,
                    Err(tr("pv.installFailed").to_string()),
                );
                self.save_download_queue();
                continue;
            };
            let request = ProviderInstallRequest {
                key: key.clone(),
                record: record.clone(),
                settings: self.library.settings.clone(),
                destination: entry.destination.clone(),
                update: entry.update,
                repair: entry.repair,
                language: entry.language.clone(),
                dlcs: entry.dlcs.clone(),
            };
            let job_key = extra_providers::install_job_key(&key);
            self.provider_active = job_key.clone();
            self.provider_progress.insert(
                job_key.clone(),
                ProviderInstallProgress {
                    key: job_key,
                    provider: entry.provider,
                    product_id: entry.product_id.clone(),
                    state: "installing".to_string(),
                    title: record.title.clone(),
                    percent: Some(0.0),
                    stage: String::new(),
                    speed: None,
                    eta: None,
                    written: None,
                    total: None,
                },
            );
            self.set_record_state(
                &key,
                if entry.repair {
                    InstallState::Repairing
                } else if entry.update {
                    InstallState::Updating
                } else {
                    InstallState::Installing
                },
            );
            self.save_download_queue();
            self.jobs.provider_install(request);
            return;
        }
    }

    /// Pause par entrée : un téléchargement actif est annulé puis rangé en
    /// pause à sa fin ; une entrée en attente ou en échec passe en pause.
    pub fn pause_provider_entry(&mut self, key: &ProviderGameKey) {
        match self.provider_queue.pause(key.provider, &key.product_id) {
            PauseOutcome::CancelRunning => {
                self.save_download_queue();
                self.jobs.provider_cancel(key.clone());
            }
            PauseOutcome::Paused => {
                self.save_download_queue();
                let installed = self.provider_installed(key);
                self.set_record_state(
                    key,
                    if installed {
                        InstallState::Installed
                    } else {
                        InstallState::NotInstalled
                    },
                );
                self.save_background();
            }
            PauseOutcome::Unchanged => {}
        }
    }

    /// Reprend une entrée en pause ou réessaie une entrée en échec.
    pub fn resume_provider_entry(&mut self, key: &ProviderGameKey) {
        if !self.provider_queue.resume(key.provider, &key.product_id) {
            return;
        }
        self.set_record_state(key, InstallState::Queued);
        self.save_download_queue();
        self.pump_provider_queue();
    }

    /// Change la priorité d'une entrée (-10 à 10) et relance la file si elle
    /// était libre.
    pub fn bump_provider_priority(&mut self, key: &ProviderGameKey, delta: i32) {
        if self
            .provider_queue
            .bump(key.provider, &key.product_id, delta)
            .is_some()
        {
            self.save_download_queue();
            self.provider_pump_at = None;
            self.pump_provider_queue();
        }
    }

    /// Ferme uniquement la ligne terminée demandée.
    pub fn dismiss_provider_entry(&mut self, key: &ProviderGameKey) {
        if self.provider_queue.dismiss(key.provider, &key.product_id) {
            self.save_download_queue();
        }
    }

    /// Efface toutes les lignes terminées.
    #[allow(dead_code)]
    pub fn clear_finished_queue(&mut self) {
        if self.provider_queue.clear_done() {
            self.save_download_queue();
        }
    }

    /// Annule le téléchargement actif ou retire la demande en attente.
    pub fn cancel_provider_install(&mut self, key: &ProviderGameKey) {
        match self.provider_queue.cancel(key.provider, &key.product_id) {
            CancelOutcome::CancelledRunning => {
                self.save_download_queue();
                self.jobs.provider_cancel(key.clone());
            }
            CancelOutcome::Removed => {
                self.save_download_queue();
                let installed = self.provider_installed(key);
                self.set_record_state(
                    key,
                    if installed {
                        InstallState::Installed
                    } else {
                        InstallState::NotInstalled
                    },
                );
                self.save_background();
                self.toast(tr("pv.cancelled"), false);
            }
            CancelOutcome::Missing => {
                if self.demo {
                    self.toast(tr("toast.demoDisabled"), false);
                    return;
                }
                let job_key = extra_providers::install_job_key(key);
                if self.provider_active == job_key {
                    self.jobs.provider_cancel(key.clone());
                    self.toast(tr("pv.cancelled"), false);
                }
            }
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
                        InstallState::Queued
                            | InstallState::Installing
                            | InstallState::Updating
                            | InstallState::Repairing
                    )
                });
        if record.install_state == InstallState::Installed {
            if let Some(record) = self.provider_record(key) {
                self.open_provider_game(&record);
            }
            return;
        }
        if busy {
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

    /// Demande les couvertures manquantes des jeux de boutique visibles
    /// (`order` : indices dans `provider_library.games`, tous les jeux de la
    /// vue étant affichés). Seize demandes au plus par passage.
    pub fn ensure_mygames_covers(&mut self, order: &[usize]) {
        if self.demo || self.provider_covers_busy || self.provider_covers_scanned == order {
            return;
        }
        let mut records = Vec::new();
        let mut complete = true;
        for &index in order {
            let Some(record) = self.library.provider_library.games.get(index) else {
                continue;
            };
            if record.key.provider == Provider::Steam {
                continue;
            }
            let job_key = extra_providers::install_job_key(&record.key);
            // Une clé déjà vue (couverture présente ou téléchargement
            // demandé) ne refait pas de stat disque à chaque image.
            if self.provider_covers_asked.contains(&job_key) {
                continue;
            }
            if covers::cached(&record.key).is_some() {
                self.provider_covers_asked.insert(job_key);
                continue;
            }
            records.push(record.clone());
            if records.len() >= 16 {
                complete = false;
                break;
            }
        }
        // Ordre entièrement passé en revue (moins de seize demandes restantes) :
        // les images suivantes n'ont plus à refaire ces recherches et ces
        // allocations tant que la liste affichée ne change pas.
        if complete {
            self.provider_covers_scanned = order.to_vec();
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
        if let Some(record) = self.provider_record(key)
            && let Some(id) = record.quark_game_id.as_deref()
            && (self.running.contains_key(id) || self.launching.contains(id))
        {
            self.toast(tr("pv.runningUninstall"), true);
            return;
        }
        self.jobs
            .provider_uninstall(self.library.clone(), key.clone());
    }

    fn progress_patch(&mut self, mut progress: ProviderInstallProgress) {
        // Comme Tauri (`providerProgress`), la vitesse et l'ETA sont déduites
        // des octets écrits entre deux relevés quand la boutique ne les donne
        // pas (itch.io). Un relevé trop rapproché conserve le précédent.
        let now = Instant::now();
        let previous = self.provider_rates.get(&progress.key).cloned();
        let mut speed = progress
            .speed
            .clone()
            .filter(|value| !value.trim().is_empty());
        let mut eta = progress
            .eta
            .clone()
            .filter(|value| !value.trim().is_empty());
        let mut sample_due = true;
        if let Some(prev) = &previous {
            let elapsed = now.saturating_duration_since(prev.at).as_secs_f64();
            if elapsed < 0.1 {
                sample_due = false;
            } else if elapsed < 30.0
                && let (Some(written), Some(prev_written)) = (progress.written, prev.written)
            {
                let delta = written.saturating_sub(prev_written);
                if delta > 0 {
                    let rate = delta as f64 / elapsed;
                    if speed.is_none() {
                        speed = Some(crate::app::rate_text(rate));
                    }
                    if eta.is_none()
                        && let Some(total) = progress.total
                        && total > written
                    {
                        eta = Some(crate::app::eta_text((total - written) as f64 / rate));
                    }
                }
            }
        }
        if progress.state == "installing" {
            if speed.is_none() {
                speed = previous.as_ref().and_then(|prev| prev.speed.clone());
            }
            if eta.is_none() {
                eta = previous.as_ref().and_then(|prev| prev.eta.clone());
            }
        }
        progress.speed = speed.clone();
        progress.eta = eta.clone();
        if sample_due {
            self.provider_rates.insert(
                progress.key.clone(),
                crate::app::ProviderRate {
                    at: now,
                    written: progress.written,
                    speed,
                    eta,
                },
            );
        } else if let Some(prev) = self.provider_rates.get_mut(&progress.key) {
            prev.speed = speed;
            prev.eta = eta;
        }
        self.provider_progress
            .insert(progress.key.clone(), progress);
    }

    #[allow(clippy::too_many_arguments)]
    fn on_provider_install_ok(
        &mut self,
        key: &ProviderGameKey,
        title: String,
        repair: bool,
        update: bool,
        record: ProviderGame,
        note: Option<String>,
        steam_app_id: Option<u32>,
    ) {
        self.replace_provider_record(record);
        let linked = extra_providers::adopt_provider_game(&mut self.library, key);
        match linked {
            Ok(game_id) => {
                // Comme Tauri : après une installation réussie (pas une
                // réparation), l'AppID Steam choisi pour l'entrée est lié à
                // la fiche Quark adoptée, puis la fiche Steam est chargée.
                let mut linked_app = None;
                if !repair
                    && let Some(app_id) = steam_app_id
                    && let Some(game) = self.library.get_mut(&game_id)
                    && game.steam_app_id != Some(app_id)
                {
                    game.steam_app_id = Some(app_id);
                    linked_app = Some(app_id);
                }
                self.mark_dirty();
                self.save_background();
                if let Some(app_id) = linked_app
                    && let Some(game) = self.library.get(&game_id).cloned()
                {
                    self.jobs.game_link_steam(
                        game_id.clone(),
                        game,
                        app_id,
                        self.library.settings.clone(),
                    );
                }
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
                extra_cloud::sync_after_install(&self.jobs, &self.library, &game_id);
            }
            Err(error) => {
                self.mark_dirty();
                self.save_background();
                self.toast(format!("{} : {error}", tr("toast.error")), true);
            }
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
                }
            }
            ProviderEvent::Progress(progress) => self.progress_patch(progress),
            ProviderEvent::SpaceAlert { free, threshold } => {
                let free_text = quark::disk::format_bytes(free);
                let threshold_text = quark::disk::format_bytes(threshold);
                self.toast(
                    tf(
                        "storage.lowDownload",
                        &[("free", &free_text), ("threshold", &threshold_text)],
                    ),
                    false,
                );
            }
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
                // La progression et le débit ne servent qu'aux transferts en
                // cours : les garder vidait le chemin rapide de « Mes jeux »
                // pour toute la session et faisait grossir les tables.
                self.provider_progress.remove(&job_key);
                self.provider_rates.remove(&job_key);
                let steam_app_id = self
                    .provider_queue
                    .get(key.provider, &key.product_id)
                    .and_then(|entry| entry.steam_app_id);
                let outcome = self.provider_queue.finish(
                    key.provider,
                    &key.product_id,
                    result.as_ref().map(|_| ()).map_err(|error| error.clone()),
                );
                match result {
                    Ok(ProviderInstallOutcome { record, note }) => {
                        self.on_provider_install_ok(
                            &key,
                            title,
                            repair,
                            update,
                            record,
                            note,
                            steam_app_id,
                        );
                        if outcome.is_some() {
                            self.save_download_queue();
                        }
                    }
                    Err(error) => {
                        let installed = self.provider_installed(&key);
                        match outcome {
                            Some(FinishOutcome::Paused) => {
                                // Pause demandée : pas d'erreur, la fiche revient à
                                // son état réel.
                                self.set_record_state(
                                    &key,
                                    if installed {
                                        InstallState::Installed
                                    } else {
                                        InstallState::NotInstalled
                                    },
                                );
                                self.save_background();
                                self.save_download_queue();
                            }
                            Some(FinishOutcome::Failed) => {
                                self.set_record_state(
                                    &key,
                                    if installed {
                                        InstallState::Installed
                                    } else {
                                        InstallState::Failed
                                    },
                                );
                                self.save_background();
                                self.toast(format!("{} : {error}", tr("toast.error")), true);
                                self.save_download_queue();
                            }
                            _ => {
                                // Entrée retirée pendant le téléchargement
                                // (annulation) : remettre la fiche dans son état
                                // réel, sans message d'erreur.
                                self.set_record_state(
                                    &key,
                                    if installed {
                                        InstallState::Installed
                                    } else {
                                        InstallState::NotInstalled
                                    },
                                );
                                self.save_background();
                            }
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
                        self.note_backend_error(&error);
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            ProviderEvent::Uninstalled {
                key,
                linked_game_id,
                removed_paths,
                result,
            } => match result {
                Ok(record) => {
                    self.replace_provider_record(record);
                    extra_providers::unlink_provider_games(
                        &mut self.library,
                        &key,
                        linked_game_id.as_deref(),
                        &removed_paths,
                    );
                    self.provider_updates
                        .remove(&extra_providers::install_job_key(&key));
                    self.mark_dirty();
                    self.save_background();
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
                self.provider_progress
                    .remove(crate::extra_providers::OVERLAY_JOB_KEY);
                self.provider_rates
                    .remove(crate::extra_providers::OVERLAY_JOB_KEY);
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
            self.save_background();
        }
        let message = if outcome.message.trim().is_empty() {
            tr("saves.cloudDone").to_string()
        } else {
            outcome.message
        };
        self.toast(message, false);
        if let Some(detail) = self.detail.as_mut()
            && detail.game_id == game_id
        {
            detail.cloud_busy = false;
        }
        if let Some(Modal::Edit(form)) = self.modal.as_mut()
            && form.game_id == game_id
        {
            form.saves.busy = false;
            form.saves.conflict.clear();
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
            // Modale des réglages ouverte : le conflit s'affiche dans
            // l'onglet Sauvegardes, sans remplacer la modale (comme Tauri).
            if let Some(Modal::Edit(form)) = self.modal.as_mut()
                && form.game_id == game_id
            {
                form.saves.busy = false;
                form.saves.conflict = error;
                return;
            }
            self.open_cloud_conflict(game_id.to_string(), job, error);
            return;
        }
        if let Some(Modal::Edit(form)) = self.modal.as_mut()
            && form.game_id == game_id
        {
            form.saves.busy = false;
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
                Ok(outcome) => {
                    let edit_open = matches!(
                        self.modal.as_ref(),
                        Some(Modal::Edit(form)) if form.game_id == game_id
                    );
                    if edit_open {
                        if let Some(job) = self
                            .cloud_jobs
                            .remove(&game_id)
                            .or_else(|| self.conflict_job.take())
                            && extra_cloud::apply_sync_success(
                                &mut self.library,
                                &game_id,
                                &job.record.key,
                                outcome.timestamp,
                            )
                        {
                            self.mark_dirty();
                            self.save_background();
                        }
                        if let Some(detail) = self.detail.as_mut()
                            && detail.game_id == game_id
                        {
                            detail.cloud_busy = false;
                        }
                        if let Some(Modal::Edit(form)) = self.modal.as_mut()
                            && form.game_id == game_id
                        {
                            form.saves.busy = false;
                            form.saves.conflict.clear();
                        }
                        let message = match outcome.snapshot {
                            Some(snapshot) => tf("gs.conflictResolvedPath", &[("path", &snapshot)]),
                            None => tr("gs.conflictResolved").to_string(),
                        };
                        self.toast(message, false);
                        self.refresh_cloud_panels(&game_id);
                    } else {
                        self.cloud_success(&game_id, outcome);
                    }
                }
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
                        self.save_background();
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
                        self.save_background();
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
        self.save_background();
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
        self.save_background();
        self.modal = None;
        self.toast(tr("toast.saved"), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BackendEvent, Jobs};
    use std::sync::Arc;
    use std::sync::mpsc::{self, Receiver};

    fn app_for_tests() -> (App, Receiver<BackendEvent>) {
        let (tx, rx) = mpsc::channel();
        let jobs = Jobs::new(tx, Arc::new(|| {}), true);
        (App::new(true, false, jobs), rx)
    }

    fn provider_events(rx: &Receiver<BackendEvent>) -> Vec<ProviderEvent> {
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let BackendEvent::Extra(boxed) = event
                && let Ok(provider) = boxed.downcast::<ProviderEvent>()
            {
                events.push(*provider);
            }
        }
        events
    }

    fn key_of(provider: Provider, id: &str) -> ProviderGameKey {
        ProviderGameKey {
            provider,
            product_id: id.to_string(),
        }
    }

    fn install_done(events: &[ProviderEvent], key: &ProviderGameKey) -> bool {
        events
            .iter()
            .any(|event| matches!(event, ProviderEvent::InstallDone { key: k, .. } if k == key))
    }

    fn done_event(
        key: &ProviderGameKey,
        title: &str,
        update: bool,
        result: Result<ProviderInstallOutcome, String>,
    ) -> ProviderEvent {
        ProviderEvent::InstallDone {
            key: key.clone(),
            title: title.to_string(),
            repair: false,
            update,
            result,
        }
    }

    #[test]
    fn file_pause_reprise_priorite_et_reessai() {
        let (mut app, rx) = app_for_tests();
        let k1 = key_of(Provider::Epic, "demo-9");
        let k2 = key_of(Provider::Gog, "demo-10");
        let k3 = key_of(Provider::Itch, "demo-11");
        for key in [&k1, &k2, &k3] {
            assert_eq!(
                app.provider_record(key).unwrap().install_state,
                InstallState::NotInstalled
            );
        }

        // 1. Premier ajout : démarre tout de suite.
        app.enqueue_provider_action(k1.clone(), false, false, None, None, None);
        assert_eq!(
            app.provider_queue.state(k1.provider, &k1.product_id),
            Some(QueueState::Running)
        );
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k1));
        assert_eq!(
            app.provider_record(&k1).unwrap().install_state,
            InstallState::Installing
        );
        assert!(install_done(&provider_events(&rx), &k1));

        // 2. Deux autres demandes attendent ; la priorité décide de l'ordre.
        app.enqueue_provider_action(k2.clone(), false, false, None, None, None);
        app.enqueue_provider_action(k3.clone(), true, false, None, None, None);
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Queued)
        );
        assert_eq!(
            app.provider_queue.state(k3.provider, &k3.product_id),
            Some(QueueState::Queued)
        );
        assert!(provider_events(&rx).is_empty());
        // Une demande en attente est « occupée » : pas de nouvelle boîte.
        assert!(app.modal.is_none());
        app.provider_primary_action(&k2);
        assert!(app.modal.is_none());
        app.bump_provider_priority(&k3, 5);
        assert_eq!(
            app.provider_queue
                .get(Provider::Itch, "demo-11")
                .unwrap()
                .priority,
            5
        );

        // 3. Pause d'une entrée en attente, puis reprise.
        app.pause_provider_entry(&k2);
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Paused)
        );
        assert_eq!(
            app.provider_record(&k2).unwrap().install_state,
            InstallState::NotInstalled
        );
        app.resume_provider_entry(&k2);
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Queued)
        );
        assert_eq!(
            app.provider_record(&k2).unwrap().install_state,
            InstallState::Queued
        );

        // 4. Pause de l'entrée active : annulation demandée, la file attend.
        app.pause_provider_entry(&k1);
        assert_eq!(
            app.provider_queue.state(k1.provider, &k1.product_id),
            Some(QueueState::Pausing)
        );
        let events = provider_events(&rx);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProviderEvent::Cancelled { key, .. } if key == &k1))
        );
        assert_eq!(
            app.provider_record(&k1).unwrap().install_state,
            InstallState::Installing
        );
        app.pause_provider_entry(&k1);
        assert_eq!(
            app.provider_queue.state(k1.provider, &k1.product_id),
            Some(QueueState::Pausing)
        );

        // 5. Fin de l'annulation : pause sans erreur, la plus prioritaire part.
        app.on_provider_event(done_event(
            &k1,
            "Hollow Knight",
            false,
            Err("annulé".into()),
        ));
        assert_eq!(
            app.provider_queue.state(k1.provider, &k1.product_id),
            Some(QueueState::Paused)
        );
        assert!(
            app.provider_queue
                .get(k1.provider, &k1.product_id)
                .unwrap()
                .error
                .is_empty()
        );
        assert_eq!(
            app.provider_record(&k1).unwrap().install_state,
            InstallState::NotInstalled
        );
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k3));
        assert_eq!(
            app.provider_queue.state(k3.provider, &k3.product_id),
            Some(QueueState::Running)
        );
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Queued)
        );
        assert!(install_done(&provider_events(&rx), &k3));

        // 6. Échec de k3 : erreur gardée, k2 démarre, k3 peut être réessayé.
        app.on_provider_event(done_event(&k3, "Celeste", true, Err("réseau coupé".into())));
        assert_eq!(
            app.provider_queue.state(k3.provider, &k3.product_id),
            Some(QueueState::Failed)
        );
        assert_eq!(
            app.provider_queue
                .get(k3.provider, &k3.product_id)
                .unwrap()
                .error,
            "réseau coupé"
        );
        assert_eq!(
            app.provider_record(&k3).unwrap().install_state,
            InstallState::Failed
        );
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k2));
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Running)
        );
        assert!(install_done(&provider_events(&rx), &k2));
        app.resume_provider_entry(&k3);
        assert_eq!(
            app.provider_queue.state(k3.provider, &k3.product_id),
            Some(QueueState::Queued)
        );
        assert_eq!(
            app.provider_record(&k3).unwrap().install_state,
            InstallState::Queued
        );
        assert!(
            app.provider_queue
                .get(k3.provider, &k3.product_id)
                .unwrap()
                .error
                .is_empty()
        );
        // k2 tourne encore : k3 reste en attente.
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k2));

        // 7. Fin réussie de k2 : ligne terminée, k3 retente.
        let mut record = app.provider_record(&k2).unwrap();
        record.install_state = InstallState::Installed;
        let title = record.title.clone();
        app.on_provider_event(done_event(
            &k2,
            &title,
            false,
            Ok(ProviderInstallOutcome { record, note: None }),
        ));
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Done)
        );
        assert_eq!(
            app.provider_queue.state(k3.provider, &k3.product_id),
            Some(QueueState::Running)
        );
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k3));
        assert!(install_done(&provider_events(&rx), &k3));

        // La ligne terminée se ferme seule ; les autres restent.
        app.dismiss_provider_entry(&k2);
        assert!(
            app.provider_queue
                .get(k2.provider, &k2.product_id)
                .is_none()
        );
        assert_eq!(app.provider_queue.len(), 2);
        app.dismiss_provider_entry(&k1);
        assert!(
            app.provider_queue
                .get(k1.provider, &k1.product_id)
                .is_some()
        );

        // 8. Fin réussie de k3 puis effacement des lignes terminées.
        let mut record = app.provider_record(&k3).unwrap();
        record.install_state = InstallState::Installed;
        let title = record.title.clone();
        app.on_provider_event(done_event(
            &k3,
            &title,
            true,
            Ok(ProviderInstallOutcome { record, note: None }),
        ));
        assert_eq!(
            app.provider_queue.state(k3.provider, &k3.product_id),
            Some(QueueState::Done)
        );
        assert_eq!(app.provider_active, "");
        app.clear_finished_queue();
        assert!(
            app.provider_queue
                .get(k3.provider, &k3.product_id)
                .is_none()
        );
        assert_eq!(
            app.provider_queue.state(k1.provider, &k1.product_id),
            Some(QueueState::Paused)
        );
    }

    #[test]
    fn arret_brutal_reprise_differee_et_alignement_des_fiches() {
        let (mut app, rx) = app_for_tests();
        let k1 = key_of(Provider::Epic, "demo-9");
        let k2 = key_of(Provider::Gog, "demo-10");
        app.enqueue_provider_action(k1.clone(), false, false, None, None, None);
        let _ = provider_events(&rx);
        app.enqueue_provider_action(k2.clone(), false, false, None, None, None);
        let _ = provider_events(&rx);

        // Fermeture brutale : la file enregistrée garde k1 « running ».
        let mut saved = app.provider_queue.clone();
        assert!(saved.resume_after_restart());
        assert_eq!(
            saved.state(k1.provider, &k1.product_id),
            Some(QueueState::Queued)
        );
        assert_eq!(
            saved.state(k2.provider, &k2.product_id),
            Some(QueueState::Queued)
        );
        assert!(
            saved
                .get(k1.provider, &k1.product_id)
                .unwrap()
                .started_at
                .is_none()
        );
        assert!(!saved.resume_after_restart());

        // Au redémarrage : fiches alignées et démarrage différé.
        app.provider_queue = saved;
        app.provider_active.clear();
        app.sync_provider_queue_records();
        assert_eq!(
            app.provider_record(&k1).unwrap().install_state,
            InstallState::Queued
        );
        assert_eq!(
            app.provider_record(&k2).unwrap().install_state,
            InstallState::Queued
        );
        app.provider_pump_at = Some(Instant::now() + Duration::from_millis(RESTART_PUMP_MS));
        app.queue_tick();
        assert!(app.provider_queue.active().is_none());
        assert_eq!(app.provider_active, "");
        assert!(provider_events(&rx).is_empty());

        // Délai écoulé : la file reprend, l'ajout le plus ancien d'abord.
        app.provider_pump_at = Some(Instant::now());
        app.queue_tick();
        assert!(app.provider_pump_at.is_none());
        assert_eq!(
            app.provider_queue.state(k1.provider, &k1.product_id),
            Some(QueueState::Running)
        );
        assert_eq!(
            app.provider_record(&k1).unwrap().install_state,
            InstallState::Installing
        );
        assert!(install_done(&provider_events(&rx), &k1));
    }

    #[test]
    fn annulation_et_evenements_tardifs() {
        let (mut app, rx) = app_for_tests();
        let k1 = key_of(Provider::Epic, "demo-9");
        let k2 = key_of(Provider::Gog, "demo-10");
        app.enqueue_provider_action(k1.clone(), false, false, None, None, None);
        app.enqueue_provider_action(k2.clone(), false, false, None, None, None);
        let _ = provider_events(&rx);

        // Entrée en attente annulée : retirée, fiche remise à « non installé ».
        app.cancel_provider_install(&k2);
        assert!(
            app.provider_queue
                .get(k2.provider, &k2.product_id)
                .is_none()
        );
        assert_eq!(
            app.provider_record(&k2).unwrap().install_state,
            InstallState::NotInstalled
        );

        // Entrée active annulée : retirée, annulation demandée.
        app.cancel_provider_install(&k1);
        assert!(app.provider_queue.is_empty());
        let events = provider_events(&rx);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ProviderEvent::Cancelled { key, .. } if key == &k1))
        );

        // Fin tardive : la fiche est remise dans son état réel, sans relance.
        app.on_provider_event(done_event(
            &k1,
            "Hollow Knight",
            false,
            Err("annulé".into()),
        ));
        assert_eq!(app.provider_active, "");
        assert_eq!(
            app.provider_record(&k1).unwrap().install_state,
            InstallState::NotInstalled
        );
        assert!(app.provider_queue.is_empty());

        // Annuler un actif libère la suite après la fin de l'annulation.
        app.enqueue_provider_action(k1.clone(), false, false, None, None, None);
        app.enqueue_provider_action(k2.clone(), false, false, None, None, None);
        let _ = provider_events(&rx);
        app.cancel_provider_install(&k1);
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k1));
        app.on_provider_event(done_event(
            &k1,
            "Hollow Knight",
            false,
            Err("annulé".into()),
        ));
        assert_eq!(
            app.provider_queue.state(k2.provider, &k2.product_id),
            Some(QueueState::Running)
        );
        assert_eq!(app.provider_active, extra_providers::install_job_key(&k2));
        assert!(install_done(&provider_events(&rx), &k2));
    }

    #[test]
    fn entree_sans_fiche_et_operations_sans_effet() {
        let (mut app, _rx) = app_for_tests();
        let ghost = key_of(Provider::Gog, "inconnu");
        app.provider_queue.enqueue(QueueEntry {
            provider: ghost.provider,
            product_id: ghost.product_id.clone(),
            title: "Fantôme".to_string(),
            destination: None,
            steam_app_id: None,
            update: false,
            repair: false,
            language: None,
            dlcs: None,
            priority: 0,
            state: QueueState::Queued,
            error: String::new(),
            added_at: 1,
            started_at: None,
        });
        app.pump_provider_queue();
        let entry = app
            .provider_queue
            .get(ghost.provider, &ghost.product_id)
            .unwrap();
        assert_eq!(entry.state, QueueState::Failed);
        assert!(!entry.error.is_empty());
        assert_eq!(app.provider_active, "");

        // Mettre en pause une entrée en échec puis la reprendre sans fiche :
        // elle repart en attente et échoue de nouveau, sans paniquer.
        app.pause_provider_entry(&ghost);
        assert_eq!(
            app.provider_queue.state(ghost.provider, &ghost.product_id),
            Some(QueueState::Paused)
        );
        app.resume_provider_entry(&ghost);
        assert_eq!(
            app.provider_queue.state(ghost.provider, &ghost.product_id),
            Some(QueueState::Failed)
        );
        app.bump_provider_priority(&ghost, 3);
        assert_eq!(
            app.provider_queue
                .get(ghost.provider, &ghost.product_id)
                .unwrap()
                .priority,
            3
        );

        // Fermer ou effacer une ligne en échec ne fait rien.
        app.dismiss_provider_entry(&ghost);
        app.clear_finished_queue();
        assert!(
            app.provider_queue
                .get(ghost.provider, &ghost.product_id)
                .is_some()
        );

        // Annuler la retire ; les opérations suivantes sont sans effet.
        app.cancel_provider_install(&ghost);
        assert!(
            app.provider_queue
                .get(ghost.provider, &ghost.product_id)
                .is_none()
        );
        app.pause_provider_entry(&ghost);
        app.resume_provider_entry(&ghost);
        app.bump_provider_priority(&ghost, 3);
        app.cancel_provider_install(&ghost);
        app.dismiss_provider_entry(&ghost);
        app.clear_finished_queue();
        assert!(app.provider_queue.is_empty());
    }

    #[test]
    fn installation_steam_lie_le_jeu_adopte() {
        let (mut app, rx) = app_for_tests();
        let key = key_of(Provider::Steam, "440");
        app.library.provider_library.games.push(ProviderGame {
            key: key.clone(),
            title: "Steam Test".to_string(),
            owned: true,
            install_root: Some(PathBuf::from("/home/demo/Games/steam-test")),
            install_path: Some(PathBuf::from("/home/demo/Games/steam-test")),
            install_exe: Some(PathBuf::from("/home/demo/Games/steam-test/game.exe")),
            install_state: InstallState::NotInstalled,
            ..ProviderGame::default()
        });
        app.enqueue_provider_action(key.clone(), false, false, None, None, None);
        assert_eq!(
            app.provider_queue
                .get(key.provider, &key.product_id)
                .unwrap()
                .steam_app_id,
            Some(440)
        );
        let _ = provider_events(&rx);

        let mut record = app.provider_record(&key).unwrap();
        record.install_state = InstallState::Installed;
        app.on_provider_event(done_event(
            &key,
            "Steam Test",
            false,
            Ok(ProviderInstallOutcome { record, note: None }),
        ));
        let game_id = app
            .provider_record(&key)
            .and_then(|record| record.quark_game_id.clone())
            .expect("fiche Quark adoptée");
        assert_eq!(
            app.library.get(&game_id).unwrap().steam_app_id,
            Some(440),
            "l'AppID Steam de l'entrée est lié après l'installation"
        );
    }
}
