//! Bibliothèque et installation itch.io.
//!
//! L'API moderne `api.itch.io` liste les clés de téléchargement possédées,
//! puis les fichiers publiés par le développeur. Une clé API personnelle est
//! nécessaire : elle est stockée dans `credentials.json` et n'est jamais
//! affichée ni journalisée.
//!
//! L'installation télécharge l'archive Windows publiée et l'extrait dans un
//! dossier propre au jeu. Les uploads qui ne sont pas des archives (installeur
//! `.exe`, `.dmg`, `.apk`…) restent visibles dans la bibliothèque mais doivent
//! être installés manuellement : Quark ne lance pas un installeur opaque.

use super::model::{
    CapabilityState, GameCapabilities, InstallState, Provider, ProviderGame, ProviderGameKey,
};
use super::runner::InstallProgress;
use crate::net;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const API: &str = "https://api.itch.io";
const PAGE_SIZE: u32 = 500;
const MAX_PAGES: u32 = 200;

fn client() -> Result<reqwest::blocking::Client, String> {
    crate::artwork::http()
}

fn check_response(
    response: reqwest::blocking::Response,
) -> Result<reqwest::blocking::Response, String> {
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        let detail = net::text(response, net::MAX_JSON, "réponse itch.io").unwrap_or_default();
        let detail = api_error(&detail).unwrap_or_else(|| "clé refusée".to_string());
        return Err(format!(
            "itch.io a refusé la clé API ({detail}) : vérifie-la dans Paramètres → Boutiques & outils"
        ));
    }
    if !status.is_success() {
        let detail = net::text(response, net::MAX_JSON, "réponse itch.io").unwrap_or_default();
        let detail = api_error(&detail).unwrap_or_else(|| status.to_string());
        return Err(format!("itch.io a répondu {detail}"));
    }
    Ok(response)
}

fn api_get(
    api_key: &str,
    path: &str,
    query: &[(&str, String)],
) -> Result<reqwest::blocking::Response, String> {
    let key = valid_key(api_key)?;
    let response = client()?
        .get(format!("{API}{path}"))
        .bearer_auth(key)
        .header(reqwest::header::ACCEPT, "application/json")
        .query(query)
        .timeout(Duration::from_secs(30))
        .send()
        .map_err(|_| "itch.io injoignable".to_string())?;
    check_response(response)
}

/// Requête de téléchargement d'un fichier. Le client dédié n'a aucun délai
/// total (un jeu itch.io peut annoncer 20 Gio) : seuls la connexion et
/// l'inactivité de lecture sont bornées, avec les mêmes contrôles de
/// redirection que les autres téléchargements.
fn api_download(
    api_key: &str,
    path: &str,
    query: &[(&str, String)],
) -> Result<reqwest::blocking::Response, String> {
    let key = valid_key(api_key)?;
    let response = crate::artwork::download_http()?
        .get(format!("{API}{path}"))
        .bearer_auth(key)
        .header(reqwest::header::ACCEPT, "application/json")
        .query(query)
        .send()
        .map_err(|_| "itch.io injoignable".to_string())?;
    check_response(response)
}

fn valid_key(api_key: &str) -> Result<&str, String> {
    let key = api_key.trim();
    if key.is_empty() || key.len() > 512 || key.chars().any(char::is_whitespace) {
        return Err("clé API itch.io absente ou invalide".to_string());
    }
    Ok(key)
}

fn api_error(body: &str) -> Option<String> {
    let root: Value = serde_json::from_str(body).ok()?;
    let errors = root.get("errors")?.as_array()?;
    let messages: Vec<&str> = errors
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|message| !message.is_empty())
        .collect();
    (!messages.is_empty()).then(|| messages.join(" · "))
}

/// Vérifie une clé et renvoie le nom du compte itch.io. Sert au bouton
/// « Enregistrer » avant de persister une clé refusée.
pub fn check(api_key: &str) -> Result<String, String> {
    let response = api_get(api_key, "/profile", &[])?;
    let root = read_json(response, "profil itch.io")?;
    let user = root.get("user").unwrap_or(&root);
    let name = ["display_name", "username"]
        .iter()
        .find_map(|key| user.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty());
    Ok(name.unwrap_or("compte itch.io").to_string())
}

fn read_json(response: reqwest::blocking::Response, label: &str) -> Result<Value, String> {
    let text =
        net::text(response, net::MAX_JSON, label).map_err(|_| format!("{label} illisible"))?;
    if let Some(error) = api_error(&text) {
        return Err(format!("itch.io : {error}"));
    }
    serde_json::from_str(&text).map_err(|_| format!("{label} illisible"))
}

/// Une clé de téléchargement possédée. `download_key_id` est distinct de
/// l'identifiant du jeu : c'est lui qui autorise le téléchargement payant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadKey {
    pub id: u64,
    pub game_id: u64,
    pub title: String,
    pub url: Option<String>,
    pub cover_url: Option<String>,
    pub traits: Vec<String>,
    pub created_at: String,
}

fn numeric_id(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn http_url(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .map(str::to_string)
}

/// Lit une page de `/profile/owned-keys`. Une même boutique peut renvoyer
/// plusieurs clés pour un jeu (achat puis bundle) : la plus récente gagne.
pub fn parse_owned_keys(body: &str) -> Result<Vec<DownloadKey>, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| "bibliothèque itch.io illisible".to_string())?;
    parse_owned_keys_value(&root)
}

fn parse_owned_keys_value(root: &Value) -> Result<Vec<DownloadKey>, String> {
    let keys = root
        .get("owned_keys")
        .and_then(Value::as_array)
        .ok_or_else(|| "bibliothèque itch.io illisible".to_string())?;
    let mut parsed = Vec::with_capacity(keys.len());
    for entry in keys {
        let Some(id) = numeric_id(entry.get("id").unwrap_or(&Value::Null)) else {
            continue;
        };
        let Some(game_id) = numeric_id(entry.get("game_id").unwrap_or(&Value::Null)) else {
            continue;
        };
        let game = entry.get("game").unwrap_or(&Value::Null);
        let title = game
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let traits = game
            .get("traits")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        parsed.push(DownloadKey {
            id,
            game_id,
            title: if title.is_empty() {
                format!("Jeu itch.io {game_id}")
            } else {
                title
            },
            url: http_url(game.get("url")),
            cover_url: http_url(game.get("cover_url")),
            traits,
            created_at: entry
                .get("created_at")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        });
    }
    // Les clés sont déjà triées du plus récent au plus ancien par l'API. On
    // garde la première rencontrée pour chaque jeu.
    let mut seen = std::collections::HashSet::new();
    parsed.retain(|key| seen.insert(key.game_id));
    Ok(parsed)
}

/// Décision de pagination d'une page de `/profile/owned-keys`. `complete` est
/// faux quand le plafond de pages est atteint alors que la dernière page lue
/// était pleine : l'API peut encore renvoyer des clés et la liste peut être
/// tronquée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PageStep {
    stop: bool,
    complete: bool,
}

fn page_step(page: u32, raw_count: usize, parsed_empty: bool, single_game: bool) -> PageStep {
    if raw_count == 0 {
        return PageStep {
            stop: true,
            complete: true,
        };
    }
    let short_page = raw_count < PAGE_SIZE as usize;
    if single_game || short_page {
        return PageStep {
            stop: true,
            complete: true,
        };
    }
    if parsed_empty {
        // Page pleine dont aucune clé n'est exploitable : on s'arrête, sans
        // preuve que la suite soit vide.
        return PageStep {
            stop: true,
            complete: false,
        };
    }
    if page >= MAX_PAGES {
        return PageStep {
            stop: true,
            complete: false,
        };
    }
    PageStep {
        stop: false,
        complete: false,
    }
}

fn owned_keys(api_key: &str, game_id: Option<u64>) -> Result<(Vec<DownloadKey>, bool), String> {
    let mut all = Vec::new();
    let mut complete = false;
    for page in 1..=MAX_PAGES {
        let mut query = vec![
            ("page", page.to_string()),
            ("per_page", PAGE_SIZE.to_string()),
        ];
        if let Some(game_id) = game_id {
            query.push(("game_ids", game_id.to_string()));
        }
        let response = api_get(api_key, "/profile/owned-keys", &query)?;
        let root = read_json(response, "bibliothèque itch.io")?;
        // La taille de la page se lit sur la réponse brute : `parse_owned_keys`
        // retire les doublons d'un même jeu (achat puis bundle), ce qui rendrait
        // une page pleine plus courte qu'elle ne l'est et couperait la suite.
        let raw_count = root
            .get("owned_keys")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        // Une réponse sans liste `owned_keys` reste une erreur, pas une
        // bibliothèque vide : on analyse la page avant de tester sa taille.
        let keys = parse_owned_keys_value(&root)?;
        let step = page_step(page, raw_count, keys.is_empty(), game_id.is_some());
        all.extend(keys);
        if step.stop {
            complete = step.complete;
            break;
        }
    }
    let mut seen = std::collections::HashSet::new();
    all.retain(|key| seen.insert(key.game_id));
    Ok((all, complete))
}

/// Résultat d'une synchronisation de bibliothèque itch.io, avec sa complétude.
#[derive(Debug, Clone)]
pub struct LibrarySync {
    pub games: Vec<ProviderGame>,
    /// Vrai seulement si toutes les pages de clés ont été lues (page vide ou
    /// incomplète). Faux si le plafond de pages a coupé la lecture : la liste
    /// peut être tronquée.
    pub complete: bool,
}

pub fn library_report(api_key: &str, fetched_at: i64) -> Result<LibrarySync, String> {
    let (keys, complete) = owned_keys(api_key, None)?;
    let games = keys
        .into_iter()
        .map(|key| ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Itch,
                product_id: key.game_id.to_string(),
            },
            title: key.title,
            owned: true,
            cover_url: key.cover_url,
            install_state: InstallState::NotInstalled,
            capabilities: GameCapabilities {
                achievements: CapabilityState::Unsupported(
                    "itch.io ne publie pas de succès dans son API".to_string(),
                ),
                cloud_saves: CapabilityState::Unsupported(
                    "itch.io ne fournit pas de sauvegarde cloud".to_string(),
                ),
            },
            last_synced: Some(fetched_at),
            ..Default::default()
        })
        .collect();
    Ok(LibrarySync { games, complete })
}

pub fn library(api_key: &str, fetched_at: i64) -> Result<Vec<ProviderGame>, String> {
    library_report(api_key, fetched_at).map(|sync| sync.games)
}

fn find_key(api_key: &str, game_id: &str) -> Result<DownloadKey, String> {
    let id = game_id
        .trim()
        .parse::<u64>()
        .map_err(|_| "identifiant itch.io invalide".to_string())?;
    owned_keys(api_key, Some(id))?
        .0
        .into_iter()
        .find(|key| key.game_id == id)
        .ok_or_else(|| "ce jeu n'est plus dans la bibliothèque itch.io".to_string())
}

/// Un fichier publié par le développeur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub id: u64,
    pub filename: String,
    pub size: Option<u64>,
    pub updated_at: String,
    pub traits: Vec<String>,
}

fn trait_names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Some(Value::Object(map)) => map
            .iter()
            .filter(|(_, value)| value.as_bool().unwrap_or(false))
            .map(|(name, _)| name.clone())
            .collect(),
        _ => Vec::new(),
    }
}

pub fn parse_uploads(body: &str) -> Result<Vec<Upload>, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| "fichiers itch.io illisibles".to_string())?;
    let uploads = root
        .get("uploads")
        .and_then(Value::as_array)
        .ok_or_else(|| "fichiers itch.io illisibles".to_string())?;
    let mut parsed = Vec::new();
    for entry in uploads {
        let Some(id) = numeric_id(entry.get("id").unwrap_or(&Value::Null)) else {
            continue;
        };
        let filename = entry
            .get("filename")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if filename.is_empty() {
            continue;
        }
        parsed.push(Upload {
            id,
            filename,
            size: entry.get("size").and_then(Value::as_u64),
            updated_at: entry
                .get("updated_at")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            traits: trait_names(entry.get("traits")),
        });
    }
    Ok(parsed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
}

/// Détecte le format à partir du nom publié par itch.io, jamais du fichier
/// temporaire : celui-ci porte un suffixe `.part` pendant le téléchargement.
fn archive_format(filename: &str) -> Option<ArchiveFormat> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        Some(ArchiveFormat::Zip)
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Some(ArchiveFormat::TarGz)
    } else if lower.ends_with(".tar") {
        Some(ArchiveFormat::Tar)
    } else {
        None
    }
}

fn is_archive(filename: &str) -> bool {
    archive_format(filename).is_some()
}

/// Choisit l'archive Windows la plus récente. Un upload `.exe` n'est jamais
/// exécuté silencieusement : on préfère une archive, ou on explique la limite.
pub fn pick_upload(uploads: &[Upload]) -> Option<&Upload> {
    let mut candidates: Vec<&Upload> = uploads
        .iter()
        .filter(|upload| is_archive(&upload.filename))
        .collect();
    candidates.sort_by(|left, right| {
        let windows_left = left.traits.iter().any(|name| name == "p_windows");
        let windows_right = right.traits.iter().any(|name| name == "p_windows");
        windows_right
            .cmp(&windows_left)
            .then_with(|| right.updated_at.cmp(&left.updated_at))
            .then_with(|| right.size.cmp(&left.size))
    });
    candidates.first().copied()
}

fn fetch_uploads(api_key: &str, key: &DownloadKey) -> Result<Vec<Upload>, String> {
    let response = api_get(
        api_key,
        &format!("/games/{}/uploads", key.game_id),
        &[("download_key_id", key.id.to_string())],
    )?;
    let root = read_json(response, "fichiers itch.io")?;
    parse_uploads(&root.to_string())
}

fn set_progress(
    progress: &Arc<Mutex<InstallProgress>>,
    stage: &str,
    percent: Option<f32>,
    written: Option<u64>,
    total: Option<u64>,
) {
    if let Ok(mut progress) = progress.lock() {
        progress.stage = stage.to_string();
        progress.percent = percent;
        progress.written = written;
        progress.total = total;
    }
}

/// Plafond d'un téléchargement itch.io : les gros jeux passent, un serveur
/// hostile ou un flux sans fin est arrêté dès le dépassement. La limite réelle
/// est appliquée octet par octet, même sans `Content-Length`.
pub const MAX_ITCH_DOWNLOAD: u64 = 20 * 1024 * 1024 * 1024;

/// Crée un fichier temporaire exclusif et imprévisible : deux installations
/// simultanées du même upload ne partagent jamais le même `.part`.
fn create_temp_part(destination: &Path, upload_id: u64) -> Result<(PathBuf, File), String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let random = SystemRandom::new();
    for _ in 0..16 {
        let mut bytes = [0u8; 8];
        random
            .fill(&mut bytes)
            .map_err(|_| "impossible de créer le fichier itch.io temporaire".to_string())?;
        let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = destination.join(format!(
            ".quark-itch-{upload_id}-{}-{token}.part",
            std::process::id()
        ));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err("impossible de créer le fichier itch.io temporaire".to_string());
            }
        }
    }
    Err("impossible de créer le fichier itch.io temporaire".to_string())
}

/// Copie un flux téléchargé en comptant les octets réellement reçus. Refuse
/// le dépassement de `limit`, l'annulation et toute taille finale différente
/// de la taille annoncée : un téléchargement tronqué n'est jamais valide.
fn stream_to_file(
    reader: &mut impl Read,
    file: &mut File,
    limit: u64,
    expected: Option<u64>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(u64),
) -> Result<u64, String> {
    if expected.is_some_and(|size| size > limit) {
        return Err("téléchargement itch.io trop volumineux".to_string());
    }
    let mut written = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("installation itch.io annulée".to_string());
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|_| "téléchargement itch.io interrompu".to_string())?;
        if read == 0 {
            break;
        }
        written = written
            .checked_add(read as u64)
            .ok_or_else(|| "téléchargement itch.io trop volumineux".to_string())?;
        if written > limit {
            return Err("téléchargement itch.io trop volumineux".to_string());
        }
        file.write_all(&buffer[..read])
            .map_err(|_| "écriture du téléchargement itch.io impossible".to_string())?;
        progress(written);
    }
    if let Some(expected) = expected
        && written != expected
    {
        return Err(format!(
            "téléchargement itch.io incomplet ({written} octets reçus sur {expected})"
        ));
    }
    Ok(written)
}

fn download(
    api_key: &str,
    key: &DownloadKey,
    upload: &Upload,
    destination: &Path,
    progress: &Arc<Mutex<InstallProgress>>,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    let mut response = api_download(
        api_key,
        &format!("/uploads/{}/download", upload.id),
        &[("download_key_id", key.id.to_string())],
    )?;
    net::validate_public_https(response.url().as_str(), false)?;
    if !response.status().is_success() {
        return Err(format!(
            "itch.io a refusé le téléchargement (HTTP {})",
            response.status().as_u16()
        ));
    }
    let announced = response.content_length();
    let expected = announced.or(upload.size);
    if announced.is_some_and(|size| size > MAX_ITCH_DOWNLOAD)
        || upload.size.is_some_and(|size| size > MAX_ITCH_DOWNLOAD)
        || announced
            .zip(upload.size)
            .is_some_and(|(header, api)| header != api)
    {
        return Err("téléchargement itch.io trop volumineux ou taille incohérente".to_string());
    }
    let total = expected;
    let (temp, mut file) = create_temp_part(destination, upload.id)?;
    let result = (|| -> Result<(), String> {
        let mut on_progress = |written: u64| {
            let percent = total
                .filter(|total| *total > 0)
                .map(|total| (written as f32 / total as f32 * 100.0).clamp(0.0, 100.0));
            set_progress(progress, "Téléchargement", percent, Some(written), total);
        };
        stream_to_file(
            &mut response,
            &mut file,
            MAX_ITCH_DOWNLOAD,
            expected,
            cancel,
            &mut on_progress,
        )?;
        file.sync_all()
            .map_err(|_| "écriture du téléchargement itch.io impossible".to_string())?;
        Ok(())
    })();
    if let Err(error) = result {
        drop(file);
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(temp)
}

const MAX_EXTRACTED_BYTES: u64 = 32 * 1024 * 1024 * 1024;
/// Plafond absolu d'un fichier extrait : un en-tête peut annoncer une taille
/// fausse, la copie réelle est donc comptée.
const MAX_ENTRY_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 100_000;

#[cfg(test)]
fn add_extracted_size(total: &mut u64, size: u64) -> Result<(), String> {
    *total = total.saturating_add(size);
    if *total > MAX_EXTRACTED_BYTES {
        return Err("archive itch.io trop volumineuse une fois décompressée".to_string());
    }
    Ok(())
}

fn remaining_extracted(total: u64) -> u64 {
    MAX_EXTRACTED_BYTES.saturating_sub(total)
}

/// Copie une entrée d'archive en flux, sans jamais garder le fichier entier en
/// RAM. `declared` est la taille annoncée par l'en-tête ; les octets réellement
/// lus sont comptés, comparés à l'annonce et bornés par le plafond par entrée
/// et par le budget total restant de l'archive.
fn copy_entry_bounded<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    declared: Option<u64>,
    remaining_total: u64,
) -> Result<u64, String> {
    if let Some(size) = declared {
        if size > MAX_ENTRY_BYTES {
            return Err("fichier de l'archive itch.io trop volumineux".to_string());
        }
        if size > remaining_total {
            return Err("archive itch.io trop volumineuse une fois décompressée".to_string());
        }
    }
    let cap = match declared {
        Some(size) => size.min(MAX_ENTRY_BYTES).min(remaining_total),
        None => MAX_ENTRY_BYTES.min(remaining_total),
    };
    let mut limited = reader.take(cap.saturating_add(1));
    let mut buffer = [0u8; 64 * 1024];
    let mut copied = 0u64;
    loop {
        let read = limited
            .read(&mut buffer)
            .map_err(|_| "extraction de l'archive itch.io impossible".to_string())?;
        if read == 0 {
            break;
        }
        copied += read as u64;
        if copied > cap {
            if declared.is_some_and(|size| size <= MAX_ENTRY_BYTES && size <= remaining_total) {
                return Err(
                    "archive itch.io incohérente : fichier plus long qu'annoncé".to_string()
                );
            }
            return Err("archive itch.io trop volumineuse une fois décompressée".to_string());
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|_| "fichier de l'archive itch.io non créable".to_string())?;
    }
    if let Some(size) = declared
        && copied != size
    {
        return Err(
            "archive itch.io incohérente : taille réelle différente de l'annonce".to_string(),
        );
    }
    Ok(copied)
}

fn extract_zip(archive: &Path, destination: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive itch.io introuvable".to_string())?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|_| "archive ZIP itch.io illisible".to_string())?;
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err("archive itch.io contient trop de fichiers".to_string());
    }
    let mut extracted = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .map_err(|_| "archive ZIP itch.io illisible".to_string())?;
        let Some(relative) = entry.enclosed_name() else {
            return Err("chemin dangereux dans l'archive itch.io".to_string());
        };
        let target = destination.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|_| "dossier de l'archive itch.io non créable".to_string())?;
            continue;
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("lien symbolique refusé dans l'archive itch.io".to_string());
        }
        let declared = entry.size();
        let remaining = remaining_extracted(extracted);
        if declared > remaining || declared > MAX_ENTRY_BYTES {
            return Err("archive itch.io trop volumineuse une fois décompressée".to_string());
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| "dossier de l'archive itch.io non créable".to_string())?;
        }
        let mut out = File::create(&target)
            .map_err(|_| "fichier de l'archive itch.io non créable".to_string())?;
        let copied = copy_entry_bounded(&mut entry, &mut out, Some(declared), remaining)?;
        extracted += copied;
    }
    Ok(())
}

fn extract_tar(archive: &Path, destination: &Path, gzip: bool) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive itch.io introuvable".to_string())?;
    let reader: Box<dyn Read> = if gzip {
        Box::new(flate2::read::GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut tar = tar::Archive::new(reader);
    let entries = tar
        .entries()
        .map_err(|_| "archive TAR itch.io illisible".to_string())?;
    let mut count = 0usize;
    let mut extracted = 0u64;
    for entry in entries {
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err("archive itch.io contient trop de fichiers".to_string());
        }
        let mut entry = entry.map_err(|_| "archive TAR itch.io illisible".to_string())?;
        let path = entry
            .path()
            .map_err(|_| "chemin de l'archive itch.io illisible".to_string())?
            .to_path_buf();
        if path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err("chemin dangereux dans l'archive itch.io".to_string());
        }
        let kind = entry.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            return Err("lien refusé dans l'archive itch.io".to_string());
        }
        if !kind.is_dir() && !kind.is_file() {
            continue;
        }
        let target = destination.join(&path);
        if kind.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|_| "dossier de l'archive itch.io non créable".to_string())?;
            continue;
        }
        let declared = entry
            .header()
            .size()
            .map_err(|_| "taille de l'archive itch.io illisible".to_string())?;
        let remaining = remaining_extracted(extracted);
        if declared > remaining || declared > MAX_ENTRY_BYTES {
            return Err("archive itch.io trop volumineuse une fois décompressée".to_string());
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| "dossier de l'archive itch.io non créable".to_string())?;
        }
        let mut out = File::create(&target)
            .map_err(|_| "fichier de l'archive itch.io non créable".to_string())?;
        let copied = copy_entry_bounded(&mut entry, &mut out, Some(declared), remaining)?;
        extracted += copied;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(mode) = entry.header().mode() {
                let _ = std::fs::set_permissions(
                    &target,
                    std::fs::Permissions::from_mode(mode & 0o777),
                );
            }
        }
    }
    Ok(())
}

fn extract(archive: &Path, destination: &Path, original_name: &str) -> Result<(), String> {
    match archive_format(original_name) {
        Some(ArchiveFormat::Zip) => extract_zip(archive, destination),
        Some(ArchiveFormat::TarGz) => extract_tar(archive, destination, true),
        Some(ArchiveFormat::Tar) => extract_tar(archive, destination, false),
        None => Err("format d'archive itch.io non pris en charge".to_string()),
    }
}

/// Longueur maximale d'un nom de dossier créé pour un jeu itch.io, en octets
/// (les systèmes de fichiers limitent le nom d'un dossier à 255 octets ; le
/// suffixe ` (n)` de `create_unique_folder` garde une marge).
const MAX_FOLDER_BYTES: usize = 80;

/// Tronque une chaîne pour que sa longueur en octets ne dépasse pas `max`,
/// sans couper un caractère UTF-8.
fn truncate_utf8_bytes(value: &str, max: usize) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if out.len() + character.len_utf8() > max {
            break;
        }
        out.push(character);
    }
    out
}

fn safe_folder(name: &str, game_id: &str) -> String {
    let mut folder: String = name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.' | '(' | ')')
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    folder = folder.trim().trim_matches('.').to_string();
    if folder.is_empty() {
        folder = format!("itch-{}", truncate_utf8_bytes(game_id, 32));
    }
    // Borne en octets, sur une frontière de caractère : un titre accentu ou
    // emoji ne peut ni paniquer ni dépasser le plafond du système de fichiers.
    let bounded = truncate_utf8_bytes(&folder, MAX_FOLDER_BYTES);
    let bounded = bounded.trim().trim_matches('.').to_string();
    if bounded.is_empty() {
        format!("itch-{}", truncate_utf8_bytes(game_id, 32))
    } else {
        bounded
    }
}

/// Crée le dossier d'installation sans écraser une installation existante :
/// `create_dir` est atomique, deux installations simultanées obtiennent deux
/// dossiers distincts.
fn create_unique_folder(destination: &Path, folder: &str) -> Result<PathBuf, String> {
    for attempt in 1..=1000 {
        let name = if attempt == 1 {
            folder.to_string()
        } else {
            format!("{folder} ({attempt})")
        };
        let candidate = destination.join(name);
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("dossier d'installation itch.io non créable".to_string()),
        }
    }
    Err("dossier d'installation itch.io non créable".to_string())
}

/// Exécutable le plus probable : un `.exe` à faible profondeur, sinon un
/// binaire exécutable portant le nom du jeu.
pub fn find_executable(root: &Path, title: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
        if depth > 4 || found.len() > 200 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, depth + 1, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(root, 0, &mut files);
    let normalized = title.to_lowercase();
    let mut candidates: Vec<PathBuf> = files
        .into_iter()
        .filter(|path| {
            if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
            {
                return true;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                path.metadata()
                    .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
            }
            #[cfg(not(unix))]
            false
        })
        .collect();
    candidates.sort_by_key(|path| path.components().count());
    candidates
        .iter()
        .find(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| {
                    let stem = stem.to_lowercase();
                    stem.len() > 3 && (normalized.contains(&stem) || stem.contains(&normalized))
                })
        })
        .cloned()
        .or_else(|| candidates.into_iter().next())
}

/// Télécharge et extrait le jeu. Le dossier choisi reçoit un sous-dossier au
/// nom du jeu, comme gogdl ; aucune suppression récursive n'est faite ici.
pub fn install(
    api_key: &str,
    game: &ProviderGame,
    destination: &Path,
    progress: Arc<Mutex<InstallProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<ProviderGame, String> {
    let key = find_key(api_key, &game.key.product_id)?;
    let uploads = fetch_uploads(api_key, &key)?;
    let upload = pick_upload(&uploads).ok_or_else(|| {
        "itch.io ne publie aucune archive téléchargeable pour ce jeu (installe-le manuellement depuis sa page)"
            .to_string()
    })?;
    std::fs::create_dir_all(destination)
        .map_err(|_| "dossier de destination itch.io invalide".to_string())?;
    let install_path =
        create_unique_folder(destination, &safe_folder(&game.title, &game.key.product_id))?;
    set_progress(&progress, "Téléchargement", Some(0.0), Some(0), upload.size);
    let archive = match download(api_key, &key, upload, destination, &progress, &cancel) {
        Ok(path) => path,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&install_path);
            return Err(error);
        }
    };
    set_progress(&progress, "Extraction", None, None, None);
    let result = extract(&archive, &install_path, &upload.filename);
    let _ = std::fs::remove_file(&archive);
    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&install_path);
        return Err(error);
    }
    let executable = find_executable(&install_path, &game.title);
    Ok(ProviderGame {
        key: game.key.clone(),
        title: game.title.clone(),
        owned: true,
        install_root: Some(destination.to_path_buf()),
        install_path: Some(install_path),
        install_exe: executable,
        install_state: InstallState::Installed,
        cover_url: game.cover_url.clone(),
        quark_game_id: None,
        custom_save_paths: Vec::new(),
        install_language: None,
        install_dlcs: Vec::new(),
        capabilities: game.capabilities.clone(),
        last_synced: Some(crate::config::now_ts()),
    })
}

/// Fusionne la bibliothèque rafraîchie sans perdre les installations locales.
pub fn merge_itch(existing: &[ProviderGame], refreshed: &[ProviderGame]) -> Vec<ProviderGame> {
    merge_itch_sync(existing, refreshed, true)
}

/// Fusionne une synchronisation itch.io. `complete` faux signifie que la
/// lecture de la bibliothèque a été coupée (plafond de pages) : les fiches
/// déjà connues mais absentes de la réponse sont alors conservées telles
/// quelles au lieu d'être supprimées. Une synchro complète fait foi et retire
/// les fiches absentes.
/// Clé de titre itch.io : `eq_ignore_ascii_case` sur le titre coupé des
/// espaces, sans tenir compte de la casse ASCII.
fn itch_title_key(title: &str) -> String {
    title.trim().to_ascii_lowercase()
}

pub fn merge_itch_sync(
    existing: &[ProviderGame],
    refreshed: &[ProviderGame],
    complete: bool,
) -> Vec<ProviderGame> {
    // Index construits une seule fois : la fusion reste linéaire même avec
    // une grosse bibliothèque (au lieu d'un parcours complet par fiche).
    let mut by_key: HashMap<&ProviderGameKey, &ProviderGame> = HashMap::new();
    let mut by_title: HashMap<String, &ProviderGame> = HashMap::new();
    for previous in existing
        .iter()
        .filter(|game| game.key.provider == Provider::Itch)
    {
        by_key.entry(&previous.key).or_insert(previous);
        by_title
            .entry(itch_title_key(&previous.title))
            .or_insert(previous);
    }
    let mut merged: Vec<ProviderGame> = existing
        .iter()
        .filter(|game| game.key.provider != Provider::Itch)
        .cloned()
        .collect();
    for incoming in refreshed {
        let mut game = incoming.clone();
        let previous = by_key
            .get(&incoming.key)
            .copied()
            .or_else(|| by_title.get(&itch_title_key(&incoming.title)).copied());
        if let Some(previous) = previous {
            game.quark_game_id = previous.quark_game_id.clone();
            game.custom_save_paths = previous.custom_save_paths.clone();
            if game.cover_url.is_none() {
                game.cover_url = previous.cover_url.clone();
            }
            if game.install_exe.is_none() {
                game.install_exe = previous.install_exe.clone();
            }
            if game.install_root.is_none() {
                game.install_root = previous.install_root.clone();
            }
            if previous.install_state == InstallState::Installed
                && previous
                    .install_path
                    .as_ref()
                    .is_some_and(|path| path.is_dir())
            {
                game.install_state = InstallState::Installed;
                game.install_path = previous.install_path.clone();
            } else if matches!(
                previous.install_state,
                InstallState::Installing | InstallState::Queued
            ) {
                // Une synchronisation ne doit pas faire disparaître une
                // installation en cours de la bibliothèque des fournisseurs.
                game.install_state = previous.install_state;
                game.install_path = previous.install_path.clone();
            }
        }
        merged.push(game);
    }
    if !complete {
        // Synchro tronquée : les fiches absentes de la réponse restent.
        let refreshed_keys: HashSet<&ProviderGameKey> =
            refreshed.iter().map(|incoming| &incoming.key).collect();
        let refreshed_titles: HashSet<String> = refreshed
            .iter()
            .map(|incoming| itch_title_key(&incoming.title))
            .collect();
        let mut merged_keys: HashSet<ProviderGameKey> =
            merged.iter().map(|game| game.key.clone()).collect();
        for previous in existing
            .iter()
            .filter(|game| game.key.provider == Provider::Itch)
        {
            let title_key = itch_title_key(&previous.title);
            let represented = refreshed_keys.contains(&previous.key)
                || (!title_key.is_empty() && refreshed_titles.contains(&title_key));
            if !represented && merged_keys.insert(previous.key.clone()) {
                merged.push(previous.clone());
            }
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_bibliotheque_deduplique_les_cles_et_garde_la_plus_recente() {
        let body = r#"{
            "owned_keys": [
                {"id": 10, "game_id": 42, "created_at": "2024-02-01T00:00:00Z",
                 "game": {"title": "Premier", "url": "https://studio.itch.io/premier",
                          "cover_url": "https://img.itch.zone/premier.png", "traits": ["p_windows"]}},
                {"id": 9, "game_id": 42, "created_at": "2023-01-01T00:00:00Z",
                 "game": {"title": "Premier", "traits": []}},
                {"id": 11, "game_id": 43, "created_at": "2024-03-01T00:00:00Z",
                 "game": {"title": "Deuxième"}}
            ]
        }"#;
        let keys = parse_owned_keys(body).unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].id, 10);
        assert_eq!(keys[0].game_id, 42);
        assert_eq!(keys[1].game_id, 43);
        assert_eq!(
            keys[0].cover_url.as_deref(),
            Some("https://img.itch.zone/premier.png")
        );
    }

    #[test]
    fn une_reponse_sans_liste_de_cles_est_illisible() {
        assert_eq!(
            parse_owned_keys("{}").unwrap_err(),
            "bibliothèque itch.io illisible"
        );
        assert_eq!(
            parse_owned_keys(r#"{"owned_keys": {}}"#).unwrap_err(),
            "bibliothèque itch.io illisible"
        );
    }

    #[test]
    fn les_uploads_windows_en_archive_sont_preferes() {
        let uploads = vec![
            Upload {
                id: 1,
                filename: "jeu-linux.tar.gz".into(),
                size: Some(20),
                updated_at: "2024-01-01T00:00:00Z".into(),
                traits: vec!["p_linux".into()],
            },
            Upload {
                id: 2,
                filename: "jeu-windows.zip".into(),
                size: Some(10),
                updated_at: "2023-01-01T00:00:00Z".into(),
                traits: vec!["p_windows".into()],
            },
            Upload {
                id: 3,
                filename: "installeur.exe".into(),
                size: Some(30),
                updated_at: "2025-01-01T00:00:00Z".into(),
                traits: vec!["p_windows".into()],
            },
        ];
        assert_eq!(pick_upload(&uploads).unwrap().id, 2);
    }

    #[test]
    fn un_nom_de_dossier_ne_peut_pas_sortir_de_la_destination() {
        assert_eq!(safe_folder("../Mon Jeu", "42"), "_Mon Jeu");
        assert_eq!(safe_folder("", "42"), "itch-42");
        let root = std::env::temp_dir().join(format!(
            "quark-itch-folder-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let first = create_unique_folder(&root, "quark-itch-test").unwrap();
        let second = create_unique_folder(&root, "quark-itch-test").unwrap();
        assert_ne!(first, second);
        assert!(first.is_absolute());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_titre_utf8_long_ne_panique_pas_au_milieu_d_un_caractere() {
        let folder = safe_folder(&"é".repeat(200), "42");
        assert!(folder.chars().count() <= 80);
        assert!(folder.len() <= MAX_FOLDER_BYTES, "{} octets", folder.len());
        assert!(folder.is_char_boundary(folder.len()));
        // Un mélange de caractères de 1 à 4 octets reste borné en octets.
        let mix = format!("{}{}{}", "a".repeat(30), "é".repeat(30), "😀".repeat(30));
        let folder = safe_folder(&mix, "42");
        assert!(!folder.is_empty());
        assert!(folder.len() <= MAX_FOLDER_BYTES, "{} octets", folder.len());
        assert!(folder.is_char_boundary(folder.len()));
        // Un identifiant de jeu démesuré ne fait pas grossir le repli.
        let fallback = safe_folder("", &"x".repeat(500));
        assert!(
            fallback.len() <= MAX_FOLDER_BYTES,
            "{} octets",
            fallback.len()
        );
        assert!(fallback.starts_with("itch-"));
    }

    #[test]
    fn une_copie_d_entree_est_bornee_en_octets_et_verifie_l_annonce() {
        #[derive(Clone, Copy)]
        struct Sink;
        impl Write for Sink {
            fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
                Ok(buffer.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        // Taille exacte : acceptée, tout est écrit en flux.
        let mut reader = std::io::Cursor::new(vec![7u8; 128 * 1024]);
        let copied = copy_entry_bounded(&mut reader, &mut Sink, Some(128 * 1024), 1_000_000)
            .expect("taille exacte");
        assert_eq!(copied, 128 * 1024);
        // Flux plus long que l'annonce : arrêt et erreur.
        let mut reader = std::io::Cursor::new(vec![1u8; 64]);
        let error = copy_entry_bounded(&mut reader, &mut Sink, Some(4), 1_000_000).unwrap_err();
        assert!(error.contains("plus long"), "{error}");
        // Flux plus court que l'annonce : erreur d'intégrité.
        let mut reader = std::io::Cursor::new(vec![1u8; 3]);
        let error = copy_entry_bounded(&mut reader, &mut Sink, Some(10), 1_000_000).unwrap_err();
        assert!(error.contains("taille réelle"), "{error}");
        // Budget total restant trop petit : refus avant toute écriture.
        let mut reader = std::io::Cursor::new(vec![1u8; 20]);
        let error = copy_entry_bounded(&mut reader, &mut Sink, Some(20), 10).unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        let mut reader = std::io::Cursor::new(vec![1u8; 20]);
        let error = copy_entry_bounded(&mut reader, &mut Sink, None, 10).unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        // Plafond absolu par entrée.
        let mut reader = std::io::Cursor::new(vec![1u8; 4]);
        let error = copy_entry_bounded(&mut reader, &mut Sink, Some(MAX_ENTRY_BYTES + 1), u64::MAX)
            .unwrap_err();
        assert!(error.contains("trop volumineux"), "{error}");
    }

    #[test]
    fn le_format_est_lu_dans_le_nom_itch_et_pas_dans_le_fichier_temporaire() {
        assert_eq!(archive_format("jeu-windows.zip"), Some(ArchiveFormat::Zip));
        assert_eq!(archive_format("jeu.tar.gz"), Some(ArchiveFormat::TarGz));
        assert_eq!(archive_format("jeu.tgz"), Some(ArchiveFormat::TarGz));
        assert_eq!(archive_format("jeu.tar"), Some(ArchiveFormat::Tar));
        assert_eq!(archive_format(".quark-itch-12-jeu.zip.part"), None);
        assert_eq!(archive_format("jeu.exe"), None);
    }

    fn provider_game(id: &str, install_state: InstallState, path: Option<&str>) -> ProviderGame {
        ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Itch,
                product_id: id.to_string(),
            },
            title: "Jeu itch".to_string(),
            owned: true,
            install_path: path.map(PathBuf::from),
            install_root: Some(PathBuf::from("/games")),
            install_state,
            ..Default::default()
        }
    }

    #[test]
    fn un_rafraichissement_ne_perd_pas_une_installation_en_cours() {
        let existing = vec![provider_game("42", InstallState::Installing, None)];
        let refreshed = vec![provider_game("42", InstallState::NotInstalled, None)];
        let merged = merge_itch(&existing, &refreshed);
        assert_eq!(merged[0].install_state, InstallState::Installing);
    }

    #[test]
    fn la_pagination_itch_distingue_une_lecture_complete_d_une_lecture_tronquee() {
        let full = PAGE_SIZE as usize;
        // Page vide : lecture terminée.
        assert_eq!(
            page_step(1, 0, true, false),
            PageStep {
                stop: true,
                complete: true
            }
        );
        // Page incomplète : dernière page.
        assert_eq!(
            page_step(3, 12, false, false),
            PageStep {
                stop: true,
                complete: true
            }
        );
        // Page pleine avant le plafond : on continue.
        assert_eq!(
            page_step(1, full, false, false),
            PageStep {
                stop: false,
                complete: false
            }
        );
        // Plafond atteint avec une page pleine : la suite est inconnue.
        assert_eq!(
            page_step(MAX_PAGES, full, false, false),
            PageStep {
                stop: true,
                complete: false
            }
        );
        // Filtre d'un seul jeu : une seule page suffit.
        assert_eq!(
            page_step(1, full, false, true),
            PageStep {
                stop: true,
                complete: true
            }
        );
        // Page pleine dont aucune clé n'est exploitable : pas de preuve de fin.
        assert_eq!(
            page_step(2, full, true, false),
            PageStep {
                stop: true,
                complete: false
            }
        );
    }

    #[test]
    fn une_synchro_itch_incomplete_conserve_les_fiches_absentes() {
        let root = std::env::temp_dir().join(format!(
            "quark-itch-sync-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let install = root.join("jeu");
        std::fs::create_dir_all(&install).unwrap();
        let kept = provider_game(
            "1",
            InstallState::Installed,
            Some(install.to_str().unwrap()),
        );
        let absent = ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Itch,
                product_id: "2".to_string(),
            },
            title: "Autre jeu itch".to_string(),
            owned: true,
            ..Default::default()
        };
        let refreshed = vec![provider_game("1", InstallState::NotInstalled, None)];
        let complete = merge_itch_sync(&[kept.clone(), absent.clone()], &refreshed, true);
        assert!(
            !complete.iter().any(|game| game.key == absent.key),
            "une synchro complète retire la fiche absente"
        );
        let partial = merge_itch_sync(&[kept.clone(), absent.clone()], &refreshed, false);
        assert!(
            partial.iter().any(|game| game.key == absent.key),
            "une synchro tronquée garde la fiche absente"
        );
        let merged_kept = partial
            .iter()
            .find(|game| game.key == kept.key)
            .expect("fiche rafraîchie");
        assert_eq!(merged_kept.install_state, InstallState::Installed);
        assert_eq!(merged_kept.install_path.as_deref(), Some(install.as_path()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn une_taille_decompressee_excessive_est_refusee() {
        let mut total = MAX_EXTRACTED_BYTES;
        assert!(add_extracted_size(&mut total, 1).is_err());
        let mut total = 0;
        assert!(add_extracted_size(&mut total, 1024).is_ok());
        assert_eq!(total, 1024);
    }

    #[test]
    fn une_archive_zip_sous_un_nom_temporaire_reste_extractible() {
        use std::io::Write as _;
        let root = std::env::temp_dir().join(format!(
            "quark-itch-extract-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let archive = root.join(".quark-itch-42-jeu.zip.part");
        {
            let file = File::create(&archive).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("jeu.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"bonjour").unwrap();
            writer.finish().unwrap();
        }
        let destination = root.join("sortie");
        std::fs::create_dir_all(&destination).unwrap();
        extract(&archive, &destination, "jeu-windows.zip").unwrap();
        assert_eq!(
            std::fs::read_to_string(destination.join("jeu.txt")).unwrap(),
            "bonjour"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_rafraichissement_ne_perd_pas_une_installation_locale() {
        let root = std::env::temp_dir().join(format!(
            "quark-itch-merge-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let install = root.join("jeu");
        std::fs::create_dir_all(&install).unwrap();
        let existing = vec![provider_game(
            "42",
            InstallState::Installed,
            Some(install.to_str().unwrap()),
        )];
        let refreshed = vec![provider_game("42", InstallState::NotInstalled, None)];
        let merged = merge_itch(&existing, &refreshed);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].install_state, InstallState::Installed);
        assert_eq!(merged[0].install_path.as_deref(), Some(install.as_path()));
        assert_eq!(merged[0].install_root.as_deref(), Some(Path::new("/games")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_erreurs_itch_ne_contiennent_pas_de_cle() {
        let body = r#"{"errors":["authentication required"]}"#;
        assert_eq!(api_error(body).as_deref(), Some("authentication required"));
    }

    fn temp_file(name: &str) -> (PathBuf, File) {
        let root = std::env::temp_dir().join(format!(
            "quark-itch-stream-{}-{}-{}",
            name,
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("sortie.part");
        let file = File::create(&path).unwrap();
        (root, file)
    }

    #[test]
    fn un_flux_sans_taille_est_arrete_des_que_la_limite_est_depassee() {
        let (root, mut file) = temp_file("limite");
        let mut reader = std::io::repeat(b'x').take(1024);
        let cancel = AtomicBool::new(false);
        let mut progress = |_| {};
        let error =
            stream_to_file(&mut reader, &mut file, 128, None, &cancel, &mut progress).unwrap_err();
        assert!(error.contains("trop volumineux"), "{error}");
        drop(file);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_telechargement_tronque_ou_annule_n_est_jamais_valide() {
        let (root, mut file) = temp_file("tronque");
        let mut reader = &b"court"[..];
        let cancel = AtomicBool::new(false);
        let mut progress = |_| {};
        let error = stream_to_file(
            &mut reader,
            &mut file,
            100,
            Some(50),
            &cancel,
            &mut progress,
        )
        .unwrap_err();
        assert!(error.contains("incomplet"), "{error}");
        // Une taille annoncée trop grande est refusée avant toute lecture.
        let mut reader = &b"court"[..];
        let error = stream_to_file(&mut reader, &mut file, 10, Some(50), &cancel, &mut progress)
            .unwrap_err();
        assert!(error.contains("trop volumineux"), "{error}");
        // Annulation en cours de lecture.
        let cancel = AtomicBool::new(true);
        let mut reader = &b"court"[..];
        let error =
            stream_to_file(&mut reader, &mut file, 100, None, &cancel, &mut progress).unwrap_err();
        assert!(error.contains("annulée"), "{error}");
        drop(file);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn deux_telechargements_simultanes_ont_des_fichiers_temporaires_distincts() {
        let root = std::env::temp_dir().join(format!(
            "quark-itch-parts-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut paths = std::collections::HashSet::new();
        let mut handles = Vec::new();
        for _ in 0..8 {
            let root = root.clone();
            handles.push(std::thread::spawn(move || {
                let (path, _file) = create_temp_part(&root, 42).unwrap();
                path
            }));
        }
        for handle in handles {
            assert!(paths.insert(handle.join().unwrap()));
        }
        assert_eq!(paths.len(), 8);
        let _ = std::fs::remove_dir_all(root);
    }
}
