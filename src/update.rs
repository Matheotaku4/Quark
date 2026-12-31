//! Mises à jour du launcher : dernière release GitHub, comparaison de versions,
//! téléchargement vérifié et remplacement du binaire courant.
//!
//! L'archive est téléchargée dans `~/.local/share/quark/updates/`, son membre
//! `quark/quark` est vérifié (SHA-256, ELF x86_64 et version `--version`), puis
//! le binaire est remplacé atomiquement. Une sauvegarde de l'ancien binaire reste
//! à côté jusqu'au prochain démarrage réussi.

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Dépôt dont on suit les releases.
pub const REPO: &str = "Matheotaku4/Quark";

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub html_url: String,
    /// Notes de version Markdown publiées par GitHub.
    #[serde(default)]
    pub body: String,
    /// Même notes rendues en HTML par GitHub (`Accept: ...html+json`).
    #[serde(default)]
    pub body_html: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

const MAX_DECOMPRESSED: u64 = 256 * 1024 * 1024;
const MAX_APPIMAGE: u64 = 256 * 1024 * 1024;
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
const MAX_SIGNATURE: u64 = 64 * 1024;
/// Délais du client de téléchargement : aucun délai total (une archive de
/// 25 Mo sur une connexion lente dépasse légitimement les 25 s des appels
/// API) ; seuls la connexion et l'inactivité de lecture sont bornées.
const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(90);
const REDIRECT_LIMIT: usize = 5;

/// État persistant d'un remplacement de binaire, écrit à côté de la cible
/// avant le premier renommage.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct UpdateJournal {
    /// `replacing` pendant les renommages, `applied` une fois la cible en place.
    phase: String,
    target: String,
    backup: String,
    /// Binaire préparé, vidé une fois la mise à jour appliquée.
    #[serde(default)]
    binary: String,
}

/// Chemin de l'AppImage qui exécute ce processus, si `APPIMAGE` pointe vers un
/// fichier réel. Une variable vide ou obsolète est ignorée.
fn appimage_from_env(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let path = PathBuf::from(value?);
    path.is_file().then_some(path)
}

pub fn running_appimage() -> Option<PathBuf> {
    appimage_from_env(std::env::var_os("APPIMAGE"))
}

/// Exécution dans un Flatpak : le binaire est monté en lecture seule dans
/// `/app`. Seul le gestionnaire Flatpak peut le remplacer.
pub fn running_flatpak() -> bool {
    Path::new("/.flatpak-info").is_file()
}

/// Binaire installé par un paquet système (deb, rpm, Flatpak), hors AppImage.
/// La mise à jour intégrée ne doit jamais tenter de remplacer un fichier géré
/// par le gestionnaire de paquets.
pub fn running_system_package() -> bool {
    if running_appimage().is_some() {
        return false;
    }
    std::env::current_exe()
        .ok()
        .is_some_and(|exe| is_system_package_path(&exe))
}

fn is_system_package_path(path: &Path) -> bool {
    path.starts_with("/usr") || path.starts_with("/app") || path.starts_with("/opt")
}

/// Fichier à remplacer : l'AppImage elle-même, ou le binaire de l'archive.
pub fn update_target() -> Result<PathBuf, String> {
    if let Some(path) = running_appimage() {
        return Ok(path);
    }
    std::env::current_exe().map_err(|error| format!("Binaire courant introuvable : {error}"))
}

/// Mise à jour téléchargée et vérifiée, prête à remplacer le binaire courant.
#[derive(Debug)]
pub struct StagedUpdate {
    pub target: PathBuf,
    pub binary: PathBuf,
    pub archive: PathBuf,
}

/// Résultat du remplacement atomique, conservé pour pouvoir revenir en arrière
/// si `exec` échoue.
#[derive(Debug)]
pub struct InstalledUpdate {
    pub target: PathBuf,
    pub backup: PathBuf,
}

impl Release {
    /// Archive `tar.gz` de la release, s'il y en a une.
    pub fn archive(&self) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name.ends_with(".tar.gz"))
    }

    /// AppImage x86_64 de la release, s'il y en a une.
    pub fn appimage(&self) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name.ends_with(".AppImage"))
    }

    /// Paquet adapté au mode d'exécution : AppImage si Quark tourne depuis une
    /// AppImage, archive sinon.
    pub fn package(&self, appimage: bool) -> Option<&Asset> {
        if appimage {
            self.appimage()
        } else {
            self.archive()
        }
    }

    pub fn package_for_current(&self) -> Option<&Asset> {
        self.package(running_appimage().is_some())
    }

    /// Somme SHA-256 publiée à côté de l'archive par le workflow de release.
    pub fn checksum_for(&self, archive: &Asset) -> Option<&Asset> {
        let expected = format!("{}.sha256", archive.name);
        self.assets
            .iter()
            .find(|asset| asset.name == expected || asset.name.ends_with(&expected))
    }

    pub fn signature_for(&self, archive: &Asset) -> Option<&Asset> {
        let expected = format!("{}.minisig", archive.name);
        self.assets
            .iter()
            .find(|asset| asset.name == expected || asset.name.ends_with(&expected))
    }
}

pub fn allowed_download_host(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port_or_known_default() == Some(443)
            && matches!(
                url.host_str(),
                Some(
                    "github.com"
                        | "objects.githubusercontent.com"
                        | "release-assets.githubusercontent.com"
                )
            )
    })
}

/// Vérifie la signature minisign en lisant l'archive en flux : l'archive
/// n'est jamais chargée entière en RAM.
pub fn verify_signature(archive: &Path, signature: &Path, public_key: &str) -> Result<(), String> {
    let key = minisign_verify::PublicKey::decode(public_key)
        .map_err(|_| "clé publique minisign invalide".to_string())?;
    let sig = minisign_verify::Signature::from_file(signature)
        .map_err(|_| "signature minisign illisible".to_string())?;
    let metadata = std::fs::metadata(archive).map_err(|err| err.to_string())?;
    if !metadata.is_file() {
        return Err("archive de mise à jour illisible".to_string());
    }
    if metadata.len() > MAX_ARCHIVE {
        return Err("archive de mise à jour trop volumineuse".to_string());
    }
    let mut verifier = key
        .verify_stream(&sig)
        .map_err(|_| "signature minisign invalide".to_string())?;
    let mut file = std::fs::File::open(archive).map_err(|err| err.to_string())?;
    let mut buffer = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let read = file.read(&mut buffer).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > MAX_ARCHIVE {
            return Err("archive de mise à jour trop volumineuse".to_string());
        }
        verifier.update(&buffer[..read]);
    }
    verifier
        .finalize()
        .map_err(|_| "signature minisign invalide".to_string())
}

/// Version du binaire en cours d'exécution.
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Dernière release publiée (API publique GitHub, sans authentification).
pub fn latest(client: &Client) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let response = client
        .get(&url)
        .header(reqwest::header::ACCEPT, "application/vnd.github.html+json")
        .send()
        .map_err(|err| format!("réseau : {err}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            403 | 429 => "GitHub limite temporairement les requêtes".to_string(),
            404 => "aucune release publiée".to_string(),
            code => format!("GitHub a répondu {code}"),
        });
    }
    crate::net::json(response, crate::net::MAX_JSON, "réponse GitHub")
        .map_err(|err| format!("réponse illisible : {err}"))
}

/// Assainit le HTML des notes GitHub avant de l'injecter dans l'interface.
pub fn sanitize_release_html(html: &str) -> String {
    use std::collections::HashSet;
    ammonia::Builder::default()
        .tags(HashSet::from([
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "p",
            "ul",
            "ol",
            "li",
            "strong",
            "em",
            "del",
            "code",
            "pre",
            "blockquote",
            "a",
            "img",
            "hr",
            "br",
            "table",
            "thead",
            "tbody",
            "tr",
            "th",
            "td",
            "details",
            "summary",
            "input",
        ]))
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .clean(html)
        .to_string()
}

/// `true` si `candidate` est plus récente que `current` (« v0.4.0 » ou « 0.4.0 »).
///
/// La comparaison suit SemVer : les composantes numériques d'abord, puis le
/// suffixe pré-release. Une version sans suffixe est donc plus récente que la
/// même version suffixée (`1.0.0` > `1.0.0-rc.2` > `1.0.0-rc.1`).
pub fn is_newer(candidate: &str, current: &str) -> bool {
    compare_versions(candidate, current) == std::cmp::Ordering::Greater
}

/// Identifiant d'un suffixe pré-release : les numériques précèdent les
/// alphanumériques, comme dans la spécification SemVer.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PreId {
    Numeric(u64),
    Text(String),
}

/// Découpe « v1.2.3-rc.1+build » en composantes numériques et identifiants
/// pré-release. Les métadonnées de build (`+…`) n'entrent pas en compte.
fn parse_version(version: &str) -> (Vec<u64>, Vec<PreId>) {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let version = version.split('+').next().unwrap_or_default();
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, pre),
        None => (version, ""),
    };
    let numbers = core
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    let pre = pre
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| match part.parse::<u64>() {
            Ok(number) => PreId::Numeric(number),
            Err(_) => PreId::Text(part.to_ascii_lowercase()),
        })
        .collect();
    (numbers, pre)
}

fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let (left_numbers, left_pre) = parse_version(left);
    let (right_numbers, right_pre) = parse_version(right);
    for index in 0..left_numbers.len().max(right_numbers.len()) {
        let a = left_numbers.get(index).copied().unwrap_or(0);
        let b = right_numbers.get(index).copied().unwrap_or(0);
        if a != b {
            return a.cmp(&b);
        }
    }
    // Mêmes numéros : une version sans suffixe l'emporte sur une pré-release.
    match (left_pre.is_empty(), right_pre.is_empty()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => left_pre.cmp(&right_pre),
    }
}

fn signature_path_for(archive: &Path) -> PathBuf {
    let mut path = archive.as_os_str().to_os_string();
    path.push(".minisig");
    PathBuf::from(path)
}

/// Crée un fichier temporaire exclusif et privé dans le dossier de mise à jour.
fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

fn update_temp_name(name: &str) -> bool {
    name.starts_with('.')
        && (name.contains(".tar.gz.part-")
            || name.contains(".AppImage.part-")
            || name.contains(".minisig.part-"))
}

/// Client de téléchargement : en mode bloquant, `timeout` borne chaque
/// opération (envoi, puis chaque lecture) et non la durée totale : un long
/// transfert qui progresse n'est jamais coupé, un serveur muet l'est au bout
/// de 90 s. Résolveur public et redirections limitées aux hôtes GitHub.
fn base_download_builder() -> reqwest::blocking::ClientBuilder {
    reqwest::blocking::Client::builder()
        .connect_timeout(DOWNLOAD_CONNECT_TIMEOUT)
        .timeout(DOWNLOAD_READ_TIMEOUT)
}

fn download_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= REDIRECT_LIMIT {
            return attempt.error("trop de redirections");
        }
        if !allowed_download_host(attempt.url().as_str()) {
            return attempt.error("redirection hors GitHub refusée");
        }
        attempt.follow()
    })
}

fn asset_client() -> Result<Client, String> {
    base_download_builder()
        .user_agent(crate::artwork::user_agent())
        .dns_resolver(Arc::new(crate::net::PublicResolver))
        .redirect(download_redirect_policy())
        .build()
        .map_err(|_| "initialisation du client de téléchargement impossible".to_string())
}

/// Télécharge `url` dans un fichier privé exclusif, en flux et avec plafond.
/// `require_github` impose que la réponse finale (après redirections) reste
/// sur un hôte GitHub autorisé.
fn fetch_to_file(
    client: &Client,
    url: &str,
    path: &Path,
    max: u64,
    expected_size: u64,
    label: &str,
    require_github: bool,
) -> Result<u64, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|err| format!("réseau : {err}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "{label} refusée par GitHub ({})",
            response.status().as_u16()
        ));
    }
    if require_github && !allowed_download_host(response.url().as_str()) {
        return Err(format!("téléchargement de {label} hors GitHub refusé"));
    }
    if response.content_length().is_some_and(|length| length > max) {
        return Err(format!("{label} trop volumineuse"));
    }
    let mut file = create_private(path).map_err(|err| err.to_string())?;
    let copied =
        std::io::copy(&mut response.take(max + 1), &mut file).map_err(|err| err.to_string())?;
    if copied > max {
        return Err(format!("{label} trop volumineuse"));
    }
    if expected_size != 0 && copied != expected_size {
        return Err(format!(
            "{label} incomplète : {copied} octets reçus, {expected_size} annoncés"
        ));
    }
    file.sync_all().map_err(|err| err.to_string())?;
    drop(file);
    Ok(copied)
}

/// Télécharge une archive de release dans `dir`, vérifie sa taille, sa somme
/// SHA-256 publiée et sa signature, puis renvoie son chemin. Toute archive
/// partielle ou invalide est supprimée. Le transfert utilise un client dédié
/// sans délai total ; `client` sert aux petites requêtes (somme publiée).
pub fn download(
    client: &Client,
    release: &Release,
    asset: &Asset,
    dir: &Path,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    if asset.size > MAX_ARCHIVE {
        return Err("archive de mise à jour trop volumineuse".to_string());
    }
    let checksum = release
        .checksum_for(asset)
        .ok_or_else(|| "la release ne publie pas de somme SHA-256".to_string())?;
    let signature = release
        .signature_for(asset)
        .ok_or_else(|| "la release ne publie pas de signature minisign".to_string())?;
    // Contrôler les hôtes avant toute requête : la somme ne doit jamais être
    // téléchargée depuis une adresse non approuvée.
    if !allowed_download_host(&asset.browser_download_url)
        || !allowed_download_host(&checksum.browser_download_url)
        || !allowed_download_host(&signature.browser_download_url)
    {
        return Err("téléchargement de mise à jour hors GitHub refusé".to_string());
    }
    let expected = fetch_checksum(client, checksum)?;
    let transfer = asset_client()?;
    // Nom de fichier de l'archive seule, jamais le chemin fourni par le serveur.
    let name = asset
        .name
        .rsplit('/')
        .next()
        .unwrap_or("quark.tar.gz")
        .to_string();
    let path = dir.join(&name);
    let signature_path = signature_path_for(&path);
    let nonce = format!("{}-{}", std::process::id(), crate::config::new_id());
    // Téléchargements dans des fichiers temporaires exclusifs : aucun fichier
    // existant n'est écrasé tant que taille, somme et signature ne sont pas
    // toutes valides.
    let archive_temp = dir.join(format!(".{name}.part-{nonce}"));
    let sig_name = format!("{name}.minisig");
    let signature_temp = dir.join(format!(".{sig_name}.part-{nonce}"));
    let result = (|| -> Result<(), String> {
        fetch_to_file(
            &transfer,
            &asset.browser_download_url,
            &archive_temp,
            MAX_ARCHIVE,
            asset.size,
            "archive de mise à jour",
            true,
        )?;
        let actual = file_sha256(&archive_temp)?;
        if actual != expected {
            return Err("somme SHA-256 de l'archive invalide".to_string());
        }
        fetch_to_file(
            &transfer,
            &signature.browser_download_url,
            &signature_temp,
            MAX_SIGNATURE,
            signature.size,
            "signature minisign",
            true,
        )?;
        verify_signature(
            &archive_temp,
            &signature_temp,
            include_str!("../assets/minisign.pub"),
        )?;
        // Publication seulement après validation complète.
        std::fs::rename(&archive_temp, &path)
            .map_err(|err| format!("archive de mise à jour non publiée : {err}"))?;
        if let Err(err) = std::fs::rename(&signature_temp, &signature_path) {
            let _ = std::fs::remove_file(&path);
            return Err(format!("signature de mise à jour non publiée : {err}"));
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&archive_temp);
        let _ = std::fs::remove_file(&signature_temp);
    }
    result?;
    Ok(path)
}

/// Vérifie que le dossier du binaire courant est inscriptible avant de
/// télécharger 11 Mo pour rien. Le remplacement se fait par renommage dans ce
/// même dossier, donc un binaire dans `/usr/bin` sans droits échoue ici.
pub fn can_replace(target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "chemin du binaire sans dossier parent".to_string())?;
    if !parent.is_dir() {
        return Err(format!(
            "dossier du binaire introuvable : {}",
            parent.display()
        ));
    }
    let probe = parent.join(format!(
        ".quark-write-test-{}-{}",
        std::process::id(),
        crate::config::now_ts()
    ));
    let result = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe);
    let _ = std::fs::remove_file(&probe);
    result
        .map(|_| ())
        .map_err(|err| format!("le dossier du binaire n'est pas inscriptible : {err}"))
}

/// Télécharge le paquet, en extrait `quark/quark` ou lit l'AppImage, vérifie son
/// architecture et sa version, puis l'écrit à côté de la cible sans la remplacer
/// encore. Le nom `quark/quark` est celui produit par le workflow de release.
pub fn stage(
    client: &Client,
    release: &Release,
    asset: &Asset,
    dir: &Path,
    target: &Path,
) -> Result<StagedUpdate, String> {
    can_replace(target)?;
    cleanup_archives(dir);
    let archive = download(client, release, asset, dir)?;
    stage_downloaded(release, asset, target, &archive)
}

/// Extrait et vérifie une archive déjà téléchargée, puis prépare le binaire à
/// côté de la cible. En cas d'échec, l'archive, sa signature et le binaire
/// temporaire sont supprimés : rien de partiel ne reste.
fn stage_downloaded(
    release: &Release,
    asset: &Asset,
    target: &Path,
    archive: &Path,
) -> Result<StagedUpdate, String> {
    stage_downloaded_with(release, asset, target, archive, true)
}

fn stage_downloaded_with(
    release: &Release,
    asset: &Asset,
    target: &Path,
    archive: &Path,
    check_version: bool,
) -> Result<StagedUpdate, String> {
    let signature = signature_path_for(archive);
    let mut binary_created: Option<PathBuf> = None;
    let result = (|| -> Result<StagedUpdate, String> {
        // Archive tar : le membre `quark/quark` est extrait puis contrôlé.
        // AppImage : copie en flux, jamais chargée entière en RAM.
        let appimage = asset.name.ends_with(".AppImage");
        let tar_member = if appimage {
            None
        } else {
            let tar_bytes = decompress_archive(archive)?;
            Some(crate::archive::extract_member(&tar_bytes, "quark/quark")?)
        };
        if let Some(bytes) = &tar_member {
            verify_elf_x86_64(bytes)?;
        }

        let parent = target
            .parent()
            .ok_or_else(|| "chemin du binaire sans dossier parent".to_string())?;
        let name = target
            .file_name()
            .ok_or_else(|| "nom du binaire introuvable".to_string())?;
        let binary = parent.join(format!(
            ".{}.update-{}-{}",
            name.to_string_lossy(),
            std::process::id(),
            crate::config::new_id()
        ));
        binary_created = Some(binary.clone());
        match &tar_member {
            Some(bytes) => write_executable(&binary, bytes)?,
            None => copy_appimage_executable(archive, &binary)?,
        }

        let expected = release.tag_name.trim().trim_start_matches(['v', 'V']);
        if expected.is_empty() {
            return Err("la release n'a pas de numéro de version".to_string());
        }
        if check_version {
            verify_binary_version(&binary, expected)?;
        }

        Ok(StagedUpdate {
            target: target.to_path_buf(),
            binary,
            archive: archive.to_path_buf(),
        })
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(archive);
        let _ = std::fs::remove_file(&signature);
        if let Some(binary) = binary_created {
            let _ = std::fs::remove_file(binary);
        }
    }
    result
}

fn decompress_archive(archive: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(archive)
        .map_err(|err| format!("archive de mise à jour illisible : {err}"))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut bytes = Vec::new();
    decoder
        .take(MAX_DECOMPRESSED + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "archive de mise à jour invalide".to_string())?;
    if bytes.len() as u64 > MAX_DECOMPRESSED {
        return Err("archive de mise à jour décompressée trop volumineuse".to_string());
    }
    Ok(bytes)
}

pub(crate) fn verify_elf_x86_64(bytes: &[u8]) -> Result<(), String> {
    // e_ident : ELF, 64 bits, little-endian ; e_machine : x86_64.
    if bytes.len() < 64
        || !bytes.starts_with(b"\x7fELF")
        || bytes[4] != 2
        || bytes[5] != 1
        || u16::from_le_bytes([bytes[18], bytes[19]]) != 0x3e
    {
        return Err("le binaire de la release n'est pas un ELF x86_64".to_string());
    }
    Ok(())
}

/// Copie une AppImage en flux vers le binaire préparé (mode 0755) et contrôle
/// son en-tête ELF sans lire le fichier entier en mémoire.
#[cfg(unix)]
fn copy_appimage_executable(source: &Path, target: &Path) -> Result<(), String> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let size = std::fs::metadata(source)
        .map_err(|err| format!("AppImage de mise à jour illisible : {err}"))?
        .len();
    if size > MAX_APPIMAGE {
        return Err("AppImage de mise à jour trop volumineuse".to_string());
    }
    let mut input = std::fs::File::open(source)
        .map_err(|err| format!("AppImage de mise à jour illisible : {err}"))?;
    let mut header = [0u8; 64];
    let mut read = 0usize;
    while read < header.len() {
        let count = input
            .read(&mut header[read..])
            .map_err(|err| format!("AppImage de mise à jour illisible : {err}"))?;
        if count == 0 {
            break;
        }
        read += count;
    }
    verify_elf_x86_64(&header[..read])?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(target)
        .map_err(|err| format!("écriture du nouveau binaire impossible : {err}"))?;
    output
        .write_all(&header[..read])
        .map_err(|err| format!("écriture du nouveau binaire impossible : {err}"))?;
    let mut limited = (&mut input).take(MAX_APPIMAGE + 1);
    let rest = std::io::copy(&mut limited, &mut output)
        .map_err(|err| format!("écriture du nouveau binaire impossible : {err}"))?;
    if read as u64 + rest > MAX_APPIMAGE {
        return Err("AppImage de mise à jour trop volumineuse".to_string());
    }
    output
        .sync_all()
        .map_err(|err| format!("synchronisation du nouveau binaire impossible : {err}"))?;
    Ok(())
}

#[cfg(unix)]
fn write_executable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(path)
        .map_err(|err| format!("écriture du nouveau binaire impossible : {err}"))?;
    file.write_all(bytes)
        .map_err(|err| format!("écriture du nouveau binaire impossible : {err}"))?;
    file.sync_all()
        .map_err(|err| format!("synchronisation du nouveau binaire impossible : {err}"))?;
    Ok(())
}

/// Le tag GitHub et la version compilée dans le binaire doivent coïncider :
/// cela évite d'installer une archive d'une autre release ou un faux asset.
fn verify_binary_version(path: &Path, expected: &str) -> Result<(), String> {
    verify_binary_version_with_timeout(path, expected, Duration::from_secs(10))
}

fn verify_binary_version_with_timeout(
    path: &Path,
    expected: &str,
    timeout: Duration,
) -> Result<(), String> {
    use std::io::Write as _;

    let temp = std::env::temp_dir().join(format!(
        ".quark-version-check-{}-{}.log",
        std::process::id(),
        crate::config::new_id()
    ));
    let mut file = create_private(&temp)
        .map_err(|err| format!("le nouveau binaire ne peut pas être vérifié : {err}"))?;
    let _ = file.flush();
    let stdout = file.try_clone().ok();
    let mut verify_command = std::process::Command::new(path);
    verify_command
        .arg("--version")
        .env("QUARK_NO_AUTO_UPDATE", "1")
        .env("APPIMAGE_EXTRACT_AND_RUN", "1")
        .stdin(std::process::Stdio::null())
        .stdout(
            stdout
                .map(std::process::Stdio::from)
                .unwrap_or_else(std::process::Stdio::null),
        )
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        verify_command.process_group(0);
    }
    let mut child = verify_command.spawn().map_err(|err| {
        let _ = std::fs::remove_file(&temp);
        format!("le nouveau binaire ne démarre pas : {err}")
    })?;
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    crate::process::terminate_group(
                        child.id() as i32,
                        std::time::Duration::from_millis(200),
                    );
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&temp);
                    return Err(
                        "le nouveau binaire ne répond pas dans le délai autorisé".to_string()
                    );
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&temp);
                return Err(format!("impossible de vérifier le nouveau binaire : {err}"));
            }
        }
    };
    drop(file);
    let text = std::fs::read_to_string(&temp).unwrap_or_default();
    let _ = std::fs::remove_file(&temp);
    let first = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .to_string();
    if status.success() && first == format!("Quark {expected}") {
        Ok(())
    } else {
        Err(format!(
            "la version du binaire ({first}) ne correspond pas à la release v{expected}"
        ))
    }
}

fn journal_path(target: &Path) -> Option<PathBuf> {
    let parent = target.parent()?;
    let name = target.file_name()?;
    // Le nom ne commence pas par `.{binaire}.update-` : le nettoyage des
    // binaires préparés orphelins ne doit jamais effacer le journal.
    Some(parent.join(format!(".quark-update-state-{}", name.to_string_lossy())))
}

/// Écrit l'état de mise à jour atomiquement : fichier temporaire privé
/// synchronisé, puis renommage sur le journal.
fn write_journal(target: &Path, journal: &UpdateJournal) -> Result<(), String> {
    let path =
        journal_path(target).ok_or_else(|| "chemin du binaire sans dossier parent".to_string())?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(
        "{file_name}.tmp-{}-{}",
        std::process::id(),
        crate::config::new_id()
    ));
    let data = serde_json::to_vec(journal).map_err(|err| err.to_string())?;
    {
        use std::io::Write as _;
        let mut file = create_private(&temp)
            .map_err(|err| format!("état de mise à jour non écrit : {err}"))?;
        file.write_all(&data)
            .map_err(|err| format!("état de mise à jour non écrit : {err}"))?;
        file.sync_all()
            .map_err(|err| format!("état de mise à jour non synchronisé : {err}"))?;
    }
    std::fs::rename(&temp, &path).map_err(|err| {
        let _ = std::fs::remove_file(&temp);
        format!("état de mise à jour non publié : {err}")
    })
}

fn read_journal(target: &Path) -> Option<UpdateJournal> {
    let path = journal_path(target)?;
    let data = std::fs::read(&path).ok()?;
    serde_json::from_slice(&data).ok()
}

fn remove_journal(target: &Path) {
    if let Some(path) = journal_path(target) {
        let _ = std::fs::remove_file(path);
    }
}

/// Remplace le binaire par la version préparée. L'ancien binaire est renommé
/// dans le même dossier, ce qui rend l'opération atomique et réversible.
/// Un journal écrit avant le premier renommage permet de restaurer l'ancien
/// binaire si le processus s'arrête entre les deux renommages.
pub fn apply(staged: &StagedUpdate) -> Result<InstalledUpdate, String> {
    apply_with(staged, &|from, to| std::fs::rename(from, to))
}

fn apply_with(
    staged: &StagedUpdate,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<InstalledUpdate, String> {
    if !staged.binary.is_file() {
        return Err("le nouveau binaire préparé est absent".to_string());
    }
    if !staged.target.is_file() {
        return Err("le binaire Quark courant est introuvable".to_string());
    }
    let parent = staged
        .target
        .parent()
        .ok_or_else(|| "chemin du binaire sans dossier parent".to_string())?;
    let name = staged
        .target
        .file_name()
        .ok_or_else(|| "nom du binaire introuvable".to_string())?;
    // Nom unique : une sauvegarde existante n'est jamais écrasée.
    let backup = parent.join(format!(
        ".{}.old-{}-{}",
        name.to_string_lossy(),
        std::process::id(),
        crate::config::new_id()
    ));
    let journal = UpdateJournal {
        phase: "replacing".to_string(),
        target: staged.target.to_string_lossy().into_owned(),
        backup: backup.to_string_lossy().into_owned(),
        binary: staged.binary.to_string_lossy().into_owned(),
    };
    // Journal publié avant toute mutation : un arrêt brutal reste récupérable.
    write_journal(&staged.target, &journal)?;
    if let Err(err) = rename(&staged.target, &backup) {
        remove_journal(&staged.target);
        return Err(format!("sauvegarde de l'ancien binaire impossible : {err}"));
    }
    if let Err(err) = rename(&staged.binary, &staged.target) {
        return match rename(&backup, &staged.target) {
            Ok(()) => {
                remove_journal(&staged.target);
                Err(format!("remplacement du binaire impossible : {err}"))
            }
            // Le journal reste en place : le prochain démarrage restaure la
            // sauvegarde.
            Err(restore) => Err(format!(
                "remplacement du binaire impossible ({err}) et restauration de l'ancien binaire impossible ({restore}) : sauvegarde conservée dans {}",
                backup.display()
            )),
        };
    }
    // La sauvegarde reste jusqu'au prochain démarrage réussi
    // (`finish_startup`), jamais jugée sur son âge.
    let applied = UpdateJournal {
        phase: "applied".to_string(),
        binary: String::new(),
        ..journal
    };
    if write_journal(&staged.target, &applied).is_err() {
        // La cible est déjà en place : effacer l'état « replacing » évite une
        // fausse restauration ; la sauvegarde sera nettoyée comme orpheline.
        remove_journal(&staged.target);
    }
    let _ = std::fs::remove_file(&staged.archive);
    let _ = std::fs::remove_file(signature_path_for(&staged.archive));
    Ok(InstalledUpdate {
        target: staged.target.clone(),
        backup,
    })
}

/// Remplace le processus courant par le nouveau binaire. `exec` ne revient
/// qu'en cas d'erreur : dans ce cas l'appelant peut restaurer la sauvegarde.
pub fn relaunch(target: &Path) -> Result<(), String> {
    use std::os::unix::process::CommandExt as _;
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let error = std::process::Command::new(target).args(args).exec();
    Err(format!("redémarrage de Quark impossible : {error}"))
}

pub fn rollback(installed: &InstalledUpdate) -> Result<(), String> {
    // `rename` remplace la cible atomiquement : un échec laisse toujours un
    // binaire complet à sa place.
    std::fs::rename(&installed.backup, &installed.target)
        .map_err(|err| {
            format!(
                "restauration de l'ancien binaire impossible : {err} (sauvegarde conservée dans {})",
                installed.backup.display()
            )
        })
        .inspect(|_| remove_journal(&installed.target))
}

/// Supprime les archives et signatures d'anciennes mises à jour. Seuls les
/// fichiers produits par le téléchargement sont concernés : le reste du dossier
/// est laissé intact.
pub fn cleanup_archives(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        if name.ends_with(".tar.gz")
            || name.ends_with(".AppImage")
            || name.ends_with(".sha256")
            || name.ends_with(".minisig")
            || update_temp_name(&name)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Récupère un remplacement interrompu et supprime les fichiers de préparation
/// orphelins pour `target`. Une sauvegarde marquée « appliquée » n'est jamais
/// supprimée ici : elle reste jusqu'au démarrage réussi (`finish_startup_at`).
fn cleanup_stale_at(target: &Path) {
    let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
        return;
    };
    let name = name.to_string_lossy();
    let old_prefix = format!(".{name}.old-");
    let update_prefix = format!(".{name}.update-");
    let mut referenced_backup: Option<PathBuf> = None;
    if let Some(journal) = read_journal(target) {
        let backup = PathBuf::from(&journal.backup);
        let binary = PathBuf::from(&journal.binary);
        match journal.phase.as_str() {
            "replacing" => {
                if !target.is_file() {
                    // Coupure entre les deux renommages : remettre l'ancien
                    // binaire, seul moyen de relancer Quark.
                    if backup.is_file() && std::fs::rename(&backup, target).is_ok() {
                        if !binary.as_os_str().is_empty() {
                            let _ = std::fs::remove_file(&binary);
                        }
                        remove_journal(target);
                    }
                    return;
                }
                if backup.is_file() && !binary.as_os_str().is_empty() && binary.is_file() {
                    // Le premier renommage avait eu lieu, mais la cible a été
                    // recréée : remettre la sauvegarde.
                    let _ = std::fs::rename(&backup, target);
                    let _ = std::fs::remove_file(&binary);
                    remove_journal(target);
                } else if backup.is_file() {
                    // Deuxième renommage fait avant la mise à jour du journal :
                    // la sauvegarde reste jusqu'au démarrage réussi.
                    let applied = UpdateJournal {
                        phase: "applied".to_string(),
                        binary: String::new(),
                        ..journal
                    };
                    if write_journal(target, &applied).is_ok() {
                        referenced_backup = Some(backup);
                    }
                } else {
                    if !binary.as_os_str().is_empty() {
                        let _ = std::fs::remove_file(&binary);
                    }
                    remove_journal(target);
                }
            }
            "applied" => {
                referenced_backup = Some(backup);
            }
            _ => {}
        }
    }
    if !target.is_file() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let file_name = file_name.to_string_lossy();
        if !file_name.starts_with(&old_prefix) && !file_name.starts_with(&update_prefix) {
            continue;
        }
        let path = entry.path();
        if journal_path(target).as_ref() == Some(&path) {
            continue;
        }
        if file_name.starts_with(&update_prefix) {
            // Binaire préparé jamais appliqué : inutile.
            let _ = std::fs::remove_file(&path);
        } else if referenced_backup
            .as_ref()
            .is_none_or(|backup| *backup != path)
        {
            // Sauvegarde orpheline (aucun journal ne la référence) : Quark
            // tourne, elle n'a plus de rôle.
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Nettoie les restes d'une mise à jour interrompue au démarrage. Ne touche à
/// aucune sauvegarde « appliquée » : elle reste jusqu'au démarrage réussi.
pub fn cleanup_stale() {
    let Ok(target) = update_target() else {
        return;
    };
    cleanup_stale_at(&target);
}

/// Fin de la mise à jour pour `target` : supprime la sauvegarde et l'état
/// « appliqué ». Renvoie faux si rien n'était en attente ou si la suppression
/// a échoué (le prochain démarrage réessaiera).
fn finish_startup_at(target: &Path) -> bool {
    let Some(journal) = read_journal(target) else {
        return false;
    };
    if journal.phase != "applied" {
        return false;
    }
    let backup = PathBuf::from(&journal.backup);
    if backup.is_file() && std::fs::remove_file(&backup).is_err() {
        return false;
    }
    if !journal.binary.is_empty() {
        let _ = std::fs::remove_file(PathBuf::from(&journal.binary));
    }
    remove_journal(target);
    true
}

/// À appeler une fois le démarrage réussi (fenêtre et état prêts) : la
/// sauvegarde de l'ancien binaire est supprimée et l'état « mise à jour en
/// attente » effacé. Tant que cet appel n'a pas réussi, la sauvegarde reste.
pub fn finish_startup() -> bool {
    let Ok(target) = update_target() else {
        return false;
    };
    finish_startup_at(&target)
}

/// Une mise à jour automatique n'a de sens que pour un binaire installé hors
/// d'un dossier de compilation. `QUARK_NO_AUTO_UPDATE=1` la désactive aussi.
pub fn automatic_update_allowed() -> bool {
    if std::env::var_os("QUARK_NO_AUTO_UPDATE").is_some() {
        return false;
    }
    if cfg!(debug_assertions) {
        return false;
    }
    // Un paquet système ou un Flatpak se met à jour par son gestionnaire, pas
    // en remplaçant un binaire en lecture seule.
    if running_flatpak() || running_system_package() {
        return false;
    }
    if running_appimage().is_some() {
        return true;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    !exe.components()
        .any(|part| part.as_os_str() == std::ffi::OsStr::new("target"))
}

fn fetch_checksum(client: &Client, asset: &Asset) -> Result<String, String> {
    let response = client
        .get(&asset.browser_download_url)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .map_err(|err| format!("somme SHA-256 injoignable : {err}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "somme SHA-256 refusée par GitHub ({})",
            response.status().as_u16()
        ));
    }
    if !allowed_download_host(response.url().as_str()) {
        return Err("somme SHA-256 hors GitHub refusée".to_string());
    }
    let text = crate::net::text(response, 4096, "somme SHA-256")?;
    let digest = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("somme SHA-256 illisible".to_string());
    }
    Ok(digest)
}

fn file_sha256(path: &Path) -> Result<String, String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).map_err(|err| err.to_string())?;
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    Ok(context
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_html_de_release_est_assaini() {
        let html = r#"<h1>Titre</h1><script>alert(1)</script><a href="javascript:alert(1)" onclick="x()">lien</a>"#;
        let clean = sanitize_release_html(html);
        assert!(clean.contains("<h1>Titre</h1>"));
        assert!(!clean.contains("<script>"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("javascript:"));
    }

    #[test]
    fn le_html_de_release_est_deserialise() {
        let release: Release =
            serde_json::from_str(r#"{"tag_name":"v1","body_html":"<p>x</p>"}"#).unwrap();
        assert_eq!(release.body_html, "<p>x</p>");
    }

    #[test]
    fn les_paquets_systeme_ne_sont_pas_mis_a_jour_par_l_app() {
        assert!(is_system_package_path(Path::new("/usr/bin/quark")));
        assert!(is_system_package_path(Path::new("/app/bin/quark")));
        assert!(is_system_package_path(Path::new("/opt/quark/quark")));
        assert!(!is_system_package_path(Path::new(
            "/home/user/.local/bin/quark"
        )));
        assert!(!is_system_package_path(Path::new("/tmp/quark")));
    }

    #[test]
    fn compare_les_versions() {
        assert!(is_newer("v0.4.0", "0.3.0"));
        assert!(is_newer("0.3.1", "0.3.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("v0.3.0", "0.3.0"));
        assert!(!is_newer("v0.2.3", "0.3.0"));
        assert!(!is_newer("pas-une-version", "0.3.0"));
        // Une version finale est proposée à qui tourne une version candidate.
        assert!(is_newer("1.0.0", "1.0.0-rc.1"));
        assert!(is_newer("v1.0.0", "1.0.0-rc.2"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(is_newer("1.0.0-rc.2", "1.0.0-rc.1"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.0-rc.2"));
        assert!(is_newer("1.0.0-rc.10", "1.0.0-rc.2"));
        assert!(is_newer("1.0.0-rc.1", "1.0.0-beta.4"));
        assert!(is_newer("1.0.1", "1.0.0-rc.1"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.1"));
        assert!(!is_newer("1.0.0+build.5", "1.0.0"));
    }

    #[test]
    fn trouve_la_somme_publiee_a_cote_de_larchive() {
        let archive = Asset {
            name: "quark-1.0.9-linux-x86_64.tar.gz".to_string(),
            browser_download_url: "https://exemple/archive".to_string(),
            size: 8_000_000,
        };
        let release = Release {
            tag_name: "v1.0.9".to_string(),
            name: "Quark v1.0.9".to_string(),
            html_url: String::new(),
            body: String::new(),
            body_html: String::new(),
            published_at: String::new(),
            assets: vec![
                archive.clone(),
                Asset {
                    name: "quark-1.0.9-linux-x86_64.tar.gz.sha256".to_string(),
                    browser_download_url: "https://exemple/sha".to_string(),
                    size: 96,
                },
            ],
        };
        assert_eq!(
            release
                .checksum_for(&archive)
                .map(|asset| asset.browser_download_url.as_str()),
            Some("https://exemple/sha")
        );
    }

    #[test]
    fn la_somme_sha256_d_un_fichier_est_calculee() {
        let path = std::env::temp_dir().join(format!(
            "quark-sha-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            file_sha256(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn remplace_le_binaire_et_restaure_en_cas_d_echec_de_relance() {
        let dir = std::env::temp_dir().join(format!("quark-update-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("quark");
        let binary = dir.join(".quark.update-test");
        let archive = dir.join("quark.tar.gz");
        std::fs::write(&target, b"ancien").unwrap();
        std::fs::write(&binary, b"nouveau").unwrap();
        std::fs::write(&archive, b"archive").unwrap();
        let archive_signature = signature_path_for(&archive);
        std::fs::write(&archive_signature, b"signature").unwrap();
        let staged = StagedUpdate {
            target: target.clone(),
            binary,
            archive: archive.clone(),
        };
        let installed = apply(&staged).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"nouveau");
        assert!(!archive.exists() && !archive_signature.exists());
        assert_eq!(std::fs::read(&installed.backup).unwrap(), b"ancien");
        rollback(&installed).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"ancien");
        assert!(!installed.backup.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn la_version_du_binaire_est_controlee() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!(
            "quark-update-version-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::write(
            &path,
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then printf 'Quark 1.1.4\\n'; else printf 'Usage: quark [--demo]\\n'; fi\n",
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(verify_binary_version(&path, "1.1.4").is_ok());
        let error = verify_binary_version(&path, "1.1.3").unwrap_err();
        assert!(error.contains("Quark 1.1.4"), "{error}");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn choisit_le_paquet_selon_le_mode_d_execution() {
        let release = Release {
            tag_name: "v0.4.0".to_string(),
            name: String::new(),
            html_url: String::new(),
            body: String::new(),
            body_html: String::new(),
            published_at: String::new(),
            assets: vec![
                Asset {
                    name: "quark-0.4.0-linux-x86_64.tar.gz".to_string(),
                    browser_download_url: "https://exemple/archive".to_string(),
                    size: 8_000_000,
                },
                Asset {
                    name: "quark-0.4.0-linux-x86_64.AppImage".to_string(),
                    browser_download_url: "https://exemple/appimage".to_string(),
                    size: 70_000_000,
                },
            ],
        };
        assert_eq!(
            release.package(false).map(|asset| asset.name.as_str()),
            Some("quark-0.4.0-linux-x86_64.tar.gz")
        );
        assert_eq!(
            release.package(true).map(|asset| asset.name.as_str()),
            Some("quark-0.4.0-linux-x86_64.AppImage")
        );
    }

    #[test]
    fn reconnait_l_appimage_qui_execute_le_processus() {
        let dir = std::env::temp_dir().join(format!(
            "quark-appimage-path-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let appimage = dir.join("Quark-2.3.2-x86_64.AppImage");
        std::fs::write(&appimage, b"appimage").unwrap();
        assert_eq!(
            appimage_from_env(Some(appimage.clone().into_os_string())),
            Some(appimage)
        );
        assert_eq!(
            appimage_from_env(Some(dir.join("absent.AppImage").into_os_string())),
            None
        );
        assert_eq!(appimage_from_env(None), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn trouve_larchive_de_la_release() {
        let release = Release {
            tag_name: "v0.4.0".to_string(),
            name: "Quark v0.4.0".to_string(),
            html_url: String::new(),
            body: String::new(),
            body_html: String::new(),
            published_at: String::new(),
            assets: vec![
                Asset {
                    name: "quark-0.4.0-linux-x86_64.tar.gz.sha256".to_string(),
                    browser_download_url: "https://exemple/sha".to_string(),
                    size: 64,
                },
                Asset {
                    name: "quark-0.4.0-linux-x86_64.tar.gz".to_string(),
                    browser_download_url: "https://exemple/archive".to_string(),
                    size: 8_000_000,
                },
            ],
        };
        assert_eq!(
            release.archive().map(|asset| asset.name.as_str()),
            Some("quark-0.4.0-linux-x86_64.tar.gz")
        );
    }

    #[test]
    fn une_signature_valide_est_acceptee() {
        let dir = std::env::temp_dir().join(format!("quark-sig-ok-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("quark.tar.gz");
        std::fs::write(&archive, b"test").unwrap();
        let signature = dir.join("test.minisig");
        std::fs::copy("src/testdata/minisign/test.minisig", &signature).unwrap();
        assert!(
            verify_signature(
                &archive,
                &signature,
                include_str!("testdata/minisign/test.pub")
            )
            .is_ok()
        );
    }

    #[test]
    fn refuse_une_signature_invalide() {
        let dir = std::env::temp_dir().join(format!("quark-sig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("quark.tar.gz");
        let signature = dir.join("quark.tar.gz.minisig");
        std::fs::write(&archive, b"pas le bon fichier").unwrap();
        std::fs::copy("src/testdata/minisign/bad.minisig", &signature).unwrap();
        assert!(
            verify_signature(
                &archive,
                &signature,
                include_str!("testdata/minisign/test.pub")
            )
            .is_err()
        );
    }

    #[test]
    fn refuse_un_hote_inconnu() {
        assert!(!allowed_download_host("https://evil.example/quark.tar.gz"));
        assert!(allowed_download_host(
            "https://github.com/Matheotaku4/Quark/releases/download/v2.2.0/quark.tar.gz"
        ));
        assert!(allowed_download_host(
            "https://objects.githubusercontent.com/abc"
        ));
        assert!(allowed_download_host(
            "https://release-assets.githubusercontent.com/abc"
        ));
        for rejected in [
            "http://github.com/Matheotaku4/Quark/releases/download/v2.2.0/quark.tar.gz",
            "https://user:pass@github.com/Matheotaku4/Quark/releases/download/v2.2.0/quark.tar.gz",
            "https://github.com:8443/Matheotaku4/Quark/releases/download/v2.2.0/quark.tar.gz",
        ] {
            assert!(!allowed_download_host(rejected), "{rejected}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn un_binaire_qui_ne_repond_pas_est_arrete() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "quark-version-timeout-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("binaire");
        std::fs::write(&script, "#!/bin/sh\nsleep 5\necho 'Quark 9.9.9'\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = std::time::Instant::now();
        let error = verify_binary_version_with_timeout(
            &script,
            "3.7.0",
            std::time::Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.contains("délai"), "{error}");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "la vérification a attendu trop longtemps"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn les_anciennes_archives_de_mise_a_jour_sont_supprimees() {
        let dir = std::env::temp_dir().join(format!(
            "quark-update-clean-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("quark-2.3.0-linux-x86_64.tar.gz");
        let checksum = dir.join("quark-2.3.0-linux-x86_64.tar.gz.sha256");
        let signature = dir.join("quark-2.3.0-linux-x86_64.tar.gz.minisig");
        let appimage = dir.join("quark-2.3.0-linux-x86_64.AppImage");
        let appimage_signature = dir.join("quark-2.3.0-linux-x86_64.AppImage.minisig");
        let partial = dir.join(".quark-2.3.0-linux-x86_64.tar.gz.part-42-abc");
        let partial_sig = dir.join(".quark-2.3.0-linux-x86_64.tar.gz.minisig.part-42-abc");
        let keep = dir.join("notes.txt");
        for path in [
            &archive,
            &checksum,
            &signature,
            &appimage,
            &appimage_signature,
            &partial,
            &partial_sig,
            &keep,
        ] {
            std::fs::write(path, b"x").unwrap();
        }
        cleanup_archives(&dir);
        assert!(!archive.exists());
        assert!(!checksum.exists());
        assert!(!signature.exists());
        assert!(!appimage.exists());
        assert!(!appimage_signature.exists());
        assert!(!partial.exists() && !partial_sig.exists());
        assert!(keep.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn une_signature_valide_refuse_un_autre_artefact() {
        let dir = std::env::temp_dir().join(format!(
            "quark-sig-wrong-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("quark.tar.gz");
        std::fs::write(&archive, b"un autre contenu que celui signe").unwrap();
        let signature = dir.join("test.minisig");
        std::fs::copy("src/testdata/minisign/test.minisig", &signature).unwrap();
        let error = verify_signature(
            &archive,
            &signature,
            include_str!("testdata/minisign/test.pub"),
        )
        .unwrap_err();
        assert!(error.contains("signature"), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn une_archive_corrompue_est_nettoyee_sans_toucher_la_cible() {
        let base = std::env::temp_dir().join(format!(
            "quark-update-corrupt-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let updates = base.join("updates");
        let install = base.join("install");
        std::fs::create_dir_all(&updates).unwrap();
        std::fs::create_dir_all(&install).unwrap();
        let target = install.join("quark");
        std::fs::write(&target, b"ancien binaire").unwrap();
        let archive = updates.join("quark-9.9.9-linux-x86_64.tar.gz");
        std::fs::write(&archive, b"ceci n'est pas du gzip").unwrap();
        std::fs::write(signature_path_for(&archive), b"signature").unwrap();
        let release = Release {
            tag_name: "v9.9.9".to_string(),
            name: String::new(),
            html_url: String::new(),
            body: String::new(),
            body_html: String::new(),
            published_at: String::new(),
            assets: Vec::new(),
        };
        let asset = Asset {
            name: "quark-9.9.9-linux-x86_64.tar.gz".to_string(),
            browser_download_url: String::new(),
            size: 0,
        };
        let error = stage_downloaded(&release, &asset, &target, &archive).unwrap_err();
        assert!(error.contains("archive"), "{error}");
        assert!(!archive.exists());
        assert!(!signature_path_for(&archive).exists());
        assert_eq!(std::fs::read(&target).unwrap(), b"ancien binaire");
        let leftovers: Vec<String> = std::fs::read_dir(&install)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".update-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn une_archive_de_mauvaise_version_est_refusee_et_nettoyee() {
        let Ok(elf) = std::fs::read("/bin/true") else {
            return;
        };
        if verify_elf_x86_64(&elf).is_err() {
            return;
        }
        let base = std::env::temp_dir().join(format!(
            "quark-update-version-wrong-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let updates = base.join("updates");
        let install = base.join("install");
        std::fs::create_dir_all(&updates).unwrap();
        std::fs::create_dir_all(&install).unwrap();
        let target = install.join("quark");
        std::fs::write(&target, b"ancien binaire").unwrap();
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut header = tar::Header::new_gnu();
            header.set_size(elf.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "quark/quark", &elf[..])
                .unwrap();
            builder.finish().unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        use std::io::Write as _;
        encoder.write_all(&tar_bytes).unwrap();
        let archive = updates.join("quark-9.9.9-linux-x86_64.tar.gz");
        std::fs::write(&archive, encoder.finish().unwrap()).unwrap();
        std::fs::write(signature_path_for(&archive), b"signature").unwrap();
        let release = Release {
            tag_name: "v9.9.9".to_string(),
            name: String::new(),
            html_url: String::new(),
            body: String::new(),
            body_html: String::new(),
            published_at: String::new(),
            assets: Vec::new(),
        };
        let asset = Asset {
            name: "quark-9.9.9-linux-x86_64.tar.gz".to_string(),
            browser_download_url: String::new(),
            size: 0,
        };
        let error = stage_downloaded(&release, &asset, &target, &archive).unwrap_err();
        assert!(
            error.contains("ne correspond pas") || error.contains("démarre"),
            "{error}"
        );
        assert!(!archive.exists());
        assert!(!signature_path_for(&archive).exists());
        assert_eq!(std::fs::read(&target).unwrap(), b"ancien binaire");
        let leftovers: Vec<String> = std::fs::read_dir(&install)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".update-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_echec_de_remplacement_restaure_l_ancien_binaire() {
        let dir = std::env::temp_dir().join(format!(
            "quark-update-apply-fail-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("quark");
        let binary = dir.join(".quark.update-test");
        let archive = dir.join("quark.tar.gz");
        std::fs::write(&target, b"ancien").unwrap();
        std::fs::write(&binary, b"nouveau").unwrap();
        std::fs::write(&archive, b"archive").unwrap();
        let staged = StagedUpdate {
            target: target.clone(),
            binary: binary.clone(),
            archive: archive.clone(),
        };
        // Le remplacement échoue (deuxième renommage) : l'ancien binaire est
        // remis en place et l'erreur indique l'injection.
        let error = apply_with(&staged, &|from, to| {
            if from == binary.as_path() {
                Err(std::io::Error::other("injection d'échec"))
            } else {
                std::fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(
            error.contains("remplacement") && error.contains("injection"),
            "{error}"
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"ancien");
        assert!(
            binary.is_file(),
            "le binaire préparé reste disponible pour un nouvel essai"
        );
        let backups: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().contains(".old-"))
            })
            .collect();
        assert!(
            backups.is_empty(),
            "la sauvegarde a été restaurée : {backups:?}"
        );
        // Si la restauration échoue aussi, l'erreur est combinée et la
        // sauvegarde est conservée.
        let error = apply_with(&staged, &|from, to| {
            let name = from
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if from == binary.as_path() || name.contains(".old-") {
                Err(std::io::Error::other("injection d'échec"))
            } else {
                std::fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(
            error.contains("remplacement")
                && error.contains("restauration")
                && error.contains("sauvegarde conservée"),
            "{error}"
        );
        assert!(!target.exists());
        let backup = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().contains(".old-"))
            })
            .expect("sauvegarde conservée");
        assert_eq!(std::fs::read(&backup).unwrap(), b"ancien");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn un_rollback_impossible_signale_ou_est_la_sauvegarde() {
        let dir = std::env::temp_dir().join(format!(
            "quark-update-rollback-fail-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let installed = InstalledUpdate {
            target: dir.join("quark"),
            backup: dir.join("absent.old"),
        };
        let error = rollback(&installed).unwrap_err();
        assert!(
            error.contains("restauration") && error.contains("sauvegarde conservée"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn le_dossier_cible_est_verifie_avant_la_mise_a_jour() {
        let dir = std::env::temp_dir().join(format!(
            "quark-update-replace-check-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("quark");
        std::fs::write(&target, b"binaire").unwrap();
        can_replace(&target).unwrap();
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".quark-write-test-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let missing = dir.join("absent").join("quark");
        let error = can_replace(&missing).unwrap_err();
        assert!(error.contains("introuvable"), "{error}");
        let blocker = dir.join("fichier");
        std::fs::write(&blocker, b"x").unwrap();
        assert!(can_replace(&blocker.join("quark")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn un_transfert_lent_depasse_l_ancien_delai_sans_echouer() {
        use std::io::Write as _;
        let body: Vec<u8> = (0..96_000u32).map(|i| (i % 251) as u8).collect();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let served = body.clone();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let served = served.clone();
                std::thread::spawn(move || {
                    let mut request = [0u8; 2048];
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                    let _ = stream.read(&mut request);
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        served.len()
                    );
                    if stream.write_all(header.as_bytes()).is_err() {
                        return;
                    }
                    for chunk in served.chunks(24_000) {
                        if stream.write_all(chunk).is_err() {
                            return;
                        }
                        let _ = stream.flush();
                        std::thread::sleep(Duration::from_millis(300));
                    }
                });
            }
        });
        let url = format!("http://{address}/quark-4.3.6-linux-x86_64.tar.gz");
        // Ancien comportement : un délai de 250 ms par opération coupait un
        // transfert qui marque une pause de 300 ms (4 morceaux, ≈ 1,2 s).
        let old = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(250))
            .no_proxy()
            .build()
            .unwrap();
        let old_response = old.get(&url).send().unwrap();
        let mut sink = Vec::new();
        assert!(
            std::io::copy(&mut old_response.take(10_000_000), &mut sink).is_err(),
            "un délai total coupe le transfert lent"
        );
        // Nouveau client : aucun délai total, seule l'inactivité est bornée.
        let client = base_download_builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!(
            "quark-update-slow-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("archive.bin");
        let copied = fetch_to_file(
            &client,
            &url,
            &path,
            1_000_000,
            body.len() as u64,
            "archive de test",
            false,
        )
        .unwrap();
        assert_eq!(copied, body.len() as u64);
        assert_eq!(std::fs::read(&path).unwrap(), body);
        let _ = server.join();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn la_mise_a_jour_3_7_4_vers_4_3_6_va_jusqu_au_demarrage_reussi() {
        let Ok(elf) = std::fs::read("/bin/true") else {
            return;
        };
        if verify_elf_x86_64(&elf).is_err() {
            return;
        }
        let base = std::env::temp_dir().join(format!(
            "quark-update-e2e-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let updates = base.join("updates");
        let install = base.join("install");
        std::fs::create_dir_all(&updates).unwrap();
        std::fs::create_dir_all(&install).unwrap();
        let target = install.join("quark");
        std::fs::write(&target, b"Quark 3.7.4").unwrap();
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut header = tar::Header::new_gnu();
            header.set_size(elf.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, "quark/quark", &elf[..])
                .unwrap();
            builder.finish().unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        use std::io::Write as _;
        encoder.write_all(&tar_bytes).unwrap();
        let archive = updates.join("quark-4.3.6-linux-x86_64.tar.gz");
        std::fs::write(&archive, encoder.finish().unwrap()).unwrap();
        std::fs::write(signature_path_for(&archive), b"signature").unwrap();
        let release = Release {
            tag_name: "v4.3.6".to_string(),
            name: String::new(),
            html_url: String::new(),
            body: String::new(),
            body_html: String::new(),
            published_at: String::new(),
            assets: Vec::new(),
        };
        let asset = Asset {
            name: "quark-4.3.6-linux-x86_64.tar.gz".to_string(),
            browser_download_url: String::new(),
            size: 0,
        };
        // La version est contrôlée par un test dédié ; ici, le binaire de
        // test est un ELF valide qui ne répond pas `Quark 4.3.6`.
        let staged = stage_downloaded_with(&release, &asset, &target, &archive, false).unwrap();
        let installed = apply(&staged).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), elf);
        assert_eq!(std::fs::read(&installed.backup).unwrap(), b"Quark 3.7.4");
        assert!(!archive.exists());
        assert_eq!(
            read_journal(&target).map(|journal| journal.phase),
            Some("applied".to_string())
        );
        // Démarrage suivant : la sauvegarde n'est pas jugée sur son âge et
        // reste tant que le démarrage n'est pas déclaré réussi.
        cleanup_stale_at(&target);
        assert!(
            installed.backup.is_file(),
            "la sauvegarde survit au démarrage avant la fin réussie"
        );
        assert!(finish_startup_at(&target));
        assert!(!installed.backup.exists());
        assert!(read_journal(&target).is_none());
        assert!(!finish_startup_at(&target));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn une_coupure_entre_les_renommages_restaure_l_ancien_binaire() {
        let dir = std::env::temp_dir().join(format!(
            "quark-update-crash-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("quark");
        let backup = dir.join(".quark.old-1-test");
        let binary = dir.join(".quark.update-1-test");
        std::fs::write(&backup, b"ancien").unwrap();
        std::fs::write(&binary, b"nouveau").unwrap();
        let journal = UpdateJournal {
            phase: "replacing".to_string(),
            target: target.to_string_lossy().into_owned(),
            backup: backup.to_string_lossy().into_owned(),
            binary: binary.to_string_lossy().into_owned(),
        };
        write_journal(&target, &journal).unwrap();
        assert!(!target.exists());
        cleanup_stale_at(&target);
        assert_eq!(std::fs::read(&target).unwrap(), b"ancien");
        assert!(!backup.exists());
        assert!(!binary.exists());
        assert!(read_journal(&target).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn une_coupure_apres_le_second_renommage_garde_la_sauvegarde() {
        let dir = std::env::temp_dir().join(format!(
            "quark-update-crash2-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("quark");
        let backup = dir.join(".quark.old-1-test");
        let binary = dir.join(".quark.update-1-test");
        std::fs::write(&target, b"nouveau").unwrap();
        std::fs::write(&backup, b"ancien").unwrap();
        let journal = UpdateJournal {
            phase: "replacing".to_string(),
            target: target.to_string_lossy().into_owned(),
            backup: backup.to_string_lossy().into_owned(),
            binary: binary.to_string_lossy().into_owned(),
        };
        write_journal(&target, &journal).unwrap();
        cleanup_stale_at(&target);
        assert_eq!(std::fs::read(&target).unwrap(), b"nouveau");
        assert_eq!(
            read_journal(&target).map(|journal| journal.phase),
            Some("applied".to_string())
        );
        assert!(backup.is_file());
        assert!(finish_startup_at(&target));
        assert!(!backup.exists());
        assert!(read_journal(&target).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
