//! Tâches de fond étendues : entretien, santé, sauvegardes planifiées,
//! diagnostic, DLL, Winetricks et profils/migration.
//!
//! Chaque tâche s'exécute hors du fil d'interface et renvoie un
//! [`MaintenanceEvent`] emballé dans `BackendEvent::Extra`. Les mutations de la
//! bibliothèque (fusion, import de profil) sont appliquées par l'interface à
//! partir des données de l'événement, puis sauvegardées par elle.

#![allow(dead_code)]

use crate::backend::Jobs;
use quark::config::{self, Game, Library, ProtonMode, Settings};
use quark::crash::{self, FixProposal};
use quark::disk;
use quark::profile::{
    ExportReport, ImportCategories, ImportMode, ImportReport, Profile, ProfilePreview,
};
use quark::providers::tools::ManagedToolId;
use quark::storage;
use quark::{backups, maintenance, proton, sysdeps, winetricks};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Types publics (miroirs des DTO de l'ancien backend Tauri)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefixVm {
    pub path: String,
    pub bytes: u64,
    pub human: String,
    pub age_days: u64,
    pub old: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingGameVm {
    pub id: String,
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheVm {
    pub id: String,
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub human: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceReportVm {
    pub prefixes: Vec<PrefixVm>,
    pub missing: Vec<MissingGameVm>,
    pub caches: Vec<CacheVm>,
    pub total: u64,
    pub human: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanAgeVm {
    pub path: String,
    pub age_days: u64,
    pub old: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGameVm {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroupVm {
    /// `exe` (même exécutable) ou `steam` (même AppID).
    pub reason: String,
    pub label: String,
    pub games: Vec<DuplicateGameVm>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DllCandidate {
    pub name: String,
    pub path: String,
    pub relative: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthIssue {
    pub id: String,
    pub severity: String,
    pub code: String,
    pub detail: String,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub checked_at: i64,
    pub issues: Vec<HealthIssue>,
}

// ---------------------------------------------------------------------------
// Événements
// ---------------------------------------------------------------------------

pub enum MaintenanceEvent {
    Report(Result<MaintenanceReportVm, String>),
    OrphansQuick(Result<Vec<OrphanAgeVm>, String>),
    CacheCleared {
        game_id: String,
        result: Result<u64, String>,
    },
    PrefixRemoved {
        path: String,
        result: Result<u64, String>,
    },
    /// La vérification planifiée n'a rien lancé (pas encore due).
    BackupCheckIdle,
    Health(HealthReport),
    SysDeps(Result<sysdeps::SystemDepsReport, String>),
    /// `automatic` distingue la sauvegarde planifiée du bouton « Sauvegarder
    /// maintenant ». En cas de succès, l'interface enregistre `at` dans
    /// `settings.auto_backup_last`.
    BackupRun {
        automatic: bool,
        at: i64,
        result: Result<backups::BackupReport, String>,
    },
    Dlls {
        game_id: String,
        result: Result<Vec<DllCandidate>, String>,
    },
    WinetricksStatus(winetricks::Status),
    WinetricksRun {
        game_id: String,
        result: Result<String, String>,
    },
    DoctorSaved {
        path: String,
        result: Result<(), String>,
    },
    ProfilePreview {
        path: String,
        result: Result<ProfilePreview, String>,
    },
    ProfileExported {
        path: String,
        result: Result<ExportReport, String>,
    },
    MigrationExported {
        path: String,
        result: Result<ExportReport, String>,
    },
    /// L'import a été appliqué à une copie de la bibliothèque : l'interface
    /// remplace sa bibliothèque par `library` puis sauvegarde.
    ProfileImported {
        result: Result<ImportReport, String>,
        library: Option<Library>,
    },
    MigrationImported {
        result: Result<ImportReport, String>,
        library: Option<Library>,
    },
    /// Mesure du stockage terminée (vue par disque, jeux, suggestions).
    /// `generation` écarte les rapports d'une demande plus ancienne.
    StorageReport {
        generation: u64,
        report: storage::StorageReport,
    },
    /// Liste des jeux qui ont un historique de plantage (chargée hors fil UI).
    CrashKnownGames {
        generation: u64,
        games: Vec<(String, String)>,
    },
    /// Historique et diagnostic d'un jeu prêts (chargés hors fil UI).
    CrashHistoryLoaded {
        generation: u64,
        game_id: String,
        selected: Option<String>,
        history: crash::CrashHistory,
        diagnosis: Option<crash::Diagnosis>,
        proposals: Vec<FixProposal>,
    },
    /// Analyse du journal courant terminée ; `result` porte l'identifiant du
    /// crash créé ou retrouvé.
    CrashAnalyzed {
        generation: u64,
        game_id: String,
        result: Result<String, String>,
    },
    /// Capture de fin de session terminée (crash éventuel enregistré).
    CrashSessionRecorded {
        game_id: String,
        record: Option<crash::CrashRecord>,
    },
    /// Les tâches de stockage et Crash Doctor ne renvoient que le résultat de
    /// l'action : l'interface reporte les changements sur la bibliothèque
    /// courante, sans écraser une modification faite pendant la tâche.
    StorageMoveDone {
        game_id: String,
        result: Result<storage::MoveReport, String>,
    },
    StorageUninstallDone {
        game_id: String,
        result: Result<storage::UninstallReport, String>,
    },
    StorageArchiveDone {
        game_id: String,
        result: Result<storage::ArchiveRecord, String>,
    },
    StorageRestoreDone {
        archive_id: String,
        result: Result<storage::RestoreReport, String>,
    },
    /// Estimation du gain Btrfs avant confirmation.
    StorageEstimateDone {
        game_id: String,
        path: String,
        result: Result<Option<storage::GainEstimate>, String>,
    },
    StorageCompressed {
        game_id: String,
        result: Result<storage::CompressReport, String>,
    },
    /// Fiche du jeu après le correctif (seuls `env` et `proton` changent) et
    /// l'entrée d'historique créée ou annulée.
    CrashFixDone {
        game_id: String,
        result: Result<(Game, crash::FixRecord), String>,
    },
    CrashUndoDone {
        game_id: String,
        result: Result<(Game, crash::FixRecord), String>,
    },
}

// ---------------------------------------------------------------------------
// Fonctions pures
// ---------------------------------------------------------------------------

/// Paires de fiches qui semblent désigner le même jeu. Aucune fusion n'est
/// faite automatiquement : l'utilisateur choisit.
pub fn duplicate_groups(library: &Library) -> Vec<DuplicateGroupVm> {
    config::find_duplicates(&library.games)
        .into_iter()
        .map(|group| DuplicateGroupVm {
            reason: group.reason,
            label: group.label,
            games: group
                .game_ids
                .iter()
                .filter_map(|id| {
                    library.get(id).map(|game| DuplicateGameVm {
                        id: game.id.clone(),
                        name: game.name.clone(),
                    })
                })
                .collect(),
        })
        .filter(|group| group.games.len() > 1)
        .collect()
}

/// Fusionne la fiche `remove_id` dans `keep_id`. Les fichiers sur le disque ne
/// sont jamais supprimés.
pub fn merge_into_library(
    library: &mut Library,
    keep_id: &str,
    remove_id: &str,
) -> Result<(), String> {
    let keep_id = keep_id.trim();
    let remove_id = remove_id.trim();
    if keep_id == remove_id {
        return Err("Choisis deux fiches différentes.".to_string());
    }
    library.merge_game(keep_id, remove_id)
}

pub fn maintenance_report_sync(library: &Library) -> MaintenanceReportVm {
    let prefixes: Vec<PrefixVm> = maintenance::orphan_prefixes(library)
        .into_iter()
        .map(|prefix| PrefixVm {
            path: prefix.path.display().to_string(),
            bytes: prefix.bytes,
            human: disk::format_bytes(prefix.bytes),
            age_days: prefix.age_days,
            old: prefix.old(),
        })
        .collect();
    let missing: Vec<MissingGameVm> = maintenance::missing_games(library)
        .into_iter()
        .map(|game| MissingGameVm {
            id: game.id,
            name: game.name,
            reason: game.reason,
        })
        .collect();
    let caches: Vec<CacheVm> = library
        .games
        .iter()
        .filter_map(|game| {
            let path = maintenance::shader_cache_path(game, &library.settings);
            if !path.is_dir() {
                return None;
            }
            let bytes = disk::dir_size(&path);
            Some(CacheVm {
                id: game.id.clone(),
                name: game.name.clone(),
                path: path.display().to_string(),
                bytes,
                human: disk::format_bytes(bytes),
            })
        })
        .collect();
    let total = prefixes.iter().map(|prefix| prefix.bytes).sum::<u64>()
        + caches.iter().map(|cache| cache.bytes).sum::<u64>();
    MaintenanceReportVm {
        prefixes,
        missing,
        caches,
        total,
        human: disk::format_bytes(total),
    }
}

fn orphan_ages_sync(library: &Library) -> Vec<OrphanAgeVm> {
    maintenance::orphan_ages(library)
        .into_iter()
        .map(|orphan| OrphanAgeVm {
            path: orphan.path.display().to_string(),
            age_days: orphan.age_days,
            old: orphan.old(),
        })
        .collect()
}

fn health_issue(
    id: &str,
    severity: &str,
    code: &str,
    detail: impl Into<String>,
    fix: Option<&str>,
) -> HealthIssue {
    HealthIssue {
        id: id.to_string(),
        severity: severity.to_string(),
        code: code.to_string(),
        detail: detail.into(),
        fix: fix.map(str::to_string),
    }
}

fn health_rank(severity: &str) -> u8 {
    match severity {
        "critical" => 0,
        "warning" => 1,
        _ => 2,
    }
}

/// Sonde d'écriture légère : crée le dossier si besoin puis un fichier
/// temporaire aussitôt supprimé. Ne laisse rien derrière elle. En mode
/// démonstration (`probe_writes == false`), aucun fichier n'est créé : seul le
/// drapeau lecture seule du dossier est consulté.
fn dir_writable(dir: &Path, probe_writes: bool) -> bool {
    if !probe_writes {
        return match std::fs::metadata(dir) {
            Ok(meta) => meta.is_dir() && !meta.permissions().readonly(),
            Err(_) => true,
        };
    }
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(
        ".quark-health-{}-{}.tmp",
        std::process::id(),
        config::new_id()
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn needs_proton(game: &Game) -> bool {
    if game.umu {
        return true;
    }
    match &game.proton {
        ProtonMode::Native => false,
        ProtonMode::Runtime(_) => true,
        ProtonMode::Default => {
            let exe_is_windows = |exe: &str| {
                let exe = exe.trim();
                !exe.is_empty() && proton::looks_windows(Path::new(exe))
            };
            exe_is_windows(&game.exe)
                || game
                    .installations
                    .iter()
                    .any(|installation| exe_is_windows(&installation.exe))
        }
    }
}

/// Contrôles rapides et hors ligne exécutés au démarrage. Chaque contrôle
/// échoue sans bloquer les autres ; seuls les points critiques et les
/// avertissements sont destinés à être affichés en évidence.
pub fn health_check_sync(library: &Library, probe_writes: bool) -> HealthReport {
    let settings = &library.settings;
    let asks_proton = library.games.iter().any(needs_proton);
    let orphan_count = maintenance::orphan_ages(library).len();
    let mut issues = Vec::new();
    if let Some(message) = library
        .load_error
        .as_deref()
        .filter(|message| !message.trim().is_empty())
    {
        issues.push(health_issue(
            "config-unreadable",
            "critical",
            "config_unreadable",
            message,
            Some("open-config"),
        ));
    }
    let config_dir = config::config_dir();
    if !dir_writable(&config_dir, probe_writes) {
        issues.push(health_issue(
            "config-readonly",
            "critical",
            "config_readonly",
            config_dir.display().to_string(),
            Some("open-config"),
        ));
    }
    let data_dir = config::data_dir();
    if !dir_writable(&data_dir, probe_writes) {
        issues.push(health_issue(
            "data-readonly",
            "critical",
            "data_readonly",
            data_dir.display().to_string(),
            Some("open-data"),
        ));
    }
    let configured_root = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty());
    match configured_root {
        Some(root) => {
            let expanded = PathBuf::from(config::expand_tilde(root));
            if !expanded.is_dir() {
                issues.push(health_issue(
                    "save-root-missing",
                    "warning",
                    "save_root_missing",
                    expanded.display().to_string(),
                    Some("pick-save-root"),
                ));
            }
        }
        None => issues.push(health_issue(
            "save-root-unset",
            "info",
            "save_root_unset",
            "",
            Some("pick-save-root"),
        )),
    }
    let gogdl = ManagedToolId::Gogdl.installed_path().is_file();
    if !gogdl {
        issues.push(health_issue(
            "gogdl-missing",
            "info",
            "gogdl_missing",
            "",
            Some("install-gogdl"),
        ));
    }
    let ludusavi = ManagedToolId::Ludusavi.installed_path().is_file();
    if !ludusavi {
        let severity = if configured_root.is_some() {
            "warning"
        } else {
            "info"
        };
        issues.push(health_issue(
            "ludusavi-missing",
            severity,
            "ludusavi_missing",
            "",
            Some("install-ludusavi"),
        ));
    }
    let runtime_keys: Vec<String> = proton::detect_runtimes()
        .into_iter()
        .filter(|runtime| runtime.has_proton_script)
        .map(|runtime| runtime.key)
        .collect();
    if let Some(default_proton) = settings
        .default_proton
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        && !runtime_keys.iter().any(|key| key == default_proton)
    {
        issues.push(health_issue(
            "proton-missing",
            "warning",
            "proton_missing",
            default_proton,
            Some("open-proton"),
        ));
    }
    if runtime_keys.is_empty() && asks_proton {
        issues.push(health_issue(
            "no-proton",
            "warning",
            "no_proton",
            "",
            Some("open-proton"),
        ));
    }
    if orphan_count > 0 {
        issues.push(health_issue(
            "orphan-prefixes",
            "info",
            "orphan_prefixes",
            orphan_count.to_string(),
            Some("open-disk"),
        ));
    }
    issues.sort_by_key(|issue| health_rank(&issue.severity));
    HealthReport {
        checked_at: config::now_ts(),
        issues,
    }
}

pub fn backup_due(settings: &Settings, now: i64) -> bool {
    backups::due(settings, now)
}

pub fn export_profile_to(path: &Path, library: &Library) -> Result<ExportReport, String> {
    if path.as_os_str().is_empty() {
        return Err("Choisis un fichier de destination.".to_string());
    }
    let profile = Profile::from_library(library);
    profile.write(path)?;
    Ok(ExportReport {
        games: profile.games.len(),
        settings: profile.settings.len(),
    })
}

pub fn export_bundle_to(path: &Path, library: &Library) -> Result<ExportReport, String> {
    if path.as_os_str().is_empty() {
        return Err("Choisis un fichier de destination.".to_string());
    }
    let profile = Profile::from_library(library);
    profile.write_bundle(library, path)?;
    Ok(ExportReport {
        games: profile.games.len(),
        settings: profile.settings.len(),
    })
}

pub fn preview_profile(path: &Path, library: &Library) -> Result<ProfilePreview, String> {
    let profile = Profile::load(path)?;
    Ok(profile.preview(library))
}

pub fn import_profile_into(
    path: &Path,
    mode: ImportMode,
    categories: ImportCategories,
    library: &mut Library,
) -> Result<ImportReport, String> {
    let profile = Profile::load(path)?;
    profile.apply(library, mode, categories)
}

pub fn import_bundle_into(path: &Path, library: &mut Library) -> Result<ImportReport, String> {
    let profile = Profile::load_bundle(path)?;
    profile.apply(library, ImportMode::Merge, ImportCategories::default())
}

const DLL_SCAN_DEPTH: usize = 6;
const DLL_SCAN_LIMIT: usize = 400;

/// Compare les noms de modules sans tenir compte de la casse : `WINEDLLOVERRIDES`
/// ne peut cibler qu'un module à la fois.
fn collect_dlls(root: &Path, dir: &Path, depth: usize, out: &mut Vec<DllCandidate>) {
    if out.len() >= DLL_SCAN_LIMIT {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= DLL_SCAN_LIMIT {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if depth < DLL_SCAN_DEPTH {
                collect_dlls(root, &path, depth + 1, out);
            }
            continue;
        }
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("dll"))
        {
            continue;
        }
        let Some(stem) = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
        else {
            continue;
        };
        if stem.is_empty() {
            continue;
        }
        out.push(DllCandidate {
            name: stem,
            path: path.display().to_string(),
            relative: path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string(),
        });
    }
}

/// Liste les DLL visibles dans un dossier, sous-dossiers compris. Les noms
/// sont dédoublonnés sans tenir compte de la casse, en gardant la copie la
/// moins profonde.
pub fn scan_dlls(root: &Path) -> Vec<DllCandidate> {
    let mut out = Vec::new();
    if !root.is_dir() {
        return out;
    }
    collect_dlls(root, root, 0, &mut out);
    out.sort_by_key(|row| {
        (
            Path::new(&row.relative).components().count(),
            row.relative.to_lowercase(),
        )
    });
    let mut unique: Vec<DllCandidate> = Vec::new();
    for row in out {
        if !unique
            .iter()
            .any(|seen| seen.name.eq_ignore_ascii_case(&row.name))
        {
            unique.push(row);
        }
    }
    unique.sort_by_key(|row| row.relative.to_lowercase());
    unique
}

/// Racine de recherche des DLL : dossier choisi, sinon source mémorisée du
/// jeu, sinon dossier de l'exécutable.
pub fn dll_root(game: &Game, folder: Option<&str>) -> Result<PathBuf, String> {
    let root = folder
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            game.dll_source
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
        })
        .or_else(|| game.exe_path().parent().map(Path::to_path_buf))
        .ok_or_else(|| "Dossier du jeu introuvable.".to_string())?;
    if !root.is_dir() {
        return Err(format!("Dossier introuvable : {}", root.display()));
    }
    Ok(root)
}

fn detect_dlls(game: &Game, folder: Option<&str>) -> Result<Vec<DllCandidate>, String> {
    let root = dll_root(game, folder)?;
    Ok(scan_dlls(&root))
}

fn doctor_save_sync(path_str: &str, report: &str) -> Result<(), String> {
    let path = PathBuf::from(path_str.trim());
    if path.as_os_str().is_empty() {
        return Err("Choisis un fichier de destination.".to_string());
    }
    if !path.is_absolute() {
        return Err("Choisis un chemin absolu pour le rapport.".to_string());
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.is_dir()
    {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Dossier du rapport non créé : {error}"))?;
    }
    std::fs::write(&path, report).map_err(|error| format!("Rapport non écrit : {error}"))
}

// ---------------------------------------------------------------------------
// Tâches
// ---------------------------------------------------------------------------

impl Jobs {
    pub fn maintenance_report(&self, library: Library) {
        self.spawn(move |jobs| {
            let report = maintenance_report_sync(&library);
            jobs.send_extra(MaintenanceEvent::Report(Ok(report)));
        });
    }

    pub fn maintenance_orphans_quick(&self, library: Library) {
        self.spawn(move |jobs| {
            jobs.send_extra(MaintenanceEvent::OrphansQuick(Ok(orphan_ages_sync(
                &library,
            ))));
        });
    }

    pub fn maintenance_clear_cache(&self, game_id: String, game: Game, settings: Settings) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("Le nettoyage est désactivé en mode démonstration.".to_string())
            } else {
                maintenance::clear_cache(&game, &settings)
            };
            jobs.send_extra(MaintenanceEvent::CacheCleared { game_id, result });
        });
    }

    pub fn maintenance_remove_prefix(&self, path: String, library: Library) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("La suppression est désactivée en mode démonstration.".to_string())
            } else {
                maintenance::remove_prefix(&library, Path::new(&path))
            };
            jobs.send_extra(MaintenanceEvent::PrefixRemoved { path, result });
        });
    }

    pub fn health_check(&self, library: Library) {
        self.spawn(move |jobs| {
            let report = health_check_sync(&library, !jobs.demo);
            jobs.send_extra(MaintenanceEvent::Health(report));
        });
    }

    pub fn system_dependencies(&self) {
        self.spawn(|jobs| {
            jobs.send_extra(MaintenanceEvent::SysDeps(Ok(sysdeps::detect())));
        });
    }

    /// Lance une sauvegarde planifiée tout de suite, même si la planification
    /// automatique est désactivée. En cas de succès, l'interface enregistre
    /// `at` dans `settings.auto_backup_last`.
    pub fn backup_run_now(&self, settings: Settings, games: Vec<Game>, now: i64) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("La sauvegarde est désactivée en mode démonstration.".to_string())
            } else {
                backups::execute(&settings, &games, now)
            };
            jobs.send_extra(MaintenanceEvent::BackupRun {
                automatic: false,
                at: now,
                result,
            });
        });
    }

    /// Vérifie si une sauvegarde planifiée est due et l'exécute. Envoie
    /// `BackupCheckIdle` quand rien n'est dû pour libérer le verrou côté UI.
    pub fn auto_backup_check(&self, settings: Settings, games: Vec<Game>, now: i64) {
        if self.demo {
            return;
        }
        if !backups::due(&settings, now) {
            self.send_extra(MaintenanceEvent::BackupCheckIdle);
            return;
        }
        self.spawn(move |jobs| {
            let result = backups::execute(&settings, &games, now);
            jobs.send_extra(MaintenanceEvent::BackupRun {
                automatic: true,
                at: now,
                result,
            });
        });
    }

    pub fn detect_game_dlls(&self, game_id: String, game: Game, folder: Option<String>) {
        self.spawn(move |jobs| {
            let result = detect_dlls(&game, folder.as_deref());
            jobs.send_extra(MaintenanceEvent::Dlls { game_id, result });
        });
    }

    pub fn winetricks_status(&self) {
        self.spawn(|jobs| {
            jobs.send_extra(MaintenanceEvent::WinetricksStatus(winetricks::status()));
        });
    }

    pub fn winetricks_run(
        &self,
        game_id: String,
        game: Game,
        settings: Settings,
        verbs: Vec<String>,
    ) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("Winetricks est désactivé en mode démonstration.".to_string())
            } else {
                winetricks::run_verbs(&game, &settings, &verbs)
            };
            jobs.send_extra(MaintenanceEvent::WinetricksRun { game_id, result });
        });
    }

    pub fn doctor_save(&self, path: String, report: String) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("L'export est désactivé en mode démonstration.".to_string())
            } else {
                doctor_save_sync(&path, &report)
            };
            jobs.send_extra(MaintenanceEvent::DoctorSaved { path, result });
        });
    }

    pub fn profile_preview(&self, path: String, library: Library) {
        self.spawn(move |jobs| {
            let result = preview_profile(Path::new(&path), &library);
            jobs.send_extra(MaintenanceEvent::ProfilePreview { path, result });
        });
    }

    pub fn profile_export(&self, path: String, library: Library) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("L'export est désactivé en mode démonstration.".to_string())
            } else {
                export_profile_to(Path::new(&path), &library)
            };
            jobs.send_extra(MaintenanceEvent::ProfileExported { path, result });
        });
    }

    pub fn migration_export(&self, path: String, library: Library) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("L'export est désactivé en mode démonstration.".to_string())
            } else {
                export_bundle_to(Path::new(&path), &library)
            };
            jobs.send_extra(MaintenanceEvent::MigrationExported { path, result });
        });
    }

    pub fn profile_import(
        &self,
        path: String,
        mode: ImportMode,
        categories: ImportCategories,
        library: Library,
    ) {
        self.spawn(move |jobs| {
            if jobs.demo {
                jobs.send_extra(MaintenanceEvent::ProfileImported {
                    result: Err("L'import est désactivé en mode démonstration.".to_string()),
                    library: None,
                });
                return;
            }
            let mut next = library;
            match import_profile_into(Path::new(&path), mode, categories, &mut next) {
                Ok(report) => jobs.send_extra(MaintenanceEvent::ProfileImported {
                    result: Ok(report),
                    library: Some(next),
                }),
                Err(error) => jobs.send_extra(MaintenanceEvent::ProfileImported {
                    result: Err(error),
                    library: None,
                }),
            }
        });
    }

    pub fn migration_import(&self, path: String, library: Library) {
        self.spawn(move |jobs| {
            if jobs.demo {
                jobs.send_extra(MaintenanceEvent::MigrationImported {
                    result: Err("L'import est désactivé en mode démonstration.".to_string()),
                    library: None,
                });
                return;
            }
            let mut next = library;
            match import_bundle_into(Path::new(&path), &mut next) {
                Ok(report) => jobs.send_extra(MaintenanceEvent::MigrationImported {
                    result: Ok(report),
                    library: Some(next),
                }),
                Err(error) => jobs.send_extra(MaintenanceEvent::MigrationImported {
                    result: Err(error),
                    library: None,
                }),
            }
        });
    }

    // -----------------------------------------------------------------------
    // Gestion du stockage
    // -----------------------------------------------------------------------

    pub fn storage_scan(&self, input: storage::ScanInput, generation: u64) {
        self.spawn(move |jobs| {
            // En démonstration, seuls les chemins de la bibliothèque de démo
            // sont mesurés : le vrai dossier de données de Quark n'est pas lu.
            let report = storage::scan_input(&input, !jobs.demo);
            jobs.send_extra(MaintenanceEvent::StorageReport { generation, report });
        });
    }

    pub fn storage_move(&self, game_id: String, library: Library, destination: PathBuf) {
        self.spawn(move |jobs| {
            let mut snapshot = library;
            let result = if jobs.demo {
                Err("Le déplacement est désactivé en mode démonstration.".to_string())
            } else {
                storage::move_game(&mut snapshot, &game_id, &destination)
            };
            jobs.send_extra(MaintenanceEvent::StorageMoveDone { game_id, result });
        });
    }

    pub fn storage_uninstall(&self, game_id: String, library: Library) {
        self.spawn(move |jobs| {
            let mut snapshot = library;
            let result = if jobs.demo {
                Err("La désinstallation est désactivée en mode démonstration.".to_string())
            } else {
                storage::uninstall_keeping_saves(&mut snapshot, &game_id)
            };
            jobs.send_extra(MaintenanceEvent::StorageUninstallDone { game_id, result });
        });
    }

    pub fn storage_archive(&self, game_id: String, library: Library) {
        self.spawn(move |jobs| {
            let mut snapshot = library;
            let result = if jobs.demo {
                Err("L'archivage est désactivé en mode démonstration.".to_string())
            } else {
                storage::archive_game(&mut snapshot, &game_id, config::now_ts())
            };
            jobs.send_extra(MaintenanceEvent::StorageArchiveDone { game_id, result });
        });
    }

    pub fn storage_restore(&self, archive_id: String, library: Library) {
        self.spawn(move |jobs| {
            let mut snapshot = library;
            let result = if jobs.demo {
                Err("La restauration est désactivée en mode démonstration.".to_string())
            } else {
                storage::restore_archive_report(&mut snapshot, &archive_id)
            };
            jobs.send_extra(MaintenanceEvent::StorageRestoreDone { archive_id, result });
        });
    }

    pub fn storage_estimate(&self, game_id: String, path: String) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("La compression est désactivée en mode démonstration.".to_string())
            } else {
                Ok(storage::estimate_gain(Path::new(&path)))
            };
            jobs.send_extra(MaintenanceEvent::StorageEstimateDone {
                game_id,
                path,
                result,
            });
        });
    }

    pub fn storage_compress(&self, game_id: String, path: String) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("La compression est désactivée en mode démonstration.".to_string())
            } else {
                storage::compress_btrfs(Path::new(&path))
            };
            jobs.send_extra(MaintenanceEvent::StorageCompressed { game_id, result });
        });
    }

    // -----------------------------------------------------------------------
    // Crash Doctor : correctifs confirmés et annulation
    // -----------------------------------------------------------------------

    pub fn crash_apply_fix(
        &self,
        game_id: String,
        crash_id: String,
        proposal: FixProposal,
        library: Library,
    ) {
        self.spawn(move |jobs| {
            let mut snapshot = library;
            let result = if jobs.demo {
                Err("Les correctifs sont désactivés en mode démonstration.".to_string())
            } else {
                match crash::apply_fix(
                    &mut snapshot,
                    &game_id,
                    &crash_id,
                    &proposal,
                    config::now_ts(),
                ) {
                    Ok(record) => snapshot
                        .get(&game_id)
                        .cloned()
                        .map(|game| (game, record))
                        .ok_or_else(|| "Jeu introuvable.".to_string()),
                    Err(error) => Err(error),
                }
            };
            jobs.send_extra(MaintenanceEvent::CrashFixDone { game_id, result });
        });
    }

    pub fn crash_undo_fix(&self, game_id: String, fix_id: String, library: Library) {
        self.spawn(move |jobs| {
            let mut snapshot = library;
            let result = if jobs.demo {
                Err("Les correctifs sont désactivés en mode démonstration.".to_string())
            } else {
                match crash::undo_fix(&mut snapshot, &game_id, &fix_id, config::now_ts()) {
                    Ok(record) => snapshot
                        .get(&game_id)
                        .cloned()
                        .map(|game| (game, record))
                        .ok_or_else(|| "Jeu introuvable.".to_string()),
                    Err(error) => Err(error),
                }
            };
            jobs.send_extra(MaintenanceEvent::CrashUndoDone { game_id, result });
        });
    }

    // -----------------------------------------------------------------------
    // Crash Doctor : chargements et analyse hors du fil d'interface
    // -----------------------------------------------------------------------

    /// Lit l'historique de chaque jeu pour ne garder que ceux qui ont déjà
    /// planté. Aucune lecture de fichier n'a lieu sur le fil UI.
    pub fn crash_refresh_games(&self, generation: u64, games: Vec<(String, String)>) {
        self.spawn(move |jobs| {
            let mut known = Vec::new();
            if !jobs.demo {
                for (id, name) in games {
                    let history = crash::load_history(&id);
                    if !history.entries.is_empty() {
                        known.push((id, name));
                    }
                }
            }
            jobs.send_extra(MaintenanceEvent::CrashKnownGames {
                generation,
                games: known,
            });
        });
    }

    /// Charge l'historique d'un jeu et calcule diagnostic et correctifs.
    #[allow(clippy::too_many_arguments)]
    pub fn crash_load_history(
        &self,
        generation: u64,
        game_id: String,
        select: Option<String>,
        previous: Option<String>,
        game: Option<Game>,
        settings: Settings,
        lib_runtimes: Vec<proton::ProtonRuntime>,
    ) {
        self.spawn(move |jobs| {
            let history = if jobs.demo {
                crash::CrashHistory::default()
            } else {
                crash::load_history(&game_id)
            };
            let selected = select
                .filter(|id| history.crash(id).is_some())
                .or_else(|| previous.filter(|id| history.crash(id).is_some()))
                .or_else(|| history.latest().map(|crash| crash.id.clone()));
            let diagnosis = selected
                .as_deref()
                .and_then(|id| history.crash(id))
                .map(|crash| crash.diagnosis());
            let proposals = match (&diagnosis, game.as_ref()) {
                (Some(diagnosis), Some(game)) => {
                    let runtimes = if lib_runtimes.is_empty() {
                        proton::detect_runtimes()
                    } else {
                        lib_runtimes
                    };
                    crash::propose_fixes(game, &settings, diagnosis, &runtimes)
                }
                _ => Vec::new(),
            };
            jobs.send_extra(MaintenanceEvent::CrashHistoryLoaded {
                generation,
                game_id,
                selected,
                history,
                diagnosis,
                proposals,
            });
        });
    }

    pub fn crash_analyze_log(
        &self,
        generation: u64,
        game_id: String,
        game: Game,
        settings: Settings,
    ) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("L'analyse de journal est désactivée en mode démonstration.".to_string())
            } else {
                crash::analyze_last_log(&game, &settings, config::now_ts()).map(|record| record.id)
            };
            jobs.send_extra(MaintenanceEvent::CrashAnalyzed {
                generation,
                game_id,
                result,
            });
        });
    }

    /// Enregistre la fin de session (journal lu et analysé hors fil UI).
    #[allow(clippy::too_many_arguments)]
    pub fn crash_record_session(
        &self,
        game_id: String,
        game: Game,
        settings: Settings,
        exit_code: Option<i32>,
        signal: Option<i32>,
        secs: u64,
        stopped_by_user: bool,
        now: i64,
    ) {
        self.spawn(move |jobs| {
            let record = if jobs.demo {
                None
            } else {
                crash::record_session_crash(
                    &game,
                    &settings,
                    exit_code,
                    signal,
                    secs,
                    stopped_by_user,
                    now,
                )
            };
            jobs.send_extra(MaintenanceEvent::CrashSessionRecorded { game_id, record });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quark-extra-maint-{tag}-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn les_dll_sont_dedupliquees_sans_casse_et_triees() {
        let root = temp_root("dll");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("version.dll"), b"x").unwrap();
        std::fs::write(root.join("sub").join("VERSION.dll"), b"x").unwrap();
        std::fs::write(root.join("sub").join("dinput8.DLL"), b"x").unwrap();
        std::fs::write(root.join("notes.txt"), b"x").unwrap();
        let rows = scan_dlls(&root);
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, vec!["dinput8", "version"]);
        assert_eq!(
            rows.iter().find(|r| r.name == "version").unwrap().relative,
            "version.dll"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_fusion_de_deux_fiches_garde_les_donnees() {
        let mut library = Library::default();
        let mut keep = Game::new("Gardé", "");
        keep.id = "keep".to_string();
        let mut other = Game::new("Autre", "");
        other.id = "other".to_string();
        other.notes = "note importée".to_string();
        other.favorite = true;
        library.games.push(keep);
        library.games.push(other);
        merge_into_library(&mut library, "keep", "other").unwrap();
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].notes, "note importée");
        assert!(library.games[0].favorite);
        assert!(merge_into_library(&mut library, "keep", "keep").is_err());
    }

    #[test]
    fn les_doublons_par_appid_steam_sont_signales() {
        let mut library = Library::default();
        let mut a = Game::new("A", "");
        a.id = "a".to_string();
        a.steam_app_id = Some(42);
        let mut b = Game::new("B", "");
        b.id = "b".to_string();
        b.steam_app_id = Some(42);
        library.games.push(a);
        library.games.push(b);
        let groups = duplicate_groups(&library);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].reason, "steam");
        assert_eq!(groups[0].games.len(), 2);
    }

    #[test]
    fn le_rapport_medical_n_ecrit_rien_en_mode_lecture() {
        let report = health_check_sync(&Library::default(), false);
        assert!(
            report
                .issues
                .iter()
                .all(|issue| issue.id != "config-unreadable")
        );
    }

    #[test]
    fn la_sauvegarde_planifiee_est_due_selon_la_frequence() {
        let mut settings = Settings::default();
        assert!(!backup_due(&settings, 1_000));
        settings.auto_backup = true;
        assert!(backup_due(&settings, 1_000));
        settings.auto_backup_last = 1_000;
        assert!(!backup_due(&settings, 1_000 + 60));
        let later = 1_000 + settings.auto_backup_frequency.seconds();
        assert!(backup_due(&settings, later));
    }
}
