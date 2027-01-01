//! Actions et événements : entretien, santé, sauvegardes planifiées,
//! Winetricks, profils/migration, analyse, sites, Recomp et installateur.

use crate::app::{
    App, ConfirmAction, ConfirmState, ExportKind, ExportPathState, InstallerState, Modal,
    PickPurpose, PickTarget, PrefixJobKind, ProfileImportState, ProtonModalState, ScanState,
    SiteSearchState, ThemeExportState, WINETRICKS_VERBS,
};
use crate::extra_catalog::{self, CatalogEvent, RecompPhase, SiteHit};
use crate::extra_maintenance::{self, MaintenanceEvent};
use crate::i18n::{tf, tr};
use quark::config::{self, Game};
use quark::diagnostics::DoctorReport;
use quark::profile::{ImportCategories, ImportMode};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

impl App {
    // -----------------------------------------------------------------------
    // Entretien, santé, dépendances
    // -----------------------------------------------------------------------

    /// Ouvre le gestionnaire Proton (modale) et relance les statuts.
    pub fn open_proton_modal(&mut self) {
        let game_id = self
            .library
            .games
            .iter()
            .map(|game| game.id.clone())
            .find(|id| !id.is_empty())
            .unwrap_or_default();
        self.proton_error = None;
        self.proton_loaded = false;
        self.jobs.proton_status();
        self.winetricks_status = None;
        self.winetricks_status_loading = true;
        self.jobs.winetricks_status();
        let winetricks_busy = self.winetricks_job_for(&game_id);
        self.modal = Some(Modal::Proton(Box::new(ProtonModalState {
            game_id,
            winetricks_busy,
            ..Default::default()
        })));
    }

    /// Lance Winetricks depuis la modale Proton avec le jeu et les verbes choisis.
    pub fn run_winetricks_modal(&mut self) {
        let Some(Modal::Proton(state)) = self.modal.as_ref() else {
            return;
        };
        if state.winetricks_busy {
            return;
        }
        let game_id = state.game_id.clone();
        let custom = state.custom_verbs.clone();
        let mut verbs: Vec<String> = WINETRICKS_VERBS
            .iter()
            .enumerate()
            .filter(|(index, _)| state.verbs[*index])
            .map(|(_, verb)| verb.to_string())
            .collect();
        if game_id.is_empty() {
            self.toast(tr("wt.noGame"), true);
            return;
        }
        verbs.extend(
            custom
                .split(|ch: char| ch.is_whitespace() || ch == ',')
                .map(str::trim)
                .filter(|verb| !verb.is_empty())
                .map(str::to_string),
        );
        if verbs.is_empty() {
            self.toast(tr("wt.chooseVerbs"), true);
            return;
        }
        let Some(game) = self.library.get(&game_id).cloned() else {
            self.toast(tr("wt.noGame"), true);
            return;
        };
        if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
            self.toast(tr("crash.closeGame"), true);
            return;
        }
        // Même garde que Crash Doctor : un job sur le préfixe de ce jeu bloque
        // Winetricks, et réciproquement.
        if self.game_job_busy(&game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), true);
            return;
        }
        if let Err(error) = extra_maintenance::validate_manual_winetricks_prefix(
            &game,
            &self.library,
            &self.library.settings,
        ) {
            self.toast(format!("{} : {error}", tr("toast.error")), true);
            return;
        }
        let Some(token) = self.start_prefix_job(
            &game_id,
            PrefixJobKind::Winetricks,
            "winetricks".to_string(),
        ) else {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        };
        if let Some(Modal::Proton(state)) = self.modal.as_mut() {
            state.winetricks_busy = true;
            state.winetricks_out = None;
            state.log_scroll = 0.0;
        }
        self.jobs.winetricks_run(
            game_id,
            game,
            self.library.settings.clone(),
            verbs,
            self.library.clone(),
            token,
        );
    }

    pub fn ensure_maintenance(&mut self) {
        if self.maintenance_loading {
            return;
        }
        self.maintenance_loading = true;
        self.jobs.maintenance_report(self.library.clone());
    }

    pub fn remove_orphan_prefix(&mut self, path: &str) {
        // Suppression globale d'un préfixe : aucun job de préfixe ne doit
        // tourner pendant ce temps, même sur un autre jeu.
        if self.prefix_jobs_running() {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.toast(tr("maint.removingPrefix"), false);
        self.jobs
            .maintenance_remove_prefix(path.to_string(), self.library.clone());
    }

    pub fn clear_game_cache(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if self.running.contains_key(game_id) || self.launching.contains(game_id) {
            self.toast(tr("detail.playingNow"), true);
            return;
        }
        // Le cache de shaders vit dans le préfixe : un job en cours l'utilise.
        if self.game_job_busy(game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.jobs
            .maintenance_clear_cache(game_id.to_string(), game, self.library.settings.clone());
    }

    pub fn scan_duplicates(&mut self) {
        let groups = extra_maintenance::duplicate_groups(&self.library);
        self.duplicate_choice = groups
            .iter()
            .enumerate()
            .filter_map(|(index, group)| group.games.first().map(|game| (index, game.id.clone())))
            .collect();
        self.duplicates = Some(groups);
    }

    pub fn request_merge_duplicate(&mut self, index: usize, keep_id: &str) {
        let Some(groups) = self.duplicates.as_ref() else {
            return;
        };
        let Some(group) = groups.get(index) else {
            return;
        };
        let Some(remove) = group.games.iter().find(|game| game.id != keep_id) else {
            self.toast(tr("maint.dupNeedTwo"), true);
            return;
        };
        let Some(keep) = group.games.iter().find(|game| game.id == keep_id) else {
            return;
        };
        if self.game_job_busy(keep_id) || self.game_job_busy(&remove.id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        self.request_confirm(ConfirmState {
            title: tr("maint.merge").to_string(),
            body: tf(
                "maint.mergeBody",
                &[("keep", &keep.name), ("remove", &remove.name)],
            ),
            confirm_label: tr("maint.merge").to_string(),
            danger: true,
            action: ConfirmAction::MergeDuplicates {
                keep: keep_id.to_string(),
                remove: remove.id.clone(),
            },
        });
    }

    pub fn merge_duplicates(&mut self, keep: &str, remove: &str) {
        if self.game_job_busy(keep) || self.game_job_busy(remove) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        match extra_maintenance::merge_into_library(&mut self.library, keep, remove) {
            Ok(()) => {
                if self
                    .detail
                    .as_ref()
                    .is_some_and(|detail| detail.game_id == remove)
                {
                    self.detail = None;
                }
                self.mark_dirty();
                self.save_background();
                self.duplicates = None;
                self.scan_duplicates();
                self.toast(tr("toast.saved"), false);
            }
            Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
        }
    }

    pub fn run_health_check(&mut self) {
        if self.health_loading {
            return;
        }
        self.health_loading = true;
        self.jobs.health_check(self.library.clone());
    }

    pub fn load_sysdeps(&mut self) {
        if self.sysdeps_loading {
            return;
        }
        self.sysdeps_loading = true;
        self.jobs.system_dependencies();
    }

    pub fn export_doctor_report(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let path = config::data_dir()
            .join("exports")
            .join(format!("quark-diagnostic-{}.txt", config::now_ts()));
        let report = self
            .doctor
            .clone()
            .unwrap_or_else(|| DoctorReport::from_library(&self.library));
        let text = report.render_text();
        self.jobs.doctor_save(path.display().to_string(), text);
    }

    // -----------------------------------------------------------------------
    // Sauvegardes planifiées et Ludusavi (restauration)
    // -----------------------------------------------------------------------

    pub fn run_backup_now(&mut self) {
        if self.backup_busy {
            return;
        }
        self.backup_busy = true;
        self.toast(tr("backup.running"), false);
        self.jobs.backup_run_now(
            self.library.settings.clone(),
            self.library.games.clone(),
            config::now_ts(),
        );
    }

    /// Vérification périodique de la sauvegarde planifiée (toutes les 60 s).
    pub fn auto_backup_tick(&mut self) {
        if self.demo {
            return;
        }
        if self.library.settings.auto_backup
            && !self.backup_busy
            && self
                .backup_last_check
                .is_none_or(|last| last.elapsed().as_secs() >= 60)
        {
            self.backup_busy = true;
            self.backup_last_check = Some(Instant::now());
            self.jobs.auto_backup_check(
                self.library.settings.clone(),
                self.library.games.clone(),
                config::now_ts(),
            );
        }
    }

    pub fn load_restore_backups(&mut self) {
        if self.restore_busy {
            return;
        }
        let game_id = self.restore_game_id.clone();
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        if self.demo {
            self.restore_backups = Some(Ok(Vec::new()));
            return;
        }
        self.restore_busy = true;
        self.restore_backups = None;
        self.restore_preview = None;
        self.jobs
            .list_backups(game_id, game, self.library.settings.clone());
    }

    pub fn preview_restore_backup(&mut self, backup_id: &str) {
        let game_id = self.restore_game_id.clone();
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        if self.demo {
            self.restore_preview = Some(Err(tr("toast.demoDisabled").to_string()));
            return;
        }
        self.restore_busy = true;
        self.restore_preview = None;
        self.jobs.preview_restore(
            game_id,
            game,
            self.library.settings.clone(),
            backup_id.to_string(),
        );
    }

    pub fn begin_export_backup(&mut self, backup_id: &str) {
        if self.restore_game_id.is_empty() {
            return;
        }
        self.restore_export_id = Some(backup_id.to_string());
        self.open_pick_file(PickPurpose::Folder(PickTarget::LudusaviExportDir), None);
    }

    pub fn request_restore_ludusavi(&mut self, backup_id: &str) {
        let game_id = self.restore_game_id.clone();
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        let _ = game;
        self.request_confirm(ConfirmState {
            title: tr("saves.restore").to_string(),
            body: tr("saves.restoreConfirm").to_string(),
            confirm_label: tr("saves.restore").to_string(),
            danger: true,
            action: ConfirmAction::RestoreBackup {
                game_id,
                backup_id: backup_id.to_string(),
            },
        });
    }

    /// Le panneau de restauration réutilise les événements de la fiche
    /// (BackupsListed / BackupRestored) : on recopie le résultat ici.
    pub fn on_restore_backups_listed(
        &mut self,
        result: Result<Vec<quark::ludusavi::BackupEntry>, String>,
    ) {
        self.restore_busy = false;
        self.restore_backups = Some(result);
    }

    pub fn on_restore_backup_finished(&mut self, result: Result<String, String>) {
        self.restore_busy = false;
        self.restore_preview = Some(result);
    }

    // -----------------------------------------------------------------------
    // Profils et migration
    // -----------------------------------------------------------------------

    pub fn export_profile(&mut self) {
        self.open_export_modal(ExportKind::Profile);
    }

    pub fn export_migration(&mut self) {
        self.open_export_modal(ExportKind::Migration);
    }

    fn open_export_modal(&mut self, kind: ExportKind) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let filename = match kind {
            ExportKind::Profile => "quark-profile.quarkprofile",
            ExportKind::Migration => "quark-migration.quarkbundle",
        };
        let directory = config::data_dir().join("exports");
        let value = directory.join(filename).display().to_string();
        self.modal = Some(Modal::ExportPath(ExportPathState {
            kind,
            value,
            error: None,
        }));
    }

    pub fn confirm_export_path(&mut self) {
        let Some(Modal::ExportPath(state)) = self.modal.take() else {
            return;
        };
        let path = config::expand_tilde(state.value.trim());
        if path.trim().is_empty() {
            self.modal = Some(Modal::ExportPath(ExportPathState {
                error: Some(tr("profile.pathRequired").to_string()),
                ..state
            }));
            return;
        }
        let expanded = Path::new(&path);
        if let Some(parent) = expanded.parent()
            && !parent.as_os_str().is_empty()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            self.modal = Some(Modal::ExportPath(ExportPathState {
                error: Some(format!("{} : {error}", tr("toast.error"))),
                ..state
            }));
            return;
        }
        match state.kind {
            ExportKind::Profile => self.jobs.profile_export(path, self.library.clone()),
            ExportKind::Migration => self.jobs.migration_export(path, self.library.clone()),
        }
    }

    pub fn pick_export_folder(&mut self) {
        let start = self
            .library
            .settings
            .default_install_dir
            .as_ref()
            .map(PathBuf::from)
            .filter(|path| path.is_dir());
        let target = match self.modal.as_ref() {
            Some(Modal::ExportPath(state)) => match state.kind {
                ExportKind::Profile => PickTarget::ProfileExport,
                ExportKind::Migration => PickTarget::MigrationExport,
            },
            _ => return,
        };
        self.open_pick_file(PickPurpose::Folder(target), start);
    }

    // -----------------------------------------------------------------------
    // Thèmes : import et export par fichier
    // -----------------------------------------------------------------------

    /// Ouvre le sélecteur de fichier pour importer un thème JSON.
    pub fn open_theme_import_picker(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let directory = config::data_dir().join("exports");
        let start = directory.is_dir().then_some(directory);
        self.open_pick_file(PickPurpose::Exe(PickTarget::ThemeImport), start);
    }

    /// Prépare l'export d'un thème personnalisé vers un fichier JSON.
    pub fn open_theme_export_file(&mut self, id: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(custom) = self
            .library
            .settings
            .custom_themes
            .iter()
            .find(|custom| custom.id == id)
        else {
            return;
        };
        let filename = theme_export_filename(&custom.id);
        let directory = config::data_dir().join("exports");
        self.modal = Some(Modal::ThemeExport(ThemeExportState {
            theme_id: custom.id.clone(),
            filename: filename.clone(),
            value: directory.join(&filename).display().to_string(),
            error: None,
        }));
    }

    pub fn pick_theme_export_folder(&mut self) {
        let Some(Modal::ThemeExport(state)) = self.modal.as_ref() else {
            return;
        };
        let target = PickTarget::ThemeExportDir(state.filename.clone());
        let directory = config::data_dir().join("exports");
        let start = directory.is_dir().then_some(directory);
        self.open_pick_file(PickPurpose::Folder(target), start);
    }

    pub fn confirm_theme_export(&mut self) {
        let Some(Modal::ThemeExport(state)) = self.modal.take() else {
            return;
        };
        let Some(custom) = self
            .library
            .settings
            .custom_themes
            .iter()
            .find(|custom| custom.id == state.theme_id)
            .cloned()
        else {
            self.modal = Some(Modal::ThemeExport(ThemeExportState {
                error: Some(tr("toast.error").to_string()),
                ..state
            }));
            return;
        };
        let value = config::expand_tilde(state.value.trim());
        let expanded = Path::new(&value);
        if value.trim().is_empty() {
            self.modal = Some(Modal::ThemeExport(ThemeExportState {
                error: Some(tr("theme.pathRequired").to_string()),
                ..state
            }));
            return;
        }
        if let Some(parent) = expanded.parent()
            && !parent.as_os_str().is_empty()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            self.modal = Some(Modal::ThemeExport(ThemeExportState {
                error: Some(format!("{} : {error}", tr("toast.error"))),
                ..state
            }));
            return;
        }
        match write_theme_file(expanded, &custom.to_json_pretty()) {
            Ok(()) => self.toast(
                tf(
                    "theme.exportedFile",
                    &[("path", &expanded.display().to_string())],
                ),
                false,
            ),
            Err(error) => {
                self.modal = Some(Modal::ThemeExport(ThemeExportState {
                    error: Some(error),
                    ..state
                }));
            }
        }
    }

    pub fn open_profile_import_picker(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let directory = config::data_dir().join("profiles");
        let _ = std::fs::create_dir_all(&directory);
        let start = directory.is_dir().then_some(directory);
        self.open_pick_file(PickPurpose::Exe(PickTarget::ProfileImport), start);
    }

    pub fn open_migration_import_picker(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let start = config::data_dir().join("exports");
        let start = start.is_dir().then_some(start);
        self.open_pick_file(PickPurpose::Exe(PickTarget::MigrationImport), start);
    }

    pub fn import_profile(&mut self, path: &Path) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if self.profile_preview_pending {
            return;
        }
        self.profile_preview_pending = true;
        self.jobs
            .profile_preview(path.display().to_string(), self.library.clone());
    }

    pub fn import_migration(&mut self, path: &Path) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if self.profile_preview_pending {
            return;
        }
        self.profile_preview_pending = true;
        self.toast(tr("profile.importing"), false);
        self.jobs
            .migration_import(path.display().to_string(), self.library.clone());
    }

    pub fn confirm_profile_import(&mut self) {
        let Some(Modal::ProfileImport(state)) = self.modal.take() else {
            return;
        };
        if state.busy || self.profile_preview_pending {
            return;
        }
        self.profile_preview_pending = true;
        self.toast(tr("profile.importing"), false);
        let mode = if state.replace {
            ImportMode::Replace
        } else {
            ImportMode::Merge
        };
        self.jobs.profile_import(
            state.path.display().to_string(),
            mode,
            state.categories,
            self.library.clone(),
        );
    }

    // -----------------------------------------------------------------------
    // Catalogue : analyse, sites, Recomp, installateur
    // -----------------------------------------------------------------------

    pub fn open_scan_modal(&mut self) {
        let folder = self
            .library
            .settings
            .default_install_dir
            .clone()
            .filter(|folder| !folder.trim().is_empty())
            .unwrap_or_else(|| config::home_dir().join("Games").display().to_string());
        self.modal = Some(Modal::Scan(ScanState {
            folder,
            loading: false,
            result: None,
            chosen: HashSet::new(),
        }));
        self.start_scan_current();
    }

    pub fn start_scan(&mut self, folder: String) {
        self.modal = Some(Modal::Scan(ScanState {
            folder,
            loading: false,
            result: None,
            chosen: HashSet::new(),
        }));
        self.start_scan_current();
    }

    pub fn pick_scan_folder(&mut self) {
        self.open_pick_file(PickPurpose::Folder(PickTarget::ScanFolder), None);
    }

    pub fn start_scan_current(&mut self) {
        let Some(Modal::Scan(state)) = self.modal.as_mut() else {
            return;
        };
        let folder = state.folder.trim().to_string();
        if folder.is_empty() {
            return;
        }
        state.loading = true;
        state.result = None;
        self.jobs.scan_folder(self.library.clone(), folder, 3, 50);
    }

    pub fn submit_scan(&mut self) {
        let Some(Modal::Scan(state)) = self.modal.as_ref() else {
            return;
        };
        let Some(Ok(outcome)) = state.result.as_ref() else {
            return;
        };
        let outcome = outcome.clone();
        let chosen: Vec<String> = state.chosen.iter().cloned().collect();
        if chosen.is_empty() {
            self.start_scan_current();
            return;
        }
        let settings = self.library.settings.clone();
        let mut added: Vec<Game> = Vec::new();
        let mut last_id = None;
        for hit in outcome.items.iter().filter(|hit| chosen.contains(&hit.exe)) {
            if extra_catalog::duplicate_game(&self.library, Path::new(&hit.exe)).is_some() {
                continue;
            }
            let game = self.build_default_game(&hit.title, &hit.exe, &settings);
            last_id = Some(game.id.clone());
            added.push(game);
        }
        let count = added.len();
        let games_for_jobs: Vec<Game> = added.clone();
        self.library.games.extend(added);
        self.modal = None;
        if count > 0 {
            self.mark_dirty();
            self.save_background();
            self.toast(tf("scan.added", &[("n", &count.to_string())]), false);
            self.jobs
                .resolve_missing_ids(games_for_jobs.clone(), settings.clone());
            self.jobs.backfill_artwork(games_for_jobs, settings);
            if let Some(id) = last_id {
                self.open_detail(&id);
            }
        } else {
            self.toast(tr("scan.noneAdded"), false);
        }
    }

    /// Construit un jeu avec les valeurs par défaut des réglages (même
    /// comportement que l'ancien `add_game`).
    pub fn build_default_game(
        &self,
        name: &str,
        exe: &str,
        settings: &quark::config::Settings,
    ) -> Game {
        let mut game = Game::new(name.trim().to_string(), exe.trim().to_string());
        game.args = settings.default_args.clone();
        game.proton = settings
            .default_proton
            .clone()
            .map(quark::config::ProtonMode::Runtime)
            .unwrap_or_default();
        game.prefix = settings.default_prefix.clone();
        game.anticheat = settings.default_anticheat;
        game.launch = settings.default_launch.clone();
        game.proton_log = settings.default_proton_log;
        game.umu = settings.default_umu;
        // Toutes les variables par défaut sont copiées, y compris
        // WINEDLLOVERRIDES : le menu DLL overrides de la fiche les relit via
        // `dll_overrides_from_env`.
        game.env = settings.default_env.clone();
        game.tabs = settings.default_tabs.clone();
        game.refresh_inherited(settings);
        game.normalize_installations();
        game
    }

    // --- Sites de recherche ---

    pub fn open_web_search(&mut self, query: String, _for_add: bool) {
        let query = query.trim().to_string();
        let has_sources = !self.library.settings.extension_sources.is_empty();
        let state = SiteSearchState {
            loading: has_sources && query.chars().count() >= 2,
            query: query.clone(),
            result: None,
            filter: None,
        };
        self.modal = Some(Modal::WebSearch(state));
        self.run_site_search_query(query);
    }

    pub fn run_site_search(&mut self) {
        let Some(Modal::WebSearch(state)) = self.modal.as_mut() else {
            return;
        };
        let query = state.query.trim().to_string();
        if query.chars().count() < 2 {
            return;
        }
        state.loading = true;
        state.filter = None;
        state.result = None;
        self.run_site_search_query(query);
    }

    fn run_site_search_query(&mut self, query: String) {
        if query.chars().count() < 2 || self.library.settings.extension_sources.is_empty() {
            if let Some(Modal::WebSearch(state)) = self.modal.as_mut() {
                state.loading = false;
            }
            return;
        }
        self.jobs.site_search(
            self.library.settings.extension_sources.clone(),
            self.library.settings.disabled_sites.clone(),
            query,
        );
    }

    pub fn use_site_hit(&mut self, hit: &SiteHit) {
        let title = hit.title.clone();
        self.open_add_modal();
        if let Some(Modal::Add(form)) = self.modal.as_mut() {
            form.name = title;
        }
        self.add_steam_query_changed();
    }

    // --- Recomp ---

    pub fn ensure_recomp(&mut self) {
        if self.recomp_loaded {
            return;
        }
        self.recomp_loaded = true;
        self.recomp_loading = true;
        self.recomp_error = None;
        self.jobs.recomp_catalog(false);
    }

    pub fn refresh_recomp(&mut self) {
        if self.recomp_loading {
            return;
        }
        self.recomp_loading = true;
        self.recomp_error = None;
        self.jobs.recomp_catalog(true);
    }

    pub fn install_recomp(&mut self, app_id: &str) {
        if self.recomp_installing.is_some() {
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.recomp_installing = Some(app_id.to_string());
        self.jobs.recomp_install(app_id.to_string());
    }

    // --- Installateur ---

    /// Ouvre le sélecteur d'installateur puis crée la fiche temporaire.
    pub fn begin_installer(&mut self) {
        self.open_pick_file(PickPurpose::Exe(PickTarget::Installer), None);
    }

    /// Appelé après le choix du fichier d'installation : la fiche est créée
    /// avec les valeurs par défaut, puis l'installateur démarre.
    pub fn start_installer(&mut self, path: &str) {
        let Some(Modal::Add(form)) = self.modal.take() else {
            return;
        };
        let title = form.name.trim().to_string();
        let title = if title.is_empty() {
            Path::new(path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "Installation".to_string())
        } else {
            title
        };
        let settings = self.library.settings.clone();
        let game = self.build_default_game(&title, "", &settings);
        let game_id = game.id.clone();
        if self.demo {
            self.modal = Some(Modal::Installer(InstallerState {
                game_id,
                title,
                path: path.to_string(),
                running: false,
                result: Some(Err(tr("toast.demoDisabled").to_string())),
            }));
            return;
        }
        self.library.games.push(game.clone());
        self.mark_dirty();
        self.modal = Some(Modal::Installer(InstallerState {
            game_id: game_id.clone(),
            title,
            path: path.to_string(),
            running: true,
            result: None,
        }));
        self.jobs
            .installer_run(game_id, game, settings, PathBuf::from(path));
    }

    pub fn cancel_installer(&mut self) {
        let Some(Modal::Installer(state)) = self.modal.as_ref() else {
            return;
        };
        if !state.running {
            return;
        }
        self.jobs.installer_cancel(state.game_id.clone());
    }

    pub fn installer_open_log(&mut self) {
        let Some(Modal::Installer(state)) = self.modal.as_ref() else {
            return;
        };
        let Some(Ok(result)) = state.result.as_ref() else {
            return;
        };
        let log = result.log.clone();
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        crate::app::open_external(&log);
    }

    pub fn installer_choose_exe(&mut self) {
        let Some(Modal::Installer(state)) = self.modal.as_ref() else {
            return;
        };
        let game_id = state.game_id.clone();
        self.open_pick_file(PickPurpose::Exe(PickTarget::InstallerExe(game_id)), None);
    }

    /// Ferme le résultat de l'installateur. Succès : la fiche reste et s'ouvre.
    /// Échec ou annulation : la fiche temporaire est retirée.
    pub fn close_installer(&mut self) {
        let Some(Modal::Installer(state)) = self.modal.take() else {
            return;
        };
        let success = state
            .result
            .as_ref()
            .is_some_and(|result| result.as_ref().is_ok_and(|r| r.exit_code == 0));
        if state.running {
            // Pendant l'installation, fermer demande seulement l'annulation.
            self.modal = Some(Modal::Installer(InstallerState {
                running: true,
                ..state
            }));
            self.cancel_installer();
            return;
        }
        let title = state.title;
        if success {
            self.mark_dirty();
            self.save_background();
            self.open_detail(&state.game_id);
            if let Some(game) = self.library.get(&state.game_id).cloned() {
                self.jobs.resolve_game_ids(
                    state.game_id.clone(),
                    game,
                    self.library.settings.clone(),
                );
            }
        } else {
            self.library.games.retain(|game| game.id != state.game_id);
            self.mark_dirty();
            self.save_background();
            self.open_add_modal();
            if let Some(Modal::Add(form)) = self.modal.as_mut() {
                form.name = title;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Événements
    // -----------------------------------------------------------------------

    pub fn on_maintenance_event(&mut self, event: MaintenanceEvent) {
        match event {
            MaintenanceEvent::Report(result) => {
                self.maintenance_loading = false;
                self.maintenance = Some(result);
            }
            MaintenanceEvent::OrphansQuick(_result) => {}
            MaintenanceEvent::CacheCleared { result, .. } => {
                match result {
                    Ok(bytes) => self.toast(
                        tf(
                            "maint.cacheCleared",
                            &[("size", &crate::app::format_bytes(bytes))],
                        ),
                        false,
                    ),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
                self.maintenance = None;
                if self.settings_tab == crate::app::SettingsTab::Disk {
                    self.ensure_maintenance();
                }
            }
            MaintenanceEvent::PrefixRemoved { path: _, result } => {
                match result {
                    Ok(bytes) => self.toast(
                        tf(
                            "maint.prefixRemoved",
                            &[("size", &crate::app::format_bytes(bytes))],
                        ),
                        false,
                    ),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
                self.maintenance = None;
                if self.settings_tab == crate::app::SettingsTab::Disk {
                    self.ensure_maintenance();
                }
            }
            MaintenanceEvent::Health(report) => {
                self.health_loading = false;
                self.health = Some(report);
            }
            MaintenanceEvent::SysDeps(result) => {
                self.sysdeps_loading = false;
                self.sysdeps = Some(result);
            }
            MaintenanceEvent::BackupCheckIdle => {
                self.backup_busy = false;
            }
            MaintenanceEvent::BackupRun {
                automatic,
                at,
                result,
            } => {
                self.backup_busy = false;
                match result {
                    Ok(report) => {
                        self.library.settings.auto_backup_last = at;
                        self.mark_dirty();
                        self.save_background();
                        if !automatic {
                            self.toast(
                                tf(
                                    "backup.done",
                                    &[
                                        ("games", &report.games.to_string()),
                                        ("files", &report.files.to_string()),
                                        ("size", &crate::app::format_bytes(report.bytes)),
                                    ],
                                ),
                                false,
                            );
                        }
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            MaintenanceEvent::Dlls { game_id, result } => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.game_id == game_id
                    && form.dlls_loading
                {
                    form.dlls_loading = false;
                    form.dlls = Some(result);
                }
            }
            MaintenanceEvent::WinetricksStatus(status) => {
                self.winetricks_status_loading = false;
                self.winetricks_status = Some(status);
            }
            MaintenanceEvent::WinetricksRun {
                game_id,
                job,
                result,
            } => {
                if !self.finish_prefix_job(&game_id, job) {
                    return;
                }
                if let Some(Modal::Proton(state)) = self.modal.as_mut()
                    && state.game_id == game_id
                {
                    state.winetricks_busy = false;
                    state.winetricks_out = Some(result.clone());
                }
                match result {
                    Ok(_) => self.toast(tr("wt.done"), false),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            MaintenanceEvent::DoctorSaved { path, result } => match result {
                Ok(()) => self.toast(tf("about.doctorSaved", &[("path", &path)]), false),
                Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
            },
            MaintenanceEvent::ProfilePreview { path, result } => {
                self.profile_preview_pending = false;
                match result {
                    Ok(preview) => {
                        self.modal = Some(Modal::ProfileImport(ProfileImportState {
                            path: PathBuf::from(path),
                            preview: Ok(preview),
                            categories: ImportCategories::default(),
                            replace: false,
                            busy: false,
                        }));
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            MaintenanceEvent::ProfileExported { path: _, result } => match result {
                Ok(report) => self.toast(
                    tf(
                        "profile.exportedGames",
                        &[("games", &report.games.to_string())],
                    ),
                    false,
                ),
                Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
            },
            MaintenanceEvent::MigrationExported { path: _, result } => match result {
                Ok(report) => self.toast(
                    tf(
                        "profile.migrationExported",
                        &[("games", &report.games.to_string())],
                    ),
                    false,
                ),
                Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
            },
            MaintenanceEvent::ProfileImported { result, library }
            | MaintenanceEvent::MigrationImported { result, library } => {
                self.profile_preview_pending = false;
                match result {
                    Ok(report) => {
                        if let Some(library) = library
                            && self.replace_library(library)
                        {
                            let message = tf(
                                "profile.importedMatched",
                                &[("n", &report.matched.to_string())],
                            );
                            self.toast(message, false);
                        }
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            MaintenanceEvent::StorageReport { generation, report } => {
                // Rapport périmé (une demande plus récente est en cours) : ignoré.
                if generation != self.storage_scan_gen {
                    return;
                }
                self.storage_loading = false;
                self.storage_error = None;
                self.storage = Some(report);
                self.storage_revision = self.storage_revision.wrapping_add(1);
                if self.storage_rescan_queued {
                    self.storage_rescan_queued = false;
                    self.start_storage_scan();
                }
            }
            MaintenanceEvent::CrashKnownGames { generation, games } => {
                if generation != self.crash_known_gen {
                    return;
                }
                self.crash_known_loading = false;
                self.crash_state.known_games = games;
                // Le panneau Crash ouvert profite tout de suite de la liste.
                self.crash_ensure();
            }
            MaintenanceEvent::CrashHistoryLoaded {
                generation,
                game_id,
                selected,
                history,
                diagnosis,
                proposals,
            } => {
                if generation != self.crash_load_seq {
                    return;
                }
                self.apply_crash_loaded(&game_id, selected, history, diagnosis, proposals);
            }
            MaintenanceEvent::CrashAnalyzed {
                generation,
                game_id,
                result,
            } => {
                if generation != self.crash_analyze_seq {
                    return;
                }
                self.crash_analyzing = false;
                let current = self.crash_state.game_id.as_deref() == Some(game_id.as_str());
                match result {
                    Ok(record_id) => {
                        self.crash_refresh_games();
                        if current {
                            self.crash_state.selected_crash = None;
                            self.crash_state.error = None;
                            self.crash_apply_state_for(&game_id, Some(&record_id));
                            self.toast(tr("crash.analyzed"), false);
                        }
                    }
                    Err(error) => {
                        if current {
                            self.crash_state.error = Some(error);
                        }
                    }
                }
            }
            MaintenanceEvent::CrashSessionRecorded { game_id, record } => {
                let watching = self.crash_state.game_id.as_deref() == Some(game_id.as_str());
                if let Some(record) = record {
                    self.crash_refresh_games();
                    self.crash_state.selected_crash = None;
                    self.crash_apply_state_for(&game_id, Some(&record.id));
                    if record.opens_automatically() && self.modal.is_none() {
                        self.modal = Some(Modal::CrashDoctor);
                    }
                } else if watching {
                    let selected = self.crash_state.selected_crash.clone();
                    self.crash_refresh_games();
                    self.crash_apply_state_for(&game_id, selected.as_deref());
                }
            }
            MaintenanceEvent::StorageMoveDone { game_id, result } => {
                self.storage_busy = None;
                match result {
                    Ok(report) => {
                        quark::storage::apply_move(&mut self.library, &game_id, &report);
                        self.mark_dirty();
                        self.save_background();
                        self.toast(tf("storage.done.move", &[("name", &report.name)]), false);
                        if let Some(leftover) = &report.leftover {
                            self.toast(
                                tf(
                                    "storage.moveLeftover",
                                    &[
                                        ("name", &report.name),
                                        ("path", &leftover.display().to_string()),
                                    ],
                                ),
                                true,
                            );
                        }
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
                self.rescan_disk();
            }
            MaintenanceEvent::StorageUninstallDone { game_id, result } => {
                self.storage_busy = None;
                match result {
                    Ok(report) => {
                        quark::storage::mark_uninstalled_under(
                            &mut self.library,
                            &game_id,
                            &report.path,
                        );
                        self.mark_dirty();
                        self.save_background();
                        let size = quark::disk::format_bytes(report.bytes);
                        self.toast(
                            tf(
                                "storage.done.uninstall",
                                &[("name", &report.name), ("size", &size)],
                            ),
                            false,
                        );
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
                self.rescan_disk();
            }
            MaintenanceEvent::StorageArchiveDone { game_id, result } => {
                self.storage_busy = None;
                match result {
                    Ok(record) => {
                        quark::storage::mark_uninstalled_under(
                            &mut self.library,
                            &game_id,
                            std::path::Path::new(&record.original_dir),
                        );
                        self.mark_dirty();
                        self.save_background();
                        let size = quark::disk::format_bytes(record.bytes);
                        self.toast(
                            tf(
                                "storage.done.archive",
                                &[("name", &record.name), ("size", &size)],
                            ),
                            false,
                        );
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
                self.rescan_disk();
            }
            MaintenanceEvent::StorageRestoreDone {
                archive_id: _,
                result,
            } => {
                self.storage_busy = None;
                match result {
                    Ok(outcome) => {
                        let record = &outcome.record;
                        quark::storage::mark_installed_under(
                            &mut self.library,
                            &record.game_id,
                            std::path::Path::new(&record.original_dir),
                        );
                        self.mark_dirty();
                        self.save_background();
                        self.toast(tf("storage.done.restore", &[("name", &record.name)]), false);
                        if let Some(warning) = outcome.warning {
                            self.toast(warning, true);
                        }
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
                self.rescan_disk();
            }
            MaintenanceEvent::StorageEstimateDone {
                game_id,
                path,
                result,
            } => {
                self.storage_busy = None;
                match result {
                    Ok(Some(estimate)) => {
                        self.request_storage_btrfs_confirm(
                            &game_id,
                            std::path::PathBuf::from(path),
                            estimate.estimated_saved,
                        );
                    }
                    Ok(None) => self.toast(tr("storage.estimateNone"), false),
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            MaintenanceEvent::StorageCompressed { game_id: _, result } => {
                self.storage_busy = None;
                match result {
                    Ok(report) => {
                        let saved = quark::disk::format_bytes(report.saved);
                        self.toast(tf("storage.done.btrfs", &[("size", &saved)]), false);
                    }
                    Err(error) => {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
                self.rescan_disk();
            }
            MaintenanceEvent::CrashFixDone {
                game_id,
                job,
                result,
            } => {
                // Seul l'événement du job en cours libère le verrou de ce jeu.
                if !self.finish_prefix_job(&game_id, job) {
                    return;
                }
                match result {
                    Ok((updated, record)) => {
                        quark::crash::merge_fix_result(
                            &mut self.library,
                            &game_id,
                            &updated,
                            &record,
                        );
                        self.mark_dirty();
                        self.save_background();
                        if self.crash_state.game_id.as_deref() == Some(game_id.as_str()) {
                            let selected = self.crash_state.selected_crash.clone();
                            self.crash_refresh_games();
                            self.crash_apply_state_for(&game_id, selected.as_deref());
                        }
                        let label = crate::app::fix_action_label(&record.action);
                        self.toast(tf("crash.fixedNow", &[("fix", &label)]), false);
                    }
                    Err(error) => {
                        if self.crash_state.game_id.as_deref() == Some(game_id.as_str()) {
                            self.crash_state.error = Some(error.clone());
                        }
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            MaintenanceEvent::CrashUndoDone {
                game_id,
                job,
                result,
            } => {
                if !self.finish_prefix_job(&game_id, job) {
                    return;
                }
                match result {
                    Ok((updated, record)) => {
                        quark::crash::merge_fix_result(
                            &mut self.library,
                            &game_id,
                            &updated,
                            &record,
                        );
                        self.mark_dirty();
                        self.save_background();
                        if self.crash_state.game_id.as_deref() == Some(game_id.as_str()) {
                            let selected = self.crash_state.selected_crash.clone();
                            self.crash_refresh_games();
                            self.crash_apply_state_for(&game_id, selected.as_deref());
                        }
                        let label = crate::app::fix_action_label(&record.action);
                        self.toast(tf("crash.undoneNow", &[("fix", &label)]), false);
                    }
                    Err(error) => {
                        if self.crash_state.game_id.as_deref() == Some(game_id.as_str()) {
                            self.crash_state.error = Some(error.clone());
                        }
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
        }
    }

    /// Remplace la bibliothèque après un import ou un rechargement, sauvegarde
    /// et applique la langue. En cas d'échec de sauvegarde, l'ancienne revient.
    pub fn replace_library(&mut self, library: quark::config::Library) -> bool {
        let previous = std::mem::replace(&mut self.library, library);
        crate::i18n::set_language(self.library.settings.ui_language);
        self.mark_dirty();
        if let Err(error) = self.save_now() {
            self.library = previous;
            crate::i18n::set_language(self.library.settings.ui_language);
            self.toast(format!("{} : {error}", tr("toast.error")), true);
            return false;
        }
        self.extension_cache = if self.demo {
            quark::extensions::ExtensionCache::default()
        } else {
            quark::extensions::load_cache(&self.library.settings.extension_sources)
        };
        if let Some(detail) = self.detail.as_ref()
            && self.library.get(&detail.game_id).is_none()
        {
            self.detail = None;
        }
        true
    }

    pub fn on_catalog_event(&mut self, event: CatalogEvent) {
        match event {
            CatalogEvent::ScanDone { folder, result } => {
                if let Some(Modal::Scan(state)) = self.modal.as_mut()
                    && state.folder.trim() == folder.trim()
                {
                    state.loading = false;
                    if let Ok(outcome) = &result {
                        state.chosen = outcome
                            .items
                            .iter()
                            .filter(|hit| !hit.already_added)
                            .map(|hit| hit.exe.clone())
                            .collect();
                    }
                    state.result = Some(result);
                }
            }
            CatalogEvent::SiteSearched { query, result } => {
                if let Some(Modal::WebSearch(state)) = self.modal.as_mut()
                    && state.query.trim() == query.trim()
                {
                    state.loading = false;
                    state.result = Some(result);
                }
            }
            CatalogEvent::ExtensionsChanged {
                sources,
                cache,
                disabled_sites,
                message,
                error,
            } => {
                self.extension_busy = false;
                if self.library.settings.extension_sources != sources {
                    self.library.settings.extension_sources = sources;
                    self.mark_dirty();
                }
                if let Some(disabled) = disabled_sites
                    && self.library.settings.disabled_sites != disabled
                {
                    self.library.settings.disabled_sites = disabled;
                    self.mark_dirty();
                }
                self.extension_cache = cache;
                if let Some(message) = message {
                    self.toast(message, false);
                }
                if let Some(error) = error {
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
                }
            }
            CatalogEvent::SiteTested { uid: _, result } => {
                self.extension_busy = false;
                match result {
                    Ok(test) => self.toast(test.message, !test.ok),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            CatalogEvent::RecompCatalog { refresh, result } => {
                self.recomp_loading = false;
                self.recomp_rev = self.recomp_rev.wrapping_add(1);
                match result {
                    Ok(snapshot) => {
                        let stale = snapshot.stale;
                        self.recomp = Some(Ok(snapshot));
                        self.recomp_error = None;
                        if !refresh && stale && !self.recomp_loading {
                            self.refresh_recomp();
                        }
                    }
                    Err(error) => {
                        if self.recomp.as_ref().is_none_or(|cached| cached.is_err()) {
                            self.recomp = Some(Err(error.clone()));
                        }
                        self.recomp_error = Some(error);
                    }
                }
            }
            CatalogEvent::RecompInstall { app_id, phase } => match phase {
                RecompPhase::Download { name, .. } => {
                    self.recomp_installing = Some(app_id);
                    self.recomp_install_status = Some((name, 0, 0));
                }
                RecompPhase::Done {
                    id: _,
                    name: _,
                    app,
                    executable,
                    install_dir: _,
                } => {
                    self.recomp_installing = None;
                    self.recomp_install_status = None;
                    let game =
                        extra_catalog::build_recomp_game(&app, &executable, &self.library.settings);
                    let id = game.id.clone();
                    self.library.games.push(game);
                    self.mark_dirty();
                    self.save_background();
                    self.toast(tr("store.portInstalled"), false);
                    self.open_detail(&id);
                }
                RecompPhase::Error { message, .. } => {
                    self.recomp_installing = None;
                    self.recomp_install_status = None;
                    self.toast(message, true);
                }
            },
            CatalogEvent::InstallerDone { game_id, result } => {
                self.installer_result = Some(result.clone());
                if let Some(Modal::Installer(state)) = self.modal.as_mut()
                    && state.game_id == game_id
                {
                    state.running = false;
                    state.result = Some(result.clone());
                }
                // Confirmation de sortie empilée au-dessus de l'installateur.
                if let Some(previous) = self.return_modal.as_deref_mut()
                    && let Modal::Installer(state) = previous
                    && state.game_id == game_id
                {
                    state.running = false;
                    state.result = Some(result);
                }
            }
        }
    }

    pub fn import_extension_file(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.open_pick_file(PickPurpose::Exe(PickTarget::ExtensionFile), None);
    }

    pub fn remove_extension(&mut self, url: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if self.extension_busy {
            return;
        }
        self.extension_busy = true;
        self.jobs.extensions_remove(
            url.to_string(),
            self.library.settings.extension_sources.clone(),
            self.library.settings.disabled_sites.clone(),
        );
    }

    pub fn toggle_extension_site(&mut self, uid: &str, enabled: bool) {
        if self.demo {
            let disabled = &mut self.library.settings.disabled_sites;
            if enabled {
                disabled.retain(|site| site != uid);
            } else if !disabled.iter().any(|site| site == uid) {
                disabled.push(uid.to_string());
            }
            self.mark_dirty();
            return;
        }
        if self.extension_busy {
            return;
        }
        self.extension_busy = true;
        self.jobs.extensions_site_enabled(
            uid.to_string(),
            enabled,
            self.library.settings.extension_sources.clone(),
            self.library.settings.disabled_sites.clone(),
        );
    }

    pub fn test_extension_site(&mut self, uid: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if self.extension_busy {
            return;
        }
        self.extension_busy = true;
        self.jobs.extensions_test_site(
            self.library.settings.extension_sources.clone(),
            uid.to_string(),
        );
    }
}

/// Nom de fichier sûr pour un thème exporté : identifiant réduit aux lettres,
/// chiffres, tirets et soulignés, suivi de l'extension `.quarktheme`.
fn theme_export_filename(id: &str) -> String {
    let mut stem = String::new();
    let mut last_dash = false;
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            stem.push(ch);
            last_dash = false;
        } else if !last_dash {
            stem.push('-');
            last_dash = true;
        }
    }
    let stem = stem.trim_matches('-');
    format!(
        "{}.quarktheme",
        if stem.is_empty() { "quark-theme" } else { stem }
    )
}

/// Écrit un fichier de thème de façon atomique : fichier temporaire voisin
/// créé en exclusivité (`create_new`, jamais de lien symbolique suivi),
/// synchronisé sur disque, puis renommé pour ne jamais laisser un export
/// tronqué. Un nom déjà pris (autre instance, lien planté) est réessayé avec
/// un suffixe différent.
fn write_theme_file(path: &Path, json: &str) -> Result<(), String> {
    use std::io::Write as _;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("theme");
    let mut last_error = String::new();
    for attempt in 0..8u32 {
        let suffix = if attempt == 0 {
            std::process::id().to_string()
        } else {
            format!("{}-{attempt}", std::process::id())
        };
        let temp_name = format!(".{file_name}.tmp-{suffix}");
        let temp = match parent {
            Some(parent) => parent.join(temp_name),
            None => PathBuf::from(temp_name),
        };
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                last_error = error.to_string();
                continue;
            }
            Err(error) => return Err(error.to_string()),
        };
        let written = file
            .write_all(json.as_bytes())
            .and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written {
            let _ = std::fs::remove_file(&temp);
            return Err(error.to_string());
        }
        if let Err(error) = std::fs::rename(&temp, path) {
            let _ = std::fs::remove_file(&temp);
            return Err(error.to_string());
        }
        return Ok(());
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_export_de_theme_ecrit_un_fichier_atomique_et_un_nom_sur() {
        assert_eq!(
            theme_export_filename("custom:mon theme!"),
            "custom-mon-theme.quarktheme"
        );
        assert_eq!(theme_export_filename("///"), "quark-theme.quarktheme");
        let dir = std::env::temp_dir().join(format!(
            "quark-theme-export-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(theme_export_filename("custom:mon theme!"));
        write_theme_file(&path, "{\"a\":1}").unwrap();
        write_theme_file(&path, "{\"a\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        // Aucun fichier temporaire ne reste après un export réussi.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path() != path)
            .collect();
        assert!(leftovers.is_empty());
        // Un lien symbolique planté au nom du fichier temporaire n'est pas
        // suivi : l'écriture crée un autre temporaire exclusif et la cible
        // du lien reste intacte.
        #[cfg(unix)]
        {
            let victim = dir.join("victime.txt");
            std::fs::write(&victim, "intact").unwrap();
            let target = dir.join("avec-lien.quarktheme");
            let planted = dir.join(format!(".avec-lien.quarktheme.tmp-{}", std::process::id()));
            std::os::unix::fs::symlink(&victim, &planted).unwrap();
            write_theme_file(&target, "{\"a\":3}").unwrap();
            assert_eq!(std::fs::read_to_string(&victim).unwrap(), "intact");
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"a\":3}");
            let _ = std::fs::remove_file(&planted);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
