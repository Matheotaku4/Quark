//! Gestionnaire des builds Proton téléchargés par Quark.
//!
//! Seuls les builds présents sous `~/.local/share/quark/proton/` sont proposés
//! aux jeux. Proton et Proton Experimental viennent de Steam (ou de SteamCMD) ;
//! CachyOS et GE-Proton viennent de leurs releases GitHub x86_64.

use crate::config;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Un seul propriétaire modifie un build Proton : installation, suppression ou
/// réparation. La détection ne répare pas pendant une installation. L'ordre est
/// toujours le verrou global d'installation, puis celui-ci.
static MAINTENANCE: Mutex<()> = Mutex::new(());

const MAX_ARCHIVE_BYTES: u64 = 600 * 1024 * 1024;
/// Version du layout de liens produite par l'extracteur actuel. Un build sans
/// ce marqueur vient d'une version qui ignorait les liens symboliques.
const LINKS_VERSION: u32 = 1;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(1800);
const STEAMCMD_URL: &str = "https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz";
const PREFIX_ROOT: &str = "files/share/default_pfx/drive_c";
const WINE_LIB: &str = "files/lib/wine";
/// Liens connus du préfixe par défaut. La réparation hors ligne reste
/// volontairement ciblée : ajouter tous les fichiers de `lib/wine` créerait
/// des liens que Proton n'installe pas (par exemple `regedit.exe` dans
/// `system32`). « Mettre à jour » retélécharge le build pour une réparation
/// exacte de tous les liens.
const REPAIR_LINKS: &[(&str, &str, &str)] = &[
    ("windows/system32", "x86_64-windows", "d3d8.dll"),
    ("windows/system32", "x86_64-windows", "nvcuda.dll"),
    ("windows/syswow64", "i386-windows", "d3d8.dll"),
    (
        "Program Files (x86)/Internet Explorer",
        "i386-windows",
        "iexplore.exe",
    ),
    (
        "Program Files (x86)/Common Files/System/ADO",
        "i386-windows",
        "msado15.dll",
    ),
    (
        "Program Files (x86)/Common Files/System/OLE DB",
        "i386-windows",
        "msdaps.dll",
    ),
    (
        "Program Files (x86)/Common Files/System/OLE DB",
        "i386-windows",
        "msdasql.dll",
    ),
    (
        "Program Files (x86)/Common Files/System/OLE DB",
        "i386-windows",
        "oledb32.dll",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Proton,
    Experimental,
    CachyOs,
    Ge,
}

impl Channel {
    pub const ALL: [Self; 4] = [Self::Proton, Self::Experimental, Self::CachyOs, Self::Ge];

    pub fn id(self) -> &'static str {
        match self {
            Self::Proton => "proton",
            Self::Experimental => "experimental",
            Self::CachyOs => "cachyos",
            Self::Ge => "ge",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Proton => "Proton",
            Self::Experimental => "Proton Experimental",
            Self::CachyOs => "Proton CachyOS",
            Self::Ge => "GE-Proton",
        }
    }

    pub fn source_label(self) -> &'static str {
        match self {
            Self::Proton | Self::Experimental => "Steam",
            Self::CachyOs | Self::Ge => "GitHub",
        }
    }

    fn steam_app_id(self) -> Option<&'static str> {
        match self {
            Self::Proton => Some("4628710"),
            Self::Experimental => Some("1493710"),
            Self::CachyOs | Self::Ge => None,
        }
    }

    fn github_repo(self) -> Option<&'static str> {
        match self {
            Self::CachyOs => Some("CachyOS/proton-cachyos"),
            Self::Ge => Some("GloriousEggroll/proton-ge-custom"),
            Self::Proton | Self::Experimental => None,
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|channel| channel.id() == id)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelStatus {
    pub id: String,
    pub label: String,
    pub source: String,
    pub installed: bool,
    pub version: Option<String>,
    /// Vrai quand le préfixe par défaut du build est incomplet.
    pub broken: bool,
    /// Vrai quand le build a été extrait avant la prise en charge des liens.
    #[serde(rename = "needsUpdate")]
    pub needs_update: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManagedRuntime {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub path: PathBuf,
    pub steam_root: PathBuf,
    pub kind: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct InstallProgress {
    pub channel: String,
    pub stage: String,
    pub percent: Option<f32>,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub channel: String,
    pub label: String,
    pub from: Option<String>,
    pub to: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Metadata {
    tag: Option<String>,
    installed_at: Option<i64>,
    source: Option<String>,
    #[serde(default)]
    links_version: Option<u32>,
}

fn managed_root() -> PathBuf {
    config::data_dir().join("proton")
}

fn channel_dir(channel: Channel) -> PathBuf {
    managed_root().join(channel.id())
}

pub fn status() -> Vec<ChannelStatus> {
    Channel::ALL
        .into_iter()
        .map(|channel| {
            let dir = channel_dir(channel);
            let installed = dir.join("proton").is_file();
            let links_version = metadata(&dir).and_then(|meta| meta.links_version);
            ChannelStatus {
                id: channel.id().to_string(),
                label: channel.label().to_string(),
                source: channel.source_label().to_string(),
                installed,
                version: installed_version(&dir),
                broken: channel.github_repo().is_some() && is_broken(&dir),
                needs_update: needs_update(
                    installed,
                    channel.github_repo().is_some(),
                    links_version,
                ),
            }
        })
        .collect()
}

fn needs_update(installed: bool, github: bool, links_version: Option<u32>) -> bool {
    github && installed && links_version != Some(LINKS_VERSION)
}

/// Un build GitHub est incomplet quand un lien connu manque ou ne vise pas la
/// bonne bibliothèque, alors que la bibliothèque Wine correspondante existe.
fn is_broken(dir: &Path) -> bool {
    let pfx = dir.join(PREFIX_ROOT);
    if !pfx.is_dir() {
        return false;
    }
    REPAIR_LINKS.iter().any(|&(subdir, libdir, name)| {
        let target = dir.join(WINE_LIB).join(libdir).join(name);
        target.is_file() && !link_is_valid(&pfx.join(subdir).join(name), &target)
    })
}

/// Recrée les liens symboliques manquants de `default_pfx` à partir des
/// bibliothèques Wine du build. Les versions précédentes de Quark ignoraient
/// ces liens : les builds déjà installés restent sinon cassés. Les dossiers
/// du préfixe absents sont recréés avec leurs liens.
pub fn repair_symlinks(dir: &Path) -> Result<usize, String> {
    let pfx = dir.join(PREFIX_ROOT);
    if !pfx.is_dir() {
        return Ok(0);
    }
    let mut repaired = 0;
    let mut first_error = None;
    for &(subdir, libdir, name) in REPAIR_LINKS {
        let target = dir.join(WINE_LIB).join(libdir).join(name);
        if !target.is_file() {
            continue;
        }
        match ensure_link(&pfx.join(subdir).join(name), &target) {
            Ok(true) => repaired += 1,
            Ok(false) => {}
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if repaired == 0
        && let Some(error) = first_error
    {
        return Err(error);
    }
    Ok(repaired)
}

fn link_points_to(link: &Path, target: &Path) -> bool {
    let Ok(destination) = std::fs::read_link(link) else {
        return false;
    };
    let resolved = if destination.is_absolute() {
        destination
    } else {
        link.parent()
            .unwrap_or_else(|| Path::new("."))
            .join(destination)
    };
    match (
        std::fs::canonicalize(&resolved),
        std::fs::canonicalize(target),
    ) {
        (Ok(resolved), Ok(target)) => resolved == target,
        _ => false,
    }
}

/// Un fichier ordinaire est une copie valide ; un lien doit viser la bonne
/// bibliothèque.
fn link_is_valid(link: &Path, target: &Path) -> bool {
    match std::fs::symlink_metadata(link) {
        Ok(meta) if meta.file_type().is_symlink() => link_points_to(link, target),
        Ok(_) => true,
        Err(_) => false,
    }
}

fn ensure_link(link: &Path, target: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(link) {
        Ok(meta) if meta.file_type().is_symlink() => {
            if link_points_to(link, target) {
                return Ok(false);
            }
            let _ = std::fs::remove_file(link);
        }
        Ok(_) => return Ok(false),
        Err(_) => {}
    }
    let parent = link
        .parent()
        .ok_or_else(|| "lien Proton sans dossier parent".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("dossier Proton non créé : {error}"))?;
    let relative = relative_link(parent, target);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&relative, link)
            .map_err(|error| format!("lien Proton non créé : {error}"))?;
        Ok(true)
    }
    #[cfg(not(unix))]
    {
        let _ = (&relative, link);
        Ok(false)
    }
}

/// Chemin relatif d'une cible depuis le dossier du lien.
fn relative_link(from_dir: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component> = from_dir.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for component in &to[common..] {
        out.push(component.as_os_str());
    }
    out
}

/// Répare un build installé sans le retélécharger.
pub fn repair(channel_id: &str) -> Result<usize, String> {
    let channel = Channel::from_id(channel_id).ok_or_else(|| "canal Proton inconnu".to_string())?;
    let _guard = MAINTENANCE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = channel_dir(channel);
    if !dir.join("proton").is_file() {
        return Err("Ce build Proton n'est pas installé.".to_string());
    }
    repair_symlinks(&dir)
}

fn installed_version(dir: &Path) -> Option<String> {
    metadata(dir).and_then(|meta| meta.tag).or_else(|| {
        std::fs::read_to_string(dir.join("version"))
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

pub fn detect_managed() -> Vec<ManagedRuntime> {
    let root = crate::proton::steam_root().unwrap_or_else(|| managed_root().join("steam-root"));
    Channel::ALL
        .into_iter()
        .filter_map(|channel| {
            let dir = channel_dir(channel);
            let script = dir.join("proton");
            if !script.is_file() {
                return None;
            }
            // Les builds installés avant le correctif d'extraction ont des
            // liens manquants. On les répare au démarrage, sans réseau, sauf
            // si une installation ou une suppression est déjà en cours.
            if is_broken(&dir)
                && let Ok(_guard) = MAINTENANCE.try_lock()
            {
                let _ = repair_symlinks(&dir);
            }
            Some(ManagedRuntime {
                id: channel.id().to_string(),
                name: channel.label().to_string(),
                version: installed_version(&dir),
                path: script,
                steam_root: root.clone(),
                kind: "proton".to_string(),
            })
        })
        .collect()
}

/// Liste les builds installés pour lesquels une version plus récente est
/// disponible. Les canaux Steam ne sont vérifiés que si un build Steam local
/// plus récent existe : sinon il faudrait lancer SteamCMD à chaque démarrage.
pub fn available_updates() -> Vec<UpdateInfo> {
    Channel::ALL
        .into_iter()
        .filter_map(|channel| {
            let dir = channel_dir(channel);
            if !dir.join("proton").is_file() {
                return None;
            }
            let current = installed_version(&dir);
            let latest = match channel.github_repo() {
                Some(repo) => {
                    fetch_github_with_timeout(repo, Duration::from_secs(15))
                        .ok()?
                        .tag_name
                }
                None => find_steam_build(channel)?
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())?,
            };
            if !is_newer(&latest, current.as_deref()) {
                return None;
            }
            Some(UpdateInfo {
                channel: channel.id().to_string(),
                label: channel.label().to_string(),
                from: current,
                to: latest,
            })
        })
        .collect()
}

fn is_newer(latest: &str, current: Option<&str>) -> bool {
    match current {
        None => true,
        Some(current) if current == latest => false,
        Some(current) => version_key(latest) > version_key(current),
    }
}

fn version_key(name: &str) -> Vec<u64> {
    let mut key = Vec::new();
    let mut current: Option<u64> = None;
    for ch in name.chars() {
        if let Some(digit) = ch.to_digit(10) {
            current = Some(
                current
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(digit as u64),
            );
        } else if let Some(number) = current.take() {
            key.push(number);
        }
    }
    if let Some(number) = current {
        key.push(number);
    }
    key
}

pub fn install(channel_id: &str, progress: Arc<Mutex<InstallProgress>>) -> Result<(), String> {
    let channel = Channel::from_id(channel_id).ok_or_else(|| "canal Proton inconnu".to_string())?;
    let _guard = MAINTENANCE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    {
        let mut state = progress.lock().unwrap_or_else(|poison| poison.into_inner());
        *state = InstallProgress {
            channel: channel.id().to_string(),
            stage: format!("Préparation de {}", channel.label()),
            percent: Some(0.0),
            done: false,
            error: None,
        };
    }
    let parent = managed_root();
    std::fs::create_dir_all(&parent).map_err(|_| "dossier Proton inaccessible".to_string())?;
    let stage = parent.join(format!(".{}-stage", channel.id()));
    if stage.exists() {
        std::fs::remove_dir_all(&stage)
            .map_err(|_| "ancienne installation Proton non supprimée".to_string())?;
    }
    std::fs::create_dir_all(&stage)
        .map_err(|_| "dossier de préparation Proton non créé".to_string())?;
    let result = match channel.github_repo() {
        Some(_) => install_github(channel, &stage, &progress),
        None => install_valve(channel, &stage, &progress),
    };
    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&stage);
        let mut state = progress.lock().unwrap_or_else(|poison| poison.into_inner());
        state.done = true;
        state.error = Some(error.clone());
        return Err(error);
    }
    set_progress(&progress, "Finalisation", Some(98.0));
    let tag = metadata(&stage).and_then(|meta| meta.tag);
    write_metadata(&stage, tag, channel.source_label(), Some(LINKS_VERSION))?;
    commit(channel, &stage)?;
    {
        let mut state = progress.lock().unwrap_or_else(|poison| poison.into_inner());
        state.stage = "Installation terminée".to_string();
        state.percent = Some(100.0);
        state.done = true;
    }
    Ok(())
}

fn install_github(
    channel: Channel,
    stage: &Path,
    progress: &Arc<Mutex<InstallProgress>>,
) -> Result<(), String> {
    let repo = channel
        .github_repo()
        .ok_or_else(|| "canal Proton sans dépôt GitHub".to_string())?;
    set_progress(progress, "Recherche de la dernière version", Some(2.0));
    let release = fetch_github(repo)?;
    let tag = release.tag_name.clone();
    let asset = release
        .assets
        .iter()
        .find(|asset| asset_matches(channel, &asset.name))
        .ok_or_else(|| format!("aucune archive Linux x86_64 dans {tag}"))?;
    let digest = asset
        .digest
        .as_deref()
        .and_then(|value| value.strip_prefix("sha256:"))
        .ok_or_else(|| "la release Proton ne fournit pas de digest SHA-256".to_string())?;
    let archive = stage.join("archive");
    download(
        &github_client()?,
        &asset.browser_download_url,
        &archive,
        asset.size,
        progress,
    )?;
    set_progress(progress, "Vérification de l'archive", Some(95.0));
    verify_file_digest(&archive, digest)?;
    set_progress(progress, "Extraction de l'archive", Some(96.0));
    let extract = stage.join("extract");
    crate::unpack::unpack(&archive, &extract)?;
    let _ = std::fs::remove_file(&archive);
    move_contents(&extract, stage)?;
    let _ = std::fs::remove_dir_all(&extract);
    write_metadata(
        stage,
        Some(tag),
        channel.source_label(),
        Some(LINKS_VERSION),
    )?;
    Ok(())
}

fn install_valve(
    channel: Channel,
    stage: &Path,
    progress: &Arc<Mutex<InstallProgress>>,
) -> Result<(), String> {
    set_progress(progress, "Recherche du build Steam", None);
    if let Some(source) = find_steam_build(channel) {
        set_progress(progress, "Import du build Steam", Some(50.0));
        copy_tree(&source, stage)?;
        write_metadata(
            stage,
            Some(
                source
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| channel.label().to_string()),
            ),
            "Steam",
            Some(LINKS_VERSION),
        )?;
        return Ok(());
    }
    let mut steamcmd_error = None;
    if let Some(app_id) = channel.steam_app_id() {
        set_progress(progress, "Préparation de SteamCMD", Some(5.0));
        match ensure_steamcmd(progress) {
            Ok(program) => {
                set_progress(progress, "Téléchargement via SteamCMD", Some(10.0));
                let mut command = Command::new(program);
                command.args([
                    "+force_install_dir",
                    &stage.display().to_string(),
                    "+login",
                    "anonymous",
                    "+app_update",
                    app_id,
                    "validate",
                    "+quit",
                ]);
                match crate::process::run_with_timeout(
                    &mut command,
                    Duration::from_secs(30 * 60),
                    64 * 1024,
                ) {
                    Ok(output)
                        if !output.timed_out
                            && output.status.is_some_and(|status| status.success())
                            && stage.join("proton").is_file() =>
                    {
                        write_metadata(stage, None, "SteamCMD", Some(LINKS_VERSION))?;
                        return Ok(());
                    }
                    Ok(output) if output.timed_out => {
                        steamcmd_error =
                            Some("SteamCMD a dépassé le délai de 30 minutes".to_string());
                    }
                    Ok(_) => {
                        steamcmd_error =
                            Some("SteamCMD n'a pas produit de build Proton".to_string());
                    }
                    Err(_) => steamcmd_error = Some("SteamCMD n'a pas pu démarrer".to_string()),
                }
            }
            Err(error) => steamcmd_error = Some(error),
        }
    }
    let suffix = steamcmd_error
        .map(|error| format!(" ({error})"))
        .unwrap_or_default();
    Err(format!(
        "{} introuvable dans Steam et SteamCMD n'a pas pu le télécharger{suffix}. Installe-le depuis Steam (Bibliothèque → Outils), puis réessaie.",
        channel.label()
    ))
}

fn ensure_steamcmd(progress: &Arc<Mutex<InstallProgress>>) -> Result<PathBuf, String> {
    if let Some(program) = find_on_path("steamcmd") {
        return Ok(program);
    }
    let dir = config::data_dir().join("tools").join("steamcmd");
    let script = dir.join("steamcmd.sh");
    if script.is_file() {
        return Ok(script);
    }
    std::fs::create_dir_all(&dir).map_err(|_| "dossier SteamCMD inaccessible".to_string())?;
    let client = github_client()?;
    let archive = dir.join("steamcmd_linux.tar.gz");
    set_progress(progress, "Téléchargement de SteamCMD", Some(2.0));
    download(&client, STEAMCMD_URL, &archive, 0, progress)?;
    set_progress(progress, "Extraction de SteamCMD", Some(4.0));
    crate::unpack::unpack(&archive, &dir)?;
    let _ = std::fs::remove_file(&archive);
    if script.is_file() {
        Ok(script)
    } else {
        Err("SteamCMD extrait sans steamcmd.sh".to_string())
    }
}

fn find_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn find_steam_build(channel: Channel) -> Option<PathBuf> {
    let mut found: Vec<(u64, PathBuf)> = Vec::new();
    for root in crate::proton::steam_root_candidates() {
        for base in [
            root.join("steamapps/common"),
            root.join("compatibilitytools.d"),
        ] {
            let Ok(entries) = std::fs::read_dir(&base) else {
                continue;
            };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() || !dir.join("proton").is_file() {
                    continue;
                }
                let Some(name) = dir
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                else {
                    continue;
                };
                if steam_name_matches(channel, &name) {
                    found.push((version_weight(&name), dir));
                }
            }
        }
    }
    found
        .into_iter()
        .max_by_key(|(weight, _)| *weight)
        .map(|(_, dir)| dir)
}

fn steam_name_matches(channel: Channel, name: &str) -> bool {
    let lower = name.to_lowercase();
    match channel {
        Channel::Proton => {
            lower.starts_with("proton ")
                && !lower.contains("experimental")
                && !lower.contains("hotfix")
                && !lower.contains("runtime")
                && !lower.contains("next")
        }
        Channel::Experimental => lower.starts_with("proton") && lower.contains("experimental"),
        Channel::CachyOs | Channel::Ge => false,
    }
}

fn version_weight(name: &str) -> u64 {
    let mut weight: u64 = 0;
    let mut current: Option<u64> = None;
    for ch in name.chars() {
        if let Some(d) = ch.to_digit(10) {
            current = Some(
                current
                    .unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(d as u64),
            );
        } else if let Some(n) = current.take() {
            weight = weight.saturating_mul(1000).saturating_add(n.min(999));
        }
    }
    if let Some(n) = current {
        weight = weight.saturating_mul(1000).saturating_add(n.min(999));
    }
    weight
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

fn github_client() -> Result<reqwest::blocking::Client, String> {
    github_client_with_timeout(DOWNLOAD_TIMEOUT)
}

fn github_client_with_timeout(timeout: Duration) -> Result<reqwest::blocking::Client, String> {
    crate::net::public_client(timeout, &crate::artwork::user_agent())
}

fn fetch_github(repo: &str) -> Result<GithubRelease, String> {
    fetch_github_with_timeout(repo, DOWNLOAD_TIMEOUT)
}

fn fetch_github_with_timeout(repo: &str, timeout: Duration) -> Result<GithubRelease, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let response = github_client_with_timeout(timeout)?
        .get(url)
        .send()
        .map_err(|_| "release Proton inaccessible".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "release Proton inaccessible (HTTP {})",
            response.status()
        ));
    }
    crate::net::json(response, crate::net::MAX_JSON, "release Proton")
        .map_err(|_| "release Proton illisible".to_string())
}

fn asset_matches(channel: Channel, name: &str) -> bool {
    match channel {
        Channel::Ge => name.starts_with("GE-Proton") && name.ends_with("-x86_64.tar.gz"),
        Channel::CachyOs => {
            name.starts_with("proton-cachyos")
                && name.ends_with("-x86_64.tar.xz")
                && !name.contains("-v3-")
                && !name.contains("_v3")
        }
        Channel::Proton | Channel::Experimental => false,
    }
}

fn verify_file_digest(path: &Path, expected_hex: &str) -> Result<(), String> {
    use std::fmt::Write as _;

    let mut file = std::fs::File::open(path).map_err(|_| "archive Proton illisible".to_string())?;
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| "archive Proton illisible".to_string())?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    let digest = context.finish();
    let mut actual = String::with_capacity(64);
    for byte in digest.as_ref() {
        let _ = write!(actual, "{byte:02x}");
    }
    if actual.eq_ignore_ascii_case(expected_hex) {
        Ok(())
    } else {
        Err("le digest SHA-256 de l'archive Proton ne correspond pas".to_string())
    }
}

fn download(
    client: &reqwest::blocking::Client,
    url: &str,
    target: &Path,
    expected: u64,
    progress: &Arc<Mutex<InstallProgress>>,
) -> Result<(), String> {
    if expected > MAX_ARCHIVE_BYTES {
        return Err("archive Proton trop volumineuse".to_string());
    }
    set_progress(progress, "Téléchargement de Proton", Some(5.0));
    let mut response = client
        .get(url)
        .send()
        .map_err(|_| "téléchargement Proton impossible".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "téléchargement Proton impossible (HTTP {})",
            response.status()
        ));
    }
    let total = response.content_length().unwrap_or(expected);
    if total > MAX_ARCHIVE_BYTES {
        return Err("archive Proton trop volumineuse".to_string());
    }
    let mut file =
        std::fs::File::create(target).map_err(|_| "archive Proton non créée".to_string())?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut written = 0u64;
    loop {
        let read = response
            .read(&mut buffer)
            .map_err(|_| "téléchargement Proton interrompu".to_string())?;
        if read == 0 {
            break;
        }
        written = written.saturating_add(read as u64);
        if written > MAX_ARCHIVE_BYTES {
            return Err("archive Proton trop volumineuse".to_string());
        }
        file.write_all(&buffer[..read])
            .map_err(|_| "archive Proton non écrite".to_string())?;
        if total > 0 {
            let percent = 5.0 + (written as f32 / total as f32) * 88.0;
            set_progress(progress, "Téléchargement de Proton", Some(percent));
        }
    }
    file.sync_all()
        .map_err(|_| "archive Proton non écrite".to_string())?;
    if expected != 0 && written != expected {
        return Err("taille téléchargée différente de la release Proton".to_string());
    }
    Ok(())
}

fn move_contents(source: &Path, target: &Path) -> Result<(), String> {
    let entries =
        std::fs::read_dir(source).map_err(|_| "extraction Proton illisible".to_string())?;
    for entry in entries.flatten() {
        let from = entry.path();
        let name = entry.file_name();
        let to = target.join(&name);
        if to.exists() {
            if to.is_dir() {
                std::fs::remove_dir_all(&to)
                    .map_err(|_| "ancien fichier Proton non supprimé".to_string())?;
            } else {
                std::fs::remove_file(&to)
                    .map_err(|_| "ancien fichier Proton non supprimé".to_string())?;
            }
        }
        std::fs::rename(&from, &to).map_err(|_| "build Proton non déplacé".to_string())?;
    }
    Ok(())
}

fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
    std::fs::create_dir_all(target).map_err(|_| "dossier Proton importé non créé".to_string())?;
    for entry in std::fs::read_dir(source)
        .map_err(|_| "build Proton Steam illisible".to_string())?
        .flatten()
    {
        let from = entry.path();
        let to = target.join(entry.file_name());
        let kind = entry
            .file_type()
            .map_err(|_| "entrée Proton Steam illisible".to_string())?;
        if kind.is_symlink() {
            let link =
                std::fs::read_link(&from).map_err(|_| "lien Proton Steam illisible".to_string())?;
            std::os::unix::fs::symlink(link, &to)
                .map_err(|_| "lien Proton Steam non copié".to_string())?;
        } else if kind.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|_| "fichier Proton Steam non copié".to_string())?;
        }
    }
    Ok(())
}

fn commit(channel: Channel, stage: &Path) -> Result<(), String> {
    let dir = channel_dir(channel);
    let backup = managed_root().join(format!(".{}-old", channel.id()));
    if backup.exists() {
        std::fs::remove_dir_all(&backup)
            .map_err(|_| "ancienne sauvegarde Proton non supprimée".to_string())?;
    }
    if dir.exists() {
        std::fs::rename(&dir, &backup)
            .map_err(|_| "ancien build Proton non déplacé".to_string())?;
    }
    if let Err(error) = std::fs::rename(stage, &dir) {
        if backup.exists() {
            let _ = std::fs::rename(&backup, &dir);
        }
        return Err(format!(
            "impossible d'activer {} : {error}",
            channel.label()
        ));
    }
    let _ = std::fs::remove_dir_all(&backup);
    Ok(())
}

pub fn remove(channel_id: &str) -> Result<(), String> {
    let channel = Channel::from_id(channel_id).ok_or_else(|| "canal Proton inconnu".to_string())?;
    let _guard = MAINTENANCE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let dir = channel_dir(channel);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|_| format!("{} n'a pas pu être supprimé", channel.label()))?;
    }
    Ok(())
}

fn metadata(dir: &Path) -> Option<Metadata> {
    let bytes = std::fs::read(dir.join(".quark-proton.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_metadata(
    dir: &Path,
    tag: Option<String>,
    source: &str,
    links_version: Option<u32>,
) -> Result<(), String> {
    let metadata = Metadata {
        tag,
        installed_at: Some(config::now_ts()),
        source: Some(source.to_string()),
        links_version,
    };
    let bytes = serde_json::to_vec_pretty(&metadata)
        .map_err(|_| "métadonnées Proton illisibles".to_string())?;
    std::fs::write(dir.join(".quark-proton.json"), bytes)
        .map_err(|_| "métadonnées Proton non écrites".to_string())
}

fn set_progress(progress: &Arc<Mutex<InstallProgress>>, stage: &str, percent: Option<f32>) {
    let mut state = progress.lock().unwrap_or_else(|poison| poison.into_inner());
    state.stage = stage.to_string();
    if let Some(percent) = percent {
        state.percent = Some(percent.clamp(0.0, 100.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_liens_du_prefixe_proton_sont_repares() {
        let root = std::env::temp_dir().join(format!(
            "quark-proton-repair-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let lib64 = root.join("files/lib/wine/x86_64-windows");
        let lib32 = root.join("files/lib/wine/i386-windows");
        let pfx64 = root.join("files/share/default_pfx/drive_c/windows/system32");
        let pfx32 = root.join("files/share/default_pfx/drive_c/windows/syswow64");
        let ado = root
            .join("files/share/default_pfx/drive_c/Program Files (x86)/Common Files/System/ADO");
        let ie = root.join("files/share/default_pfx/drive_c/Program Files (x86)/Internet Explorer");
        for dir in [&lib64, &lib32, &pfx64, &pfx32, &ado] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(lib64.join("d3d8.dll"), b"d3d8").unwrap();
        std::fs::write(lib64.join("nvcuda.dll"), b"nvcuda").unwrap();
        std::fs::write(lib32.join("d3d8.dll"), b"d3d8-32").unwrap();
        std::fs::write(lib32.join("iexplore.exe"), b"ie").unwrap();
        std::fs::write(lib32.join("msado15.dll"), b"ado").unwrap();
        assert!(is_broken(&root));
        assert_eq!(repair_symlinks(&root).unwrap(), 5);
        assert_eq!(std::fs::read(pfx64.join("d3d8.dll")).unwrap(), b"d3d8");
        assert_eq!(std::fs::read(pfx64.join("nvcuda.dll")).unwrap(), b"nvcuda");
        assert_eq!(std::fs::read(pfx32.join("d3d8.dll")).unwrap(), b"d3d8-32");
        assert!(ie.is_dir());
        assert_eq!(std::fs::read(ie.join("iexplore.exe")).unwrap(), b"ie");
        assert_eq!(std::fs::read(ado.join("msado15.dll")).unwrap(), b"ado");
        assert!(!is_broken(&root));
        assert_eq!(repair_symlinks(&root).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_chemin_relatif_d_un_lien_proton_est_calcule() {
        let from = Path::new("/build/files/share/default_pfx/drive_c/windows/system32");
        let to = Path::new("/build/files/lib/wine/x86_64-windows/d3d8.dll");
        assert_eq!(
            relative_link(from, to),
            PathBuf::from("../../../../../lib/wine/x86_64-windows/d3d8.dll")
        );
    }

    #[cfg(unix)]
    #[test]
    fn nvcuda_manquant_est_signale() {
        let root = std::env::temp_dir().join(format!(
            "quark-proton-nvcuda-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("files/lib/wine/x86_64-windows");
        let pfx = root.join("files/share/default_pfx/drive_c/windows/system32");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&pfx).unwrap();
        std::fs::write(lib.join("d3d8.dll"), b"d3d8").unwrap();
        std::fs::write(lib.join("nvcuda.dll"), b"nvcuda").unwrap();
        std::os::unix::fs::symlink(
            "../../../../../lib/wine/x86_64-windows/d3d8.dll",
            pfx.join("d3d8.dll"),
        )
        .unwrap();
        assert!(is_broken(&root));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn un_lien_casse_est_remplace() {
        let root = std::env::temp_dir().join(format!(
            "quark-proton-dangling-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("files/lib/wine/x86_64-windows");
        let pfx = root.join("files/share/default_pfx/drive_c/windows/system32");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&pfx).unwrap();
        std::fs::write(lib.join("d3d8.dll"), b"d3d8").unwrap();
        std::os::unix::fs::symlink(
            "../../../../../lib/wine/x86_64-windows/absent.dll",
            pfx.join("d3d8.dll"),
        )
        .unwrap();
        assert!(is_broken(&root));
        assert_eq!(repair_symlinks(&root).unwrap(), 1);
        assert_eq!(std::fs::read(pfx.join("d3d8.dll")).unwrap(), b"d3d8");
        assert_eq!(repair_symlinks(&root).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn un_lien_vers_un_mauvais_fichier_est_remplace() {
        let root = std::env::temp_dir().join(format!(
            "quark-proton-wrong-target-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let lib = root.join("files/lib/wine/x86_64-windows");
        let pfx = root.join("files/share/default_pfx/drive_c/windows/system32");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&pfx).unwrap();
        std::fs::write(lib.join("d3d8.dll"), b"d3d8").unwrap();
        std::fs::write(lib.join("wrong.dll"), b"wrong").unwrap();
        std::os::unix::fs::symlink(
            "../../../../../lib/wine/x86_64-windows/wrong.dll",
            pfx.join("d3d8.dll"),
        )
        .unwrap();
        assert!(is_broken(&root));
        assert_eq!(repair_symlinks(&root).unwrap(), 1);
        assert_eq!(std::fs::read(pfx.join("d3d8.dll")).unwrap(), b"d3d8");
        assert_eq!(repair_symlinks(&root).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_ancien_build_demande_une_mise_a_jour() {
        assert!(needs_update(true, true, None));
        assert!(!needs_update(true, true, Some(LINKS_VERSION)));
        assert!(!needs_update(false, true, None));
        assert!(!needs_update(true, false, None));
    }

    #[test]
    fn l_etat_des_liens_est_serialise_en_camel_case() {
        let row = ChannelStatus {
            id: "ge".to_string(),
            label: "GE-Proton".to_string(),
            source: "GitHub".to_string(),
            installed: true,
            version: None,
            broken: false,
            needs_update: true,
        };
        let json = serde_json::to_value(row).unwrap();
        assert_eq!(json["needsUpdate"], true);
    }

    #[test]
    fn les_metadonnees_retiennent_la_version_des_liens() {
        let meta = Metadata {
            tag: Some("GE-Proton11-17".to_string()),
            installed_at: None,
            source: None,
            links_version: Some(LINKS_VERSION),
        };
        let bytes = serde_json::to_vec(&meta).unwrap();
        let parsed: Metadata = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed.links_version, Some(LINKS_VERSION));
        let old: Metadata = serde_json::from_slice(br#"{"tag":"GE-Proton11-17"}"#).unwrap();
        assert_eq!(old.links_version, None);
    }

    #[test]
    fn les_quatre_canaux_ont_un_identifiant_unique() {
        let ids: Vec<&str> = Channel::ALL.iter().map(|channel| channel.id()).collect();
        assert_eq!(ids, ["proton", "experimental", "cachyos", "ge"]);
        assert_eq!(Channel::from_id("ge"), Some(Channel::Ge));
        assert_eq!(Channel::from_id("inconnu"), None);
    }

    #[test]
    fn les_assets_linux_x86_64_sont_selectionnes() {
        assert!(asset_matches(Channel::Ge, "GE-Proton11-17-x86_64.tar.gz"));
        assert!(!asset_matches(Channel::Ge, "GE-Proton11-17-x86_64.tar.xz"));
        assert!(asset_matches(
            Channel::CachyOs,
            "proton-cachyos-11.0-20261015-slr-x86_64.tar.xz"
        ));
        assert!(!asset_matches(
            Channel::CachyOs,
            "proton-cachyos-11.0-20261015-slr-x86_64_v3.tar.xz"
        ));
        assert!(!asset_matches(
            Channel::CachyOs,
            "proton-cachyos-11.0-20261015-slr-aarch64.tar.xz"
        ));
    }

    #[test]
    fn les_noms_steam_distinguent_stable_et_experimental() {
        assert!(steam_name_matches(Channel::Proton, "Proton 11.0"));
        assert!(steam_name_matches(Channel::Proton, "Proton 11.0-3"));
        assert!(!steam_name_matches(
            Channel::Proton,
            "Proton - Experimental"
        ));
        assert!(!steam_name_matches(Channel::Proton, "Proton Hotfix"));
        assert!(steam_name_matches(
            Channel::Experimental,
            "Proton - Experimental"
        ));
        assert!(steam_name_matches(
            Channel::Experimental,
            "Proton Experimental"
        ));
    }

    #[test]
    fn le_poids_de_version_ordonne_les_builds_steam() {
        assert!(version_weight("Proton 11.0-3") > version_weight("Proton 11.0"));
        assert!(version_weight("Proton 11.0") > version_weight("Proton 10.0"));
    }

    #[test]
    fn seules_les_versions_plus_recentes_sont_proposees() {
        assert!(is_newer("GE-Proton11-18", Some("GE-Proton11-17")));
        assert!(!is_newer("GE-Proton11-17", Some("GE-Proton11-17")));
        assert!(!is_newer("GE-Proton11-16", Some("GE-Proton11-17")));
        assert!(is_newer("GE-Proton11-17", None));
        assert!(is_newer(
            "cachyos-11.0-20261022-slr",
            Some("cachyos-11.0-20261015-slr")
        ));
    }
}
