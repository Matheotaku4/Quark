//! Diagnostic, détection des DLL, runtimes Proton, réseau, disque et bilan de santé.

use super::*;
use crate::{lock, AppState};
use quark::config::{Game, ProtonMode};
use quark::{artwork, disk, howlongtobeat, maintenance, news, proton, protondb};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::State;

#[tauri::command]
pub fn doctor_report(state: State<'_, AppState>) -> Result<Value, String> {
    let library = lock(&state.library);
    let report = quark::diagnostics::DoctorReport::from_library(&library);
    serde_json::to_value(report).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn save_doctor_report(report: String) -> Option<String> {
    blocking(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Exporter le rapport de diagnostic")
            .set_file_name("quark-diagnostic.json")
            .add_filter("Rapport Quark", &["json", "txt"])
            .save_file()
        else {
            return Ok(None);
        };
        std::fs::write(&path, report).map_err(|error| error.to_string())?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .ok()
    .flatten()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DllCandidateDto {
    pub name: String,
    pub path: String,
    pub relative: String,
}

const DLL_SCAN_DEPTH: usize = 6;
const DLL_SCAN_LIMIT: usize = 400;

/// Liste les DLL visibles dans le dossier du jeu (ou dans un dossier choisi),
/// sous-dossiers compris. Les noms sont dédoublonnés sans tenir compte de la
/// casse : `WINEDLLOVERRIDES` ne peut cibler qu'un module à la fois.
#[tauri::command]
pub fn detect_game_dlls(
    state: State<'_, AppState>,
    id: String,
    folder: Option<String>,
) -> Result<Vec<DllCandidateDto>, String> {
    let root = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        folder
            .as_deref()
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
            .ok_or_else(|| "Dossier du jeu introuvable.".to_string())?
    };
    if !root.is_dir() {
        return Err(format!("Dossier introuvable : {}", root.display()));
    }
    Ok(scan_dlls(&root))
}

pub(super) fn scan_dlls(root: &Path) -> Vec<DllCandidateDto> {
    let mut out = Vec::new();
    collect_dlls(root, root, 0, &mut out);
    // Un même module peut exister à la racine et dans un sous-dossier : garder
    // la copie la moins profonde, puis trier pour un résultat stable.
    out.sort_by_key(|row| {
        (
            Path::new(&row.relative).components().count(),
            row.relative.to_lowercase(),
        )
    });
    let mut unique: Vec<DllCandidateDto> = Vec::new();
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

fn collect_dlls(root: &Path, dir: &Path, depth: usize, out: &mut Vec<DllCandidateDto>) {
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
        out.push(DllCandidateDto {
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

#[derive(Serialize)]
pub struct RuntimeDto {
    pub(super) key: String,
    pub(super) name: String,
    pub(super) version: Option<String>,
}

pub(super) fn runtime_dtos() -> Vec<RuntimeDto> {
    proton::detect_runtimes()
        .into_iter()
        .filter(|runtime| runtime.has_proton_script)
        .map(|runtime| RuntimeDto {
            key: runtime.key,
            name: runtime.name,
            version: runtime.version,
        })
        .collect()
}

/// Détection à chaud : « Détecter à nouveau » dans les réglages.
#[tauri::command]
pub async fn list_runtimes() -> Result<Vec<RuntimeDto>, String> {
    blocking(|| Ok(runtime_dtos())).await
}

// ---------------------------------------------------------------------------
// Réseau : actualités, HowLongToBeat, ProtonDB
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct NewsDto {
    title: String,
    url: String,
    feed: String,
    author: String,
    date: i64,
    excerpt: String,
    body: String,
}

#[tauri::command]
pub async fn fetch_news(app_id: u32, count: Option<usize>) -> Result<Vec<NewsDto>, String> {
    blocking(move || {
        let items = news::fetch(&artwork::http()?, app_id, count.unwrap_or(8))?;
        Ok(items
            .into_iter()
            .map(|item| NewsDto {
                title: item.title,
                url: item.url,
                feed: item.feed,
                author: item.author,
                date: item.date,
                excerpt: item.excerpt,
                body: item.body,
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HltbDto {
    url: String,
    main: Option<f64>,
    main_extra: Option<f64>,
    completionist: Option<f64>,
}

#[tauri::command]
pub async fn fetch_hltb(title: String) -> Result<HltbDto, String> {
    blocking(move || {
        let report = howlongtobeat::fetch(&artwork::http()?, &title)?;
        Ok(HltbDto {
            url: report.url(),
            main: report.main,
            main_extra: report.main_extra,
            completionist: report.completionist,
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonDbDto {
    tier: String,
    tier_key: String,
    label: String,
    color: String,
    total: u32,
    confidence: String,
}

#[tauri::command]
pub async fn fetch_protondb(app_id: u32) -> Result<ProtonDbDto, String> {
    blocking(move || {
        let report = protondb::fetch(&artwork::http()?, app_id)?;
        let (r, g, b) = report.tier.color();
        Ok(ProtonDbDto {
            tier: report.tier.label().to_string(),
            tier_key: report.tier.key().to_string(),
            label: report.label(),
            color: format!("#{r:02x}{g:02x}{b:02x}"),
            total: report.total,
            confidence: report.confidence,
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// Disque, mises à jour, liens
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct DiskRowDto {
    label: String,
    path: String,
    bytes: u64,
    human: String,
    detail: String,
}

#[derive(Serialize)]
pub struct DiskDto {
    rows: Vec<DiskRowDto>,
    total: u64,
    human: String,
}

#[tauri::command]
pub async fn disk_report(state: State<'_, AppState>) -> Result<DiskDto, String> {
    let library = lock(&state.library).clone();
    blocking(move || {
        let report = disk::scan(&library);
        Ok(DiskDto {
            total: report.total,
            human: disk::format_bytes(report.total),
            rows: report
                .rows
                .into_iter()
                .map(|row| DiskRowDto {
                    label: row.label,
                    path: row.path.display().to_string(),
                    bytes: row.bytes,
                    human: disk::format_bytes(row.bytes),
                    detail: row.detail,
                })
                .collect(),
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthIssue {
    id: String,
    pub(super) severity: String,
    code: String,
    detail: String,
    fix: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    checked_at: i64,
    issues: Vec<HealthIssue>,
}

pub(super) fn health_issue(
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

pub(super) fn health_rank(severity: &str) -> u8 {
    match severity {
        "critical" => 0,
        "warning" => 1,
        _ => 2,
    }
}

/// Sonde d'écriture légère : crée le dossier si besoin puis un fichier
/// temporaire aussitôt supprimé. Ne laisse rien derrière elle.
fn dir_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(
        ".quark-health-{}-{}.tmp",
        std::process::id(),
        quark::config::new_id()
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
#[tauri::command]
pub fn health_check(state: State<'_, AppState>) -> Result<HealthReport, String> {
    let (settings, load_error, asks_proton, orphan_count) = {
        let library = lock(&state.library);
        let asks_proton = library.games.iter().any(needs_proton);
        let orphan_count = maintenance::orphan_ages(&library).len();
        (
            library.settings.clone(),
            library.load_error.clone(),
            asks_proton,
            orphan_count,
        )
    };
    let mut issues = Vec::new();
    if let Some(message) = load_error.filter(|message| !message.trim().is_empty()) {
        issues.push(health_issue(
            "config-unreadable",
            "critical",
            "config_unreadable",
            message,
            Some("open-config"),
        ));
    }
    let config_dir = quark::config::config_dir();
    if !dir_writable(&config_dir) {
        issues.push(health_issue(
            "config-readonly",
            "critical",
            "config_readonly",
            config_dir.display().to_string(),
            Some("open-config"),
        ));
    }
    let data_dir = quark::config::data_dir();
    if !dir_writable(&data_dir) {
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
            let expanded = PathBuf::from(quark::config::expand_tilde(root));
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
    let gogdl = quark::providers::tools::ManagedToolId::Gogdl
        .installed_path()
        .is_file();
    if !gogdl {
        issues.push(health_issue(
            "gogdl-missing",
            "info",
            "gogdl_missing",
            "",
            Some("install-gogdl"),
        ));
    }
    let ludusavi = quark::providers::tools::ManagedToolId::Ludusavi
        .installed_path()
        .is_file();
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
    {
        if !runtime_keys.iter().any(|key| key == default_proton) {
            issues.push(health_issue(
                "proton-missing",
                "warning",
                "proton_missing",
                default_proton,
                Some("open-proton"),
            ));
        }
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
    Ok(HealthReport {
        checked_at: quark::config::now_ts(),
        issues,
    })
}
