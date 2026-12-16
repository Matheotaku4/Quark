//! Catalogue public de RecompLauncher (ports natifs de jeux console) et
//! installation des versions Linux depuis les releases GitHub.
//!
//! Le catalogue est un gros JSON statique. On n'en garde qu'une fiche compacte
//! en cache pour éviter de re-télécharger 11 Mo à chaque ouverture de l'onglet.

use crate::config::{data_dir, now_ts};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const CATALOG_URL: &str = "https://recomplauncher.com/pc-catalog.json";
const CACHE_TTL_SECS: i64 = 6 * 60 * 60;
const MAX_RELEASE_JSON: u64 = 2 * 1024 * 1024;
const MAX_DOWNLOAD: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct RecompFile {
    pub name: Option<String>,
    pub sha256: Option<String>,
    pub scan: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct RecompApp {
    pub id: String,
    pub name: String,
    pub game: String,
    pub origin: String,
    pub repo: String,
    pub version: String,
    pub released: String,
    pub size: String,
    pub blurb: String,
    pub author: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub icon: Option<String>,
    pub logo: Option<String>,
    pub systems: Vec<String>,
    pub tags: Vec<String>,
    pub features: Vec<String>,
    pub genre: String,
    pub players: u64,
    pub downloads: u64,
    pub stars: u64,
    pub needs: String,
    pub license: String,
    pub url: String,
    pub assets: BTreeMap<String, String>,
    pub files: BTreeMap<String, RecompFile>,
    pub boot_start: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snapshot {
    pub updated: String,
    pub fetched_at: i64,
    pub stale: bool,
    pub error: Option<String>,
    pub apps: Vec<RecompApp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    pub install_dir: PathBuf,
    pub executable: PathBuf,
}

#[derive(Deserialize)]
struct RawCatalog {
    #[serde(default)]
    updated: String,
    #[serde(default)]
    apps: Vec<RawApp>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawApp {
    id: String,
    name: String,
    game: String,
    origin: String,
    repo: String,
    version: String,
    released: String,
    size: String,
    blurb: String,
    description: String,
    author: String,
    cover: String,
    hero: String,
    icon: String,
    logo: String,
    project_grid: String,
    systems: Vec<String>,
    tags: Vec<String>,
    features: Vec<String>,
    genre: String,
    players: u64,
    downloads: u64,
    stars: u64,
    needs: String,
    license: String,
    assets: BTreeMap<String, String>,
    files: BTreeMap<String, RecompFile>,
    boot: Option<RawBoot>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawBoot {
    start: String,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    updated: String,
    fetched_at: i64,
    apps: Vec<RecompApp>,
}

pub fn cache_path() -> PathBuf {
    data_dir().join("recomp-cache.json")
}

fn image(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.to_string())
}

pub fn parse_catalog(text: &str) -> Result<(String, Vec<RecompApp>), String> {
    let raw: RawCatalog = serde_json::from_str(text)
        .map_err(|error| format!("catalogue RecompLauncher invalide : {error}"))?;
    let apps = raw
        .apps
        .into_iter()
        .filter(|app| !app.id.trim().is_empty())
        .map(|app| {
            let cover = image(&app.cover).or_else(|| image(&app.project_grid));
            let hero = image(&app.hero).or_else(|| cover.clone());
            RecompApp {
                url: format!("https://recomplauncher.com/game/{}", app.id),
                id: app.id,
                name: app.name,
                game: app.game,
                origin: app.origin,
                repo: app.repo,
                version: app.version,
                released: app.released,
                size: app.size,
                blurb: if app.blurb.trim().is_empty() {
                    app.description
                } else {
                    app.blurb
                },
                author: app.author,
                cover,
                hero,
                icon: image(&app.icon),
                logo: image(&app.logo),
                systems: app.systems,
                tags: app.tags,
                features: app.features,
                genre: app.genre,
                players: app.players,
                downloads: app.downloads,
                stars: app.stars,
                needs: app.needs,
                license: app.license,
                assets: app.assets,
                files: app.files,
                boot_start: app
                    .boot
                    .map(|boot| boot.start)
                    .filter(|start| !start.trim().is_empty()),
            }
        })
        .collect();
    Ok((raw.updated, apps))
}

fn load_cache(path: &Path) -> Option<Cache> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_cache(path: &Path, cache: &Cache) {
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(cache) else {
        return;
    };
    let temp = parent.join(format!(".recomp-{}.tmp", std::process::id()));
    if std::fs::write(&temp, bytes).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

fn snapshot(cache: Cache, stale: bool, error: Option<String>) -> Snapshot {
    Snapshot {
        updated: cache.updated,
        fetched_at: cache.fetched_at,
        stale,
        error,
        apps: cache.apps,
    }
}

fn fetch() -> Result<Cache, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(CATALOG_URL)
        .send()
        .map_err(|error| format!("RecompLauncher injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "RecompLauncher a répondu {}",
            response.status().as_u16()
        ));
    }
    let text = crate::net::text(response, 32 * 1024 * 1024, "catalogue RecompLauncher")?;
    let (updated, apps) = parse_catalog(&text)?;
    Ok(Cache {
        updated,
        fetched_at: now_ts(),
        apps,
    })
}

/// Charge le catalogue, depuis le cache quand il est encore frais.
pub fn catalog(refresh: bool) -> Result<Snapshot, String> {
    let path = cache_path();
    let cached = load_cache(&path);
    if !refresh && let Some(cache) = cached.as_ref() {
        let stale = now_ts().saturating_sub(cache.fetched_at) > CACHE_TTL_SECS
            || cache.apps.iter().all(|app| app.assets.is_empty());
        return Ok(snapshot(
            Cache {
                updated: cache.updated.clone(),
                fetched_at: cache.fetched_at,
                apps: cache.apps.clone(),
            },
            stale,
            None,
        ));
    }
    match fetch() {
        Ok(cache) => {
            save_cache(&path, &cache);
            Ok(snapshot(cache, false, None))
        }
        Err(error) => cached
            .map(|cache| snapshot(cache, true, Some(error.clone())))
            .ok_or(error),
    }
}

/// `owner/repo` d'un projet GitHub, sans URL ni suffixe.
pub fn github_repo(app: &RecompApp) -> Option<(String, String)> {
    let raw = app.repo.trim().trim_end_matches('/');
    let raw = raw.strip_prefix("https://github.com/").unwrap_or(raw);
    let mut parts = raw.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

/// Motif glob insensible à la casse (`*`, `?`), sans allocation par caractère.
pub fn glob_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<u8> = pattern
        .bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .collect();
    let t: Vec<u8> = text.bytes().map(|byte| byte.to_ascii_lowercase()).collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star_p = Some(pi);
            pi += 1;
            star_t = ti;
        } else if let Some(star) = star_p {
            pi = star + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

fn ignored_asset(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [
        "debug",
        "symbols",
        "source",
        "src",
        "server",
        "dedicated",
        "pdb",
        ".sha",
        ".sig",
        ".txt",
        ".json",
        ".md",
        "legal",
    ]
    .iter()
    .any(|token| low.contains(token))
}

fn asset_score(name: &str) -> i32 {
    let low = name.to_ascii_lowercase();
    let mut score = 0;
    if low.contains("linux") || low.contains("appimage") {
        score += 20;
    }
    if low.contains("x86_64") || low.contains("amd64") || low.contains("x64") {
        score += 5;
    }
    if low.ends_with(".appimage") {
        score += 15;
    } else if low.ends_with(".zip") {
        score += 10;
    } else if low.ends_with(".tar.gz") || low.ends_with(".tgz") {
        score += 8;
    } else if low.ends_with(".tar") {
        score += 4;
    }
    if low.contains("windows") || low.contains("win64") || low.contains("win32") {
        score -= 40;
    }
    if low.contains("macos") || low.contains("darwin") || low.contains("osx") {
        score -= 40;
    }
    score
}

/// Choisit l'asset Linux : le motif du catalogue d'abord, puis une heuristique.
pub fn pick_asset<'a>(
    assets: &'a [ReleaseAsset],
    pattern: Option<&str>,
) -> Option<&'a ReleaseAsset> {
    let candidates: Vec<&ReleaseAsset> = assets
        .iter()
        .filter(|asset| !ignored_asset(&asset.name))
        .collect();
    if let Some(pattern) = pattern.map(str::trim).filter(|pattern| !pattern.is_empty())
        && let Some(hit) = candidates
            .iter()
            .find(|asset| glob_matches(pattern, &asset.name))
    {
        return Some(hit);
    }
    candidates
        .into_iter()
        .filter(|asset| asset_score(&asset.name) > 0)
        .max_by_key(|asset| asset_score(&asset.name))
}

#[derive(Deserialize)]
struct RawRelease {
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

pub fn parse_release_assets(text: &str, repo: &str) -> Result<Vec<ReleaseAsset>, String> {
    let raw: RawRelease =
        serde_json::from_str(text).map_err(|error| format!("release GitHub invalide : {error}"))?;
    let prefix = format!("https://github.com/{repo}/releases/download/");
    let mut assets = Vec::new();
    for asset in raw.assets {
        if asset.name.trim().is_empty() || !asset.browser_download_url.starts_with(&prefix) {
            continue;
        }
        if crate::net::validate_public_https(&asset.browser_download_url, false).is_err() {
            continue;
        }
        let sha256 = asset
            .digest
            .and_then(|digest| digest.strip_prefix("sha256:").map(str::to_string))
            .filter(|digest| digest.len() == 64 && digest.chars().all(|ch| ch.is_ascii_hexdigit()))
            .map(|digest| digest.to_ascii_lowercase());
        assets.push(ReleaseAsset {
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
            sha256,
        });
    }
    Ok(assets)
}

/// Dernière release GitHub du projet, avec ses assets vérifiables.
pub fn fetch_release(app: &RecompApp) -> Result<Vec<ReleaseAsset>, String> {
    let (owner, repo) =
        github_repo(app).ok_or_else(|| "Ce portage n'est pas publié sur GitHub.".to_string())?;
    let full = format!("{owner}/{repo}");
    let response = crate::artwork::http()
        .get(format!(
            "https://api.github.com/repos/{full}/releases/latest"
        ))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .map_err(|error| format!("GitHub injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!("GitHub a répondu {}", response.status().as_u16()));
    }
    let text = crate::net::text(response, MAX_RELEASE_JSON, "release RecompLauncher")?;
    parse_release_assets(&text, &full)
}

fn safe_id(id: &str) -> String {
    let value: String = id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    if value.is_empty() {
        "recomp".to_string()
    } else {
        value
    }
}

fn safe_file_name(name: &str) -> String {
    name.rsplit('/')
        .next()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("release.bin")
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '\\')
        .collect()
}

fn file_sha256(path: &Path) -> Result<String, String> {
    use ring::digest::{Context, SHA256};
    let mut file = std::fs::File::open(path).map_err(|_| "archive illisible".to_string())?;
    let mut context = Context::new(&SHA256);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| "archive illisible".to_string())?;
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

fn download(
    client: &reqwest::blocking::Client,
    asset: &ReleaseAsset,
    path: &Path,
) -> Result<(), String> {
    let response = client
        .get(&asset.url)
        .send()
        .map_err(|error| format!("téléchargement RecompLauncher impossible : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub a répondu {} pour {}",
            response.status().as_u16(),
            asset.name
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_DOWNLOAD)
    {
        return Err("release RecompLauncher trop volumineuse".to_string());
    }
    let mut file =
        std::fs::File::create(path).map_err(|_| "fichier de release non créé".to_string())?;
    let copied = std::io::copy(&mut response.take(MAX_DOWNLOAD + 1), &mut file)
        .map_err(|_| "téléchargement RecompLauncher interrompu".to_string())?;
    if copied > MAX_DOWNLOAD {
        return Err("release RecompLauncher trop volumineuse".to_string());
    }
    if asset.size > 0 && copied != asset.size {
        return Err(format!(
            "release incomplète : {copied} octets reçus, {} annoncés",
            asset.size
        ));
    }
    Ok(())
}

fn expected_digest(app: &RecompApp, asset: &ReleaseAsset) -> Option<String> {
    if let Some(digest) = asset.sha256.as_deref() {
        let digest = digest.trim();
        if digest.len() == 64 && digest.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Some(digest.to_ascii_lowercase());
        }
        return None;
    }
    let file = app.files.get("linux")?;
    if let Some(name) = file.name.as_deref()
        && !name.eq_ignore_ascii_case(&asset.name)
    {
        return None;
    }
    file.sha256
        .as_deref()
        .map(str::trim)
        .filter(|digest| digest.len() == 64 && digest.chars().all(|ch| ch.is_ascii_hexdigit()))
        .map(|digest| digest.to_ascii_lowercase())
}

/// Contrôle l'empreinte SHA-256 d'une archive téléchargée. Une empreinte
/// absente est un refus : aucune release sans vérification n'est installée.
fn verify_archive_digest(path: &Path, expected: Option<&str>) -> Result<(), String> {
    let expected = expected
        .map(str::trim)
        .filter(|digest| !digest.is_empty())
        .ok_or_else(|| "empreinte SHA-256 absente pour la release RecompLauncher".to_string())?;
    let actual = file_sha256(path)?;
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("somme SHA-256 de la release RecompLauncher invalide".to_string());
    }
    Ok(())
}

fn is_linux_binary(path: &Path, name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    if low.ends_with(".appimage") || low.ends_with(".sh") || low.ends_with(".x86_64") {
        return true;
    }
    let mut header = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok_and(|()| header == [0x7f, b'E', b'L', b'F'])
}

fn executable_candidates(root: &Path) -> Vec<(usize, u64, PathBuf)> {
    const IGNORED: &[&str] = &[
        "unins",
        "uninstall",
        "crash",
        "redist",
        "vc_redist",
        "dxsetup",
        "dotnet",
        "server",
        "dedicated",
        "updater",
        "shader-translator",
    ];
    fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(usize, u64, PathBuf)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name == "__macosx"
                || name.starts_with('.')
                || IGNORED.iter().any(|part| name.contains(part))
            {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if depth < 4 {
                    walk(root, &path, depth + 1, out);
                }
                continue;
            }
            if is_linux_binary(&path, &name) {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                out.push((depth, meta.len(), rel));
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, 0, &mut found);
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    found
}

/// Détecte l'exécutable principal, en préférant le `boot.start` du catalogue.
pub fn detect_executable(root: &Path, preferred: Option<&str>) -> Option<PathBuf> {
    if let Some(preferred) = preferred.map(str::trim).filter(|value| !value.is_empty()) {
        let rel = crate::unpack::safe_relative(Path::new(preferred))?;
        if !rel.as_os_str().is_empty() && root.join(&rel).is_file() {
            return Some(rel);
        }
        let stem = Path::new(preferred)
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_ascii_lowercase());
        if let Some(stem) = stem
            && let Some((_, _, rel)) =
                executable_candidates(root).into_iter().find(|(_, _, rel)| {
                    rel.file_stem()
                        .is_some_and(|name| name.to_string_lossy().to_ascii_lowercase() == stem)
                })
        {
            return Some(rel);
        }
    }
    executable_candidates(root)
        .into_iter()
        .next()
        .map(|(_, _, rel)| rel)
}

/// Télécharge et installe la version Linux d'un portage dans `dest_root`.
pub fn install(app: &RecompApp, dest_root: &Path) -> Result<InstallOutcome, String> {
    let repo = github_repo(app)
        .map(|(owner, repo)| format!("{owner}/{repo}"))
        .ok_or_else(|| "Ce portage n'est pas publié sur GitHub.".to_string())?;
    let assets = fetch_release(app)?;
    let pattern = app.assets.get("linux").map(String::as_str);
    let asset = pick_asset(&assets, pattern).ok_or_else(|| {
        format!("Aucune version Linux trouvée dans la dernière release de {repo}.")
    })?;
    let id = safe_id(&app.id);
    let install_dir = dest_root.join(&id);
    if std::fs::read_dir(&install_dir).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(format!(
            "{} existe déjà et n'est pas vide.",
            install_dir.display()
        ));
    }
    let temp_dir = data_dir().join("recomp-downloads").join(&id);
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir)
        .map_err(|_| "dossier de téléchargement RecompLauncher inaccessible".to_string())?;
    let archive = temp_dir.join(safe_file_name(&asset.name));
    let client = crate::artwork::http();
    let result = (|| -> Result<InstallOutcome, String> {
        download(&client, asset, &archive)?;
        verify_archive_digest(&archive, expected_digest(app, asset).as_deref())?;
        std::fs::create_dir_all(&install_dir)
            .map_err(|_| "dossier d'installation RecompLauncher inaccessible".to_string())?;
        crate::unpack::unpack(&archive, &install_dir)?;
        let relative = detect_executable(&install_dir, app.boot_start.as_deref())
            .ok_or_else(|| "Aucun exécutable Linux trouvé dans la release.".to_string())?;
        let executable = install_dir.join(&relative);
        crate::unpack::make_executable(&executable);
        Ok(InstallOutcome {
            install_dir: install_dir.clone(),
            executable,
        })
    })();
    let _ = std::fs::remove_dir_all(&temp_dir);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&install_dir);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_catalogue_est_compacte_et_les_images_de_repli_sont_utilisees() {
        let text = r#"{"updated":"2026-12-06","apps":[{"id":"zelda64recomp","name":"Zelda 64: Recompiled","game":"Majora's Mask","origin":"n64","repo":"Zelda64Recomp/Zelda64Recomp","version":"1.2.2","project_grid":"grid.jpg","description":"Description","systems":["linux"],"tags":["Mods"],"downloads":42,"stars":7}]}"#;
        let (updated, apps) = parse_catalog(text).unwrap();
        assert_eq!(updated, "2026-12-06");
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].cover.as_deref(), Some("grid.jpg"));
        assert_eq!(apps[0].hero.as_deref(), Some("grid.jpg"));
        assert_eq!(apps[0].blurb, "Description");
        assert_eq!(apps[0].url, "https://recomplauncher.com/game/zelda64recomp");
    }

    #[test]
    fn une_entree_sans_identifiant_est_ignoree() {
        let (_, apps) = parse_catalog(r#"{"apps":[{"name":"Sans id"},{"id":"ok"}]}"#).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].id, "ok");
    }

    #[test]
    fn le_catalogue_garde_les_assets_linux_et_le_boot() {
        let text = r#"{"apps":[{"id":"dusklight","name":"Dusklight","repo":"TwilitRealm/dusklight","assets":{"linux":"Dusklight-*-linux-x86_64.AppImage"},"files":{"linux":{"name":"Dusklight-2.0.3-linux-x86_64.AppImage","sha256":"abc"}},"boot":{"start":"Dusklight"}}]}"#;
        let (_, apps) = parse_catalog(text).unwrap();
        assert_eq!(
            apps[0].assets.get("linux").map(String::as_str),
            Some("Dusklight-*-linux-x86_64.AppImage")
        );
        assert_eq!(apps[0].boot_start.as_deref(), Some("Dusklight"));
        assert_eq!(apps[0].files["linux"].sha256.as_deref(), Some("abc"));
    }

    #[test]
    fn le_motif_glob_choisit_l_asset_linux() {
        let assets = vec![
            ReleaseAsset {
                name: "Game-1.0-windows.zip".into(),
                url: "https://github.com/a/b/releases/download/v1/Game-1.0-windows.zip".into(),
                size: 10,
                sha256: None,
            },
            ReleaseAsset {
                name: "Game-1.0-linux-x86_64.AppImage".into(),
                url: "https://github.com/a/b/releases/download/v1/Game-1.0-linux-x86_64.AppImage"
                    .into(),
                size: 10,
                sha256: None,
            },
        ];
        let picked = pick_asset(&assets, Some("Game-*-linux-x86_64.AppImage")).unwrap();
        assert_eq!(picked.name, "Game-1.0-linux-x86_64.AppImage");
        assert!(glob_matches("Game-*-linux-*.AppImage", &picked.name));
    }

    #[test]
    fn un_asset_windows_n_est_jamais_choisi_sans_motif() {
        let assets = vec![ReleaseAsset {
            name: "Game-1.0-windows.zip".into(),
            url: "https://github.com/a/b/releases/download/v1/Game-1.0-windows.zip".into(),
            size: 10,
            sha256: None,
        }];
        assert!(pick_asset(&assets, None).is_none());
    }

    #[test]
    fn la_release_github_ne_garde_que_les_assets_du_depot() {
        let text = r#"{"assets":[{"name":"Game-linux.AppImage","browser_download_url":"https://github.com/a/b/releases/download/v1/Game-linux.AppImage","size":12,"digest":"sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"},{"name":"evil","browser_download_url":"https://evil.example/x","size":1}]}"#;
        let assets = parse_release_assets(text, "a/b").unwrap();
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].size, 12);
        assert!(assets[0].sha256.is_some());
    }

    #[test]
    #[ignore = "interroge la vraie API GitHub"]
    fn une_release_reelle_est_lue() {
        let mut app = RecompApp {
            repo: "TwilitRealm/dusklight".into(),
            ..RecompApp::default()
        };
        app.assets
            .insert("linux".into(), "Dusklight-*-linux-x86_64.AppImage".into());
        let assets = fetch_release(&app).unwrap();
        let picked = pick_asset(&assets, app.assets.get("linux").map(String::as_str)).unwrap();
        assert!(picked.name.to_ascii_lowercase().contains("linux"));
    }

    #[test]
    fn l_empreinte_sha256_est_obligatoire_et_controlee() {
        let path = std::env::temp_dir().join(format!(
            "quark-recomp-digest-{}-{}",
            std::process::id(),
            now_ts()
        ));
        std::fs::write(&path, b"abc").unwrap();
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_archive_digest(&path, Some(good)).is_ok());
        assert!(verify_archive_digest(&path, Some(&good.to_ascii_uppercase())).is_ok());
        assert!(verify_archive_digest(&path, Some(&"0".repeat(64))).is_err());
        let missing = verify_archive_digest(&path, None).unwrap_err();
        assert!(missing.contains("absente"), "{missing}");

        // Une empreinte mal formée dans la release ne vaut pas empreinte.
        let text = r#"{"assets":[{"name":"Game-linux.AppImage","browser_download_url":"https://github.com/a/b/releases/download/v1/Game-linux.AppImage","size":3,"digest":"sha256:zzzz"}]}"#;
        let assets = parse_release_assets(text, "a/b").unwrap();
        assert!(assets[0].sha256.is_none());
        let app = RecompApp::default();
        assert!(expected_digest(&app, &assets[0]).is_none());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn un_executable_elf_est_detecte() {
        let dir = std::env::temp_dir().join(format!("quark-recomp-exe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Game"), b"\x7fELFrest").unwrap();
        assert_eq!(detect_executable(&dir, None), Some(PathBuf::from("Game")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
