use super::gamebanana::parse_gamebanana_files;
use super::nexus::{NexusDownloadLink, NexusFiles};
use super::{InstalledMod, MAX_MOD_DOWNLOAD, ModItem, Report};
use crate::config::{Game, data_dir};
use reqwest::blocking::Client;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Dossier où les mods du jeu sont déposés : l'édition active, sinon le
/// dossier de l'exécutable.
pub fn mods_root(game: &Game) -> Result<PathBuf, String> {
    let root = game
        .active_installation()
        .and_then(|installation| installation.path.as_deref())
        .filter(|path| !path.trim().is_empty())
        .map(|path| PathBuf::from(crate::config::expand_tilde(path)))
        .or_else(|| game.exe_path().parent().map(Path::to_path_buf))
        .ok_or_else(|| "Dossier du jeu introuvable.".to_string())?;
    if !root.is_dir() {
        return Err(format!("Dossier du jeu introuvable : {}", root.display()));
    }
    Ok(root)
}

pub(super) fn safe_mod_id(name: &str) -> String {
    let value: String = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if value.is_empty() {
        "mod".to_string()
    } else {
        value
    }
}

pub(super) fn manifest_dir(root: &Path) -> PathBuf {
    root.join(".quark-mods")
}

pub(super) fn manifest_path(root: &Path, id: &str) -> PathBuf {
    manifest_dir(root).join(format!("{id}.json"))
}

/// Dossier interne de Quark : une archive ou un manifeste ne doit jamais y
/// écrire, sous peine d'écraser les manifestes des autres mods.
pub(super) fn is_reserved(rel: &Path) -> bool {
    rel.components().next().is_some_and(|component| {
        component
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(".quark-mods")
    })
}

/// Dossier de travail unique : deux installations du même mod lancées dans la
/// même seconde ne doivent pas supprimer le staging l'une de l'autre.
pub(super) fn staging_dir(id: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    data_dir()
        .join("mods-staging")
        .join(format!("{}-{id}-{nanos}", std::process::id()))
}

/// Liste les mods installés par Quark dans le dossier du jeu.
pub(crate) fn installed_mods(root: &Path) -> Vec<InstalledMod> {
    let Ok(entries) = std::fs::read_dir(manifest_dir(root)) else {
        return Vec::new();
    };
    let mut mods: Vec<InstalledMod> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| serde_json::from_str::<InstalledMod>(&text).ok())
        .collect();
    mods.sort_by_key(|a| a.name.to_lowercase());
    mods
}

/// Marque les cartes déjà installées et joint leur chemin.
pub fn mark_installed(report: &mut Report, root: &Path) {
    let installed = installed_mods(root);
    for item in &mut report.items {
        let id = safe_mod_id(&item.name);
        if let Some(found) = installed
            .iter()
            .find(|entry| entry.id == id && entry.source == item.source)
        {
            item.installed = true;
            item.install_path = Some(manifest_path(root, &id).display().to_string());
            if item.version.is_empty() {
                item.version = found.version.clone();
            }
        }
    }
    report.installed = installed;
}

pub(crate) fn mod_download_dir(game: &Game) -> Result<PathBuf, String> {
    let dir = mods_root(game)?.join("mods").join("Quark");
    std::fs::create_dir_all(&dir).map_err(|_| "dossier de mods non créé".to_string())?;
    Ok(dir)
}

pub fn download_gamebanana(game: &Game, item: &ModItem) -> Result<PathBuf, String> {
    let id = item
        .url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|part| part.chars().all(|ch| ch.is_ascii_digit()))
        .ok_or_else(|| "identifiant GameBanana introuvable".to_string())?;
    let client = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(format!("https://gamebanana.com/apiv11/Mod/{id}/Files"))
        .send()
        .map_err(|error| format!("GameBanana injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GameBanana a répondu {}",
            response.status().as_u16()
        ));
    }
    let text = response
        .text()
        .map_err(|error| format!("fichiers GameBanana illisibles : {error}"))?;
    let file = parse_gamebanana_files(&text)?
        .into_iter()
        .next()
        .ok_or_else(|| "Aucun fichier téléchargeable sur GameBanana.".to_string())?;
    let filename = Path::new(&file.name)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("mod");
    let dir = mod_download_dir(game)?.join(safe_mod_id(&item.name));
    std::fs::create_dir_all(&dir).map_err(|_| "dossier de mods non créé".to_string())?;
    let path = dir.join(filename);
    download_to(&file.url, &path)?;
    Ok(path)
}

pub fn nexus_download_for(game: &Game, item: &ModItem, key: &str) -> Result<PathBuf, String> {
    let client = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|error| error.to_string())?;
    nexus_download(&client, game, item, key)
}

pub(crate) fn nexus_download(
    client: &Client,
    game: &Game,
    item: &ModItem,
    key: &str,
) -> Result<PathBuf, String> {
    if key.trim().is_empty() {
        return Err("Une clé API Nexus Mods est requise pour télécharger.".to_string());
    }
    let mod_id = item
        .url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|part| part.chars().all(|ch| ch.is_ascii_digit()))
        .ok_or_else(|| "identifiant Nexus Mods introuvable".to_string())?;
    let domain = item
        .url
        .split("nexusmods.com/")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .filter(|part| !part.is_empty())
        .unwrap_or(&game.mod_sources.nexus)
        .to_string();
    let files = client
        .get(format!(
            "https://api.nexusmods.com/v1/games/{domain}/mods/{mod_id}/files.json"
        ))
        .header("apikey", key)
        .send()
        .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
    if files.status().as_u16() == 403 {
        return Err(
            "Nexus Mods : téléchargement manuel nécessaire ; ouvre la page du mod.".to_string(),
        );
    }
    if !files.status().is_success() {
        return Err(format!("Nexus Mods a répondu {}", files.status().as_u16()));
    }
    let files: NexusFiles = files
        .json()
        .map_err(|error| format!("fichiers Nexus illisibles : {error}"))?;
    let file = files
        .files
        .iter()
        .find(|file| file.is_primary)
        .or_else(|| {
            files
                .files
                .iter()
                .find(|file| file.category_name.eq_ignore_ascii_case("MAIN"))
        })
        .or_else(|| files.files.first())
        .ok_or_else(|| "Aucun fichier téléchargeable sur Nexus Mods.".to_string())?;
    let links = client
        .get(format!(
            "https://api.nexusmods.com/v1/games/{domain}/mods/{mod_id}/files/{}/download_link.json",
            file.file_id
        ))
        .header("apikey", key)
        .send()
        .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
    if links.status().as_u16() == 403 {
        return Err(
            "Nexus Mods : téléchargement manuel nécessaire ; ouvre la page du mod.".to_string(),
        );
    }
    if !links.status().is_success() {
        return Err(format!("Nexus Mods a répondu {}", links.status().as_u16()));
    }
    let links: Vec<NexusDownloadLink> = links
        .json()
        .map_err(|error| format!("lien Nexus illisible : {error}"))?;
    let link = links
        .into_iter()
        .find(|link| !link.uri.trim().is_empty())
        .ok_or_else(|| "Lien de téléchargement Nexus introuvable.".to_string())?;
    let filename = Path::new(&file.file_name)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("mod");
    let dir = mod_download_dir(game)?.join(safe_mod_id(&item.name));
    std::fs::create_dir_all(&dir).map_err(|_| "dossier de mods non créé".to_string())?;
    let path = dir.join(filename);
    download_to(&link.uri, &path)?;
    Ok(path)
}

pub(super) fn download_to(url: &str, path: &Path) -> Result<(), String> {
    crate::net::validate_public_https(url, false)?;
    let client = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        // Chaque saut est validé avant d'être suivi : une redirection vers le
        // réseau local ne doit jamais être contactée.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("trop de redirections");
            }
            if crate::net::validate_public_https(attempt.url().as_str(), false).is_err() {
                return attempt.error("redirection vers un hôte interdit");
            }
            attempt.follow()
        }))
        .build()
        .map_err(|error| format!("téléchargement du mod impossible : {error}"))?;
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("téléchargement du mod impossible : {error}"))?;
    crate::net::validate_public_https(response.url().as_str(), false)?;
    if !response.status().is_success() {
        return Err(format!(
            "le serveur du mod a répondu {}",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_MOD_DOWNLOAD)
    {
        return Err("archive de mod trop volumineuse".to_string());
    }
    let mut file =
        std::fs::File::create(path).map_err(|_| "archive de mod non créée".to_string())?;
    let copied = std::io::copy(&mut response.take(MAX_MOD_DOWNLOAD + 1), &mut file)
        .map_err(|_| "téléchargement du mod interrompu".to_string())?;
    if copied > MAX_MOD_DOWNLOAD {
        return Err("archive de mod trop volumineuse".to_string());
    }
    Ok(())
}
