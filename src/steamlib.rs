//! Import local de la bibliothèque Steam installée.
//!
//! Quark lit les fichiers que Steam écrit lui-même : `libraryfolders.vdf`
//! donne les bibliothèques, chaque `appmanifest_*.acf` donne l'AppID, le nom et
//! le dossier d'installation. Aucun compte ni clé Web API n'est utilisé.
//!
//! Le lancement ne passe jamais par l'exécutable trouvé sur le disque : Steam
//! reste seul responsable du jeu, du préfixe et des mises à jour. Quark ouvre
//! donc uniquement `steam://launch/<appid>`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Plafond de taille d'un fichier VDF lu (localconfig, libraryfolders,
/// manifeste) : un fichier local corrompu ou hostile reste borné.
const MAX_VDF_BYTES: usize = 8 * 1024 * 1024;
/// Profondeur maximale d'imbrication des blocs VDF : au-delà, le bloc est
/// ignoré sans récursion (aucun débordement de pile).
const MAX_VDF_DEPTH: usize = 64;
/// Nombre maximal de jetons retenus : un fichier d'accolades ne doit pas
/// créer des millions de chaînes.
const MAX_VDF_TOKENS: usize = 256 * 1024;

/// Un jeu Steam réellement installé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamGame {
    pub app_id: u32,
    pub name: String,
    pub dir: PathBuf,
}

/// Racines Steam connues (paquet, Flatpak, Snap), sans doublon.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = crate::proton::steam_root_candidates()
        .into_iter()
        .filter(|root| root.is_dir())
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

/// Dossiers `steamapps` de toutes les bibliothèques déclarées par Steam.
pub fn libraries() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        let steamapps = root.join("steamapps");
        if steamapps.is_dir() && !dirs.contains(&steamapps) {
            dirs.push(steamapps.clone());
        }
        let vdf = steamapps.join("libraryfolders.vdf");
        if let Ok(text) = std::fs::read_to_string(&vdf) {
            for path in vdf_paths(&text) {
                let candidate = PathBuf::from(path).join("steamapps");
                if candidate.is_dir() && !dirs.contains(&candidate) {
                    dirs.push(candidate);
                }
            }
        }
    }
    dirs
}

/// Chemins listés par `libraryfolders.vdf` (format actuel et ancien).
pub fn vdf_paths(text: &str) -> Vec<String> {
    if text.len() > MAX_VDF_BYTES {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let mut key: Option<String> = None;
    for token in tokens(text) {
        match (&key, token.as_str()) {
            (None, "path") => key = Some("path".to_string()),
            (Some(_), value) => {
                if !value.trim().is_empty() {
                    paths.push(value.to_string());
                }
                key = None;
            }
            _ => {}
        }
    }
    if paths.is_empty() {
        let mut index = tokens(text).into_iter().peekable();
        while let Some(token) = index.next() {
            let numeric_key = token.len() <= 3 && token.chars().all(|c| c.is_ascii_digit());
            if numeric_key
                && let Some(next) = index.peek()
                && next.starts_with('/')
            {
                paths.push(next.clone());
                index.next();
            }
        }
    }
    paths
}

/// Jeux installés, une entrée par manifeste Steam.
///
/// Un manifeste seul ne suffit pas : `StateFlags` doit contenir le bit
/// « fully installed » (4) quand il est présent, et le dossier `common/<nom>`
/// doit exister. Les entrées désinstallées ou cassées sont ignorées.
pub fn installed() -> Result<Vec<SteamGame>, String> {
    installed_in(&libraries())
}

fn installed_in(libraries: &[PathBuf]) -> Result<Vec<SteamGame>, String> {
    if libraries.is_empty() {
        return Err(
            "aucune bibliothèque Steam trouvée (~/.local/share/Steam, Flatpak ou Snap)".to_string(),
        );
    }
    let mut games: Vec<SteamGame> = Vec::new();
    for library in libraries {
        let Ok(entries) = std::fs::read_dir(library) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let filename = entry.file_name().to_string_lossy().to_string();
            if !filename.starts_with("appmanifest_") || !filename.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(manifest) = manifest(&text) else {
                continue;
            };
            if !manifest_installed(library, &manifest) {
                continue;
            }
            let dir = library.join("common").join(&manifest.installdir);
            if games.iter().any(|game| game.app_id == manifest.app_id) {
                continue;
            }
            games.push(SteamGame {
                app_id: manifest.app_id,
                name: manifest.name,
                dir,
            });
        }
    }
    games.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.app_id.cmp(&right.app_id))
    });
    Ok(games)
}

/// Manifeste Steam minimal nécessaire à l'import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamManifest {
    pub app_id: u32,
    pub name: String,
    pub installdir: String,
    pub state_flags: Option<u64>,
}

/// Extrait l'AppID, le nom, le dossier et l'état d'un `appmanifest_*.acf`.
pub fn manifest(text: &str) -> Option<SteamManifest> {
    if text.len() > MAX_VDF_BYTES {
        return None;
    }
    let values = key_values(text);
    let app_id = values.get("appid")?.trim().parse::<u32>().ok()?;
    let name = values.get("name")?.trim().to_string();
    let installdir = values.get("installdir")?.trim().to_string();
    if app_id == 0 || name.is_empty() || installdir.is_empty() {
        return None;
    }
    Some(SteamManifest {
        app_id,
        name,
        installdir,
        state_flags: values
            .get("stateflags")
            .and_then(|value| value.trim().parse::<u64>().ok()),
    })
}

/// Les runtimes Proton, les couches Linux et les outils Steam ont aussi un
/// manifeste installé : ils ne doivent jamais apparaître comme des jeux.
pub fn is_game_manifest(name: &str, app_id: u32) -> bool {
    const TOOLS: [u32; 9] = [
        228_980, 1_070_560, 1_391_110, 1_623_350, 1_493_710, 1_887_720, 2_180_100, 2_348_590,
        2_805_730,
    ];
    if TOOLS.contains(&app_id) {
        return false;
    }
    let lower = name.trim().to_lowercase();
    let proton_tool = lower == "proton experimental"
        || lower == "proton hotfix"
        || (lower.starts_with("proton ")
            && lower[7..]
                .chars()
                .next()
                .is_some_and(|value| value.is_ascii_digit()))
        || (lower.contains("proton") && lower.contains("runtime"));
    !(proton_tool
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("steamvr")
        || lower.starts_with("steam controller")
        || lower.contains("steamworks common redistributables")
        || lower.contains("anticheat runtime")
        || lower.contains("anti-cheat runtime"))
}

/// Un `installdir` vient d'un fichier éditable : il doit rester un seul
/// composant sous `steamapps/common`.
pub fn safe_install_dir(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !Path::new(value).is_absolute()
}

/// Vrai si le manifeste décrit un jeu réellement installé dans `library` :
/// état « fully installed » (bit 4), jeu et non outil, dossier
/// `common/<installdir>` encore présent.
fn manifest_installed(library: &Path, manifest: &SteamManifest) -> bool {
    !manifest.state_flags.is_some_and(|flags| flags & 4 == 0)
        && is_game_manifest(&manifest.name, manifest.app_id)
        && safe_install_dir(&manifest.installdir)
        && library.join("common").join(&manifest.installdir).is_dir()
}

/// Chemin du manifeste Steam d'un jeu installé, s'il existe encore.
///
/// Sert au contrôle avant lancement : un jeu retiré par Steam ne doit pas
/// laisser Quark ouvrir un `steam://launch` qui échoue silencieusement. Un
/// manifeste périmé (état sans le bit 4) ou dont le dossier a disparu est
/// ignoré, comme à l'import.
pub fn manifest_path(app_id: u32) -> Option<PathBuf> {
    if app_id == 0 {
        return None;
    }
    for library in libraries() {
        let path = library.join(format!("appmanifest_{app_id}.acf"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(manifest) = manifest(&text) else {
            continue;
        };
        if manifest.app_id == app_id && manifest_installed(&library, &manifest) {
            return Some(path);
        }
    }
    None
}

/// Dossier `steamapps/compatdata/<appid>` d'un jeu installé. C'est là que
/// Proton range le préfixe du jeu ; Ludusavi en a besoin pour trouver les
/// sauvegardes sans compte Steam.
pub fn compatdata_dir(game_dir: &Path, app_id: u32) -> Option<PathBuf> {
    let steamapps = game_dir.parent()?.parent()?;
    if !steamapps
        .file_name()
        .is_some_and(|name| name == "steamapps")
    {
        return None;
    }
    Some(steamapps.join("compatdata").join(app_id.to_string()))
}

/// Temps de jeu Steam d'un jeu, lu dans le `localconfig.vdf` du compte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamPlaytime {
    /// Total en secondes (Steam stocke des minutes).
    pub playtime_secs: u64,
    /// Dernier lancement, horodatage UNIX.
    pub last_played: Option<i64>,
}

/// Temps de jeu de tous les comptes Steam locaux, par AppID.
///
/// Steam écrit le total dans `userdata/<compte>/config/localconfig.vdf`, sans
/// compte en ligne ni clé Web API. Plusieurs comptes peuvent exister : la plus
/// grande valeur gagne.
pub fn playtimes() -> HashMap<u32, SteamPlaytime> {
    let mut merged: HashMap<u32, SteamPlaytime> = HashMap::new();
    for root in steam_roots() {
        let Ok(accounts) = std::fs::read_dir(root.join("userdata")) else {
            continue;
        };
        for account in accounts.flatten() {
            let path = account.path().join("config/localconfig.vdf");
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (app_id, stats) in parse_playtimes(&text) {
                let entry = merged.entry(app_id).or_insert(SteamPlaytime {
                    playtime_secs: 0,
                    last_played: None,
                });
                entry.playtime_secs = entry.playtime_secs.max(stats.playtime_secs);
                if let Some(last) = stats.last_played {
                    entry.last_played =
                        Some(entry.last_played.map_or(last, |current| current.max(last)));
                }
            }
        }
    }
    merged
}

/// Recopie les statistiques Steam d'un jeu sans jamais réduire une valeur
/// existante : un temps Steam plus complet remplace un zéro, et la date la
/// plus récente gagne. Retourne vrai quand le jeu a changé.
pub fn apply_playtime(game: &mut crate::config::Game, stats: &SteamPlaytime) -> bool {
    let mut changed = false;
    if stats.playtime_secs > game.playtime_secs {
        game.playtime_secs = stats.playtime_secs;
        changed = true;
    }
    if let Some(last) = stats.last_played
        && game.last_played.is_none_or(|current| last > current)
    {
        game.last_played = Some(last);
        changed = true;
    }
    changed
}

/// Recopie les temps de jeu Steam dans la bibliothèque Quark.
///
/// La plus grande valeur gagne : un temps déjà suivi par Quark n'est jamais
/// réduit, et un temps Steam plus complet remplace un zéro. Retourne vrai
/// quand au moins un jeu a changé.
pub fn apply_playtimes(
    library: &mut crate::config::Library,
    playtimes: &HashMap<u32, SteamPlaytime>,
) -> bool {
    let mut changed = false;
    for game in &mut library.games {
        let Some(app_id) = game.steam_app_id else {
            continue;
        };
        let Some(stats) = playtimes.get(&app_id) else {
            continue;
        };
        if apply_playtime(game, stats) {
            changed = true;
        }
    }
    changed
}

/// Lit les temps de jeu locaux et les applique à la bibliothèque.
pub fn sync_playtime(library: &mut crate::config::Library) -> bool {
    let playtimes = playtimes();
    if playtimes.is_empty() {
        return false;
    }
    apply_playtimes(library, &playtimes)
}

/// Entrée VDF : valeur simple ou bloc imbriqué.
#[derive(Debug, PartialEq, Eq)]
enum VdfEntry {
    Value(String),
    Block(Vec<(String, VdfEntry)>),
}

/// Saute un bloc `{ … }` sans récursion (imbrication au-delà du plafond).
fn skip_block(tokens: &[String], index: &mut usize) {
    let mut level = 1usize;
    while *index < tokens.len() && level > 0 {
        match tokens[*index].as_str() {
            "{" => level += 1,
            "}" => level -= 1,
            _ => {}
        }
        *index += 1;
    }
}

fn parse_entries(tokens: &[String], index: &mut usize, nested: bool) -> Vec<(String, VdfEntry)> {
    parse_entries_at(tokens, index, nested, 0)
}

fn parse_entries_at(
    tokens: &[String],
    index: &mut usize,
    nested: bool,
    depth: usize,
) -> Vec<(String, VdfEntry)> {
    let mut entries = Vec::new();
    while *index < tokens.len() {
        if tokens[*index] == "}" {
            *index += 1;
            if nested {
                break;
            }
            continue;
        }
        let key = tokens[*index].clone();
        *index += 1;
        let Some(token) = tokens.get(*index) else {
            break;
        };
        if token == "{" {
            *index += 1;
            if depth >= MAX_VDF_DEPTH {
                // Bloc trop profond : son contenu est ignoré sans récursion,
                // la lecture reprend après l'accolade fermante.
                skip_block(tokens, index);
                continue;
            }
            entries.push((
                key,
                VdfEntry::Block(parse_entries_at(tokens, index, true, depth + 1)),
            ));
        } else if token == "}" {
            *index += 1;
            entries.push((key, VdfEntry::Value(String::new())));
        } else {
            entries.push((key, VdfEntry::Value(token.clone())));
            *index += 1;
        }
    }
    entries
}

fn block<'a>(entries: &'a [(String, VdfEntry)], name: &str) -> Option<&'a [(String, VdfEntry)]> {
    entries
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, entry)| match entry {
            VdfEntry::Block(fields) => Some(fields.as_slice()),
            VdfEntry::Value(_) => None,
        })
}

fn value_of<'a>(entries: &'a [(String, VdfEntry)], name: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .and_then(|(_, entry)| match entry {
            VdfEntry::Value(value) => Some(value.as_str()),
            VdfEntry::Block(_) => None,
        })
}

fn parse_minutes(value: &str) -> Option<u64> {
    value.trim().parse::<u64>().ok().or_else(|| {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|minutes| minutes.is_finite() && *minutes >= 0.0)
            .map(|minutes| minutes as u64)
    })
}

/// Extrait les temps de jeu d'un `localconfig.vdf`.
///
/// Seuls les blocs `Software → Valve → Steam → apps` sont lus. Une entrée
/// sans `Playtime` ni `LastPlayed` exploitable est ignorée.
pub fn parse_playtimes(text: &str) -> HashMap<u32, SteamPlaytime> {
    if text.len() > MAX_VDF_BYTES {
        return HashMap::new();
    }
    let tokens = all_tokens(text);
    let mut index = 0;
    let root = parse_entries(&tokens, &mut index, false);
    let mut out = HashMap::new();
    let Some(store) = block(&root, "UserLocalConfigStore") else {
        return out;
    };
    let Some(software) = block(store, "Software") else {
        return out;
    };
    let Some(valve) = block(software, "Valve") else {
        return out;
    };
    let Some(steam) = block(valve, "Steam") else {
        return out;
    };
    let Some(apps) = block(steam, "apps") else {
        return out;
    };
    for (key, entry) in apps {
        let Ok(app_id) = key.parse::<u32>() else {
            continue;
        };
        if app_id == 0 {
            continue;
        }
        let VdfEntry::Block(fields) = entry else {
            continue;
        };
        let minutes = value_of(fields, "Playtime")
            .and_then(parse_minutes)
            .unwrap_or(0);
        let last_played = value_of(fields, "LastPlayed")
            .and_then(|value| value.trim().parse::<i64>().ok())
            .filter(|timestamp| *timestamp > 0);
        if minutes == 0 && last_played.is_none() {
            continue;
        }
        out.insert(
            app_id,
            SteamPlaytime {
                playtime_secs: minutes.saturating_mul(60),
                last_played,
            },
        );
    }
    out
}

/// Vrai quand un processus du jeu tourne encore.
///
/// Steam écrit `SteamAppId` et `SteamGameId` dans l'environnement du jeu, y
/// compris pour les processus Windows lancés par Proton. Lire `/proc` évite
/// d'attacher Quark au processus de Steam ou de deviner le nom de l'exécutable.
pub fn app_running(app_id: u32) -> bool {
    !app_pids(app_id).is_empty()
}

/// Envoie `SIGTERM` aux processus du jeu. Retourne le nombre de processus
/// effectivement visés. Steam reste le propriétaire du jeu : Quark ne touche ni
/// au client Steam ni aux autres jeux. Juste avant chaque signal, l'identité
/// (PID + heure de démarrage) et l'environnement `SteamAppId`/`SteamGameId`
/// sont relus : un PID réutilisé entre le balayage et le signal n'est jamais
/// tué.
pub fn stop_app(app_id: u32) -> Result<usize, String> {
    if app_id == 0 {
        return Err("AppID Steam invalide.".to_string());
    }
    let mut killed = 0usize;
    #[cfg(unix)]
    for (pid, start) in app_processes(app_id) {
        if app_process_matches(pid, start, app_id) {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            killed += 1;
        }
    }
    #[cfg(not(unix))]
    let _ = app_processes(app_id);
    if killed == 0 {
        return Err("Le jeu Steam n'est pas en cours.".to_string());
    }
    Ok(killed)
}

/// Dernier recours quand le jeu ignore `SIGTERM`.
pub fn kill_app(app_id: u32) {
    if app_id == 0 {
        return;
    }
    #[cfg(unix)]
    for (pid, start) in app_processes(app_id) {
        if app_process_matches(pid, start, app_id) {
            unsafe {
                libc::kill(pid, libc::SIGKILL);
            }
        }
    }
}

/// PID des processus qui portent l'identifiant du jeu dans leur environnement.
fn app_pids(app_id: u32) -> Vec<i32> {
    app_processes(app_id)
        .into_iter()
        .map(|(pid, _)| pid)
        .collect()
}

/// Processus du jeu avec leur heure de démarrage, lue au moment du balayage :
/// elle sert d'identité pour la revérification juste avant tout signal.
fn app_processes(app_id: u32) -> Vec<(i32, u64)> {
    if app_id == 0 {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let own = std::process::id() as i32;
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
        else {
            continue;
        };
        if pid <= 1 || pid == own {
            continue;
        }
        let Some(info) = crate::process::proc_info(pid) else {
            continue;
        };
        // Un zombie est déjà terminé ; son environnement reste sinon visible
        // jusqu'à ce que son parent le récolte.
        if info.state == 'Z' {
            continue;
        }
        let Ok(environ) = std::fs::read(entry.path().join("environ")) else {
            continue;
        };
        if environ_has_app_id(&environ, app_id) {
            pids.push((pid, info.start_time));
        }
    }
    pids
}

/// Vérification indépendante juste avant un signal : même PID, même heure de
/// démarrage et environnement du jeu toujours présent. Un PID réutilisé ou un
/// processus étranger ne correspond pas.
fn app_process_matches(pid: i32, start: u64, app_id: u32) -> bool {
    if app_id == 0 || pid <= 1 || pid == std::process::id() as i32 {
        return false;
    }
    if !crate::process::identity_matches(pid, Some(start)) {
        return false;
    }
    let Ok(environ) = std::fs::read(format!("/proc/{pid}/environ")) else {
        return false;
    };
    environ_has_app_id(&environ, app_id)
}

/// Vrai si l'environnement contient exactement `SteamAppId=<id>` ou
/// `SteamGameId=<id>`. Les variables voisines (`SteamAppId=1234` pour 123) ne
/// doivent pas correspondre.
pub fn environ_has_app_id(environ: &[u8], app_id: u32) -> bool {
    let app = format!("SteamAppId={app_id}");
    let game = format!("SteamGameId={app_id}");
    environ
        .split(|byte| *byte == 0)
        .any(|entry| entry == app.as_bytes() || entry == game.as_bytes())
}

/// Ouvre le jeu par le protocole officiel Steam, sans lancer l'exécutable.
pub fn launch(app_id: u32) -> Result<(), String> {
    if app_id == 0 {
        return Err("AppID Steam invalide.".to_string());
    }
    let uri = format!("steam://launch/{app_id}");
    let candidates: [(&str, &[&str]); 3] = [("xdg-open", &[]), ("gio", &["open"]), ("steam", &[])];
    let mut last_error = String::new();
    for (program, args) in candidates {
        let mut command = std::process::Command::new(program);
        command.args(args).arg(&uri);
        match crate::process::run_with_timeout(
            &mut command,
            std::time::Duration::from_secs(15),
            4096,
        ) {
            Ok(output)
                if !output.timed_out && output.status.is_some_and(|status| status.success()) =>
            {
                return Ok(());
            }
            Ok(output) if output.timed_out => {
                last_error = format!("{program} : délai dépassé");
            }
            Ok(output) => {
                let code = output.status.and_then(|status| status.code()).unwrap_or(-1);
                last_error = format!("{program} : code {code}");
            }
            Err(error) => last_error = format!("{program} : {error}"),
        }
    }
    Err(format!(
        "impossible d'ouvrir Steam pour lancer le jeu ({last_error})"
    ))
}

/// Couples clé/valeur d'un VDF/ACF, blocs ignorés.
fn key_values(text: &str) -> HashMap<String, String> {
    let tokens = all_tokens(text);
    let mut map = HashMap::new();
    let mut index = 0;
    while index < tokens.len() {
        let key = &tokens[index];
        if key == "{" || key == "}" {
            index += 1;
            continue;
        }
        match tokens.get(index + 1).map(String::as_str) {
            Some("{") => index += 2,
            Some("}") | None => index += 1,
            Some(value) => {
                map.insert(key.to_lowercase(), value.to_string());
                index += 2;
            }
        }
    }
    map
}

/// Chaînes entre guillemets et accolades, dans l'ordre du fichier.
///
/// Les valeurs Steam peuvent contenir des séquences échappées :
/// `LaunchOptions` vaut par exemple `"MANGOHUD=1" %command%` dans le fichier
/// (`\"MANGOHUD=1\" %command%`). Sans les décoder, le jeton suivant serait lu
/// comme une nouvelle clé et tout le bloc `apps` serait perdu.
fn all_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if out.len() >= MAX_VDF_TOKENS {
            break;
        }
        match character {
            '{' => out.push("{".to_string()),
            '}' => out.push("}".to_string()),
            '"' => {
                let mut value = String::new();
                let mut closed = false;
                let mut escaped = false;
                for next in chars.by_ref() {
                    if escaped {
                        value.push(match next {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                        escaped = false;
                    } else if next == '\\' {
                        escaped = true;
                    } else if next == '"' {
                        closed = true;
                        break;
                    } else {
                        value.push(next);
                    }
                }
                if closed {
                    out.push(value);
                }
            }
            _ => {}
        }
    }
    out
}

/// Chaînes entre guillemets uniquement.
fn tokens(text: &str) -> Vec<String> {
    all_tokens(text)
        .into_iter()
        .filter(|token| token != "{" && token != "}")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_manifeste_installe() {
        let text = r#"
"AppState"
{
    "appid"     "292030"
    "name"      "The Witcher 3: Wild Hunt"
    "installdir"    "The Witcher 3"
    "StateFlags"    "4"
}
"#;
        let manifest = manifest(text).expect("manifeste");
        assert_eq!(manifest.app_id, 292_030);
        assert_eq!(manifest.name, "The Witcher 3: Wild Hunt");
        assert_eq!(manifest.installdir, "The Witcher 3");
        assert_eq!(manifest.state_flags, Some(4));
    }

    #[test]
    fn un_manifeste_desinstalle_est_ignore_par_son_etat() {
        let text = r#"
"AppState"
{
    "appid" "10"
    "name" "Ancien jeu"
    "installdir" "Ancien jeu"
    "StateFlags" "2"
}
"#;
        let manifest = manifest(text).expect("manifeste");
        assert!(manifest.state_flags.is_some_and(|flags| flags & 4 == 0));
    }

    #[test]
    fn lit_les_bibliotheques_actuelles_et_anciennes() {
        let vdf = r#"
"libraryfolders"
{
    "0" { "path" "/home/matheo/.local/share/Steam" "apps" { "292030" "12345" } }
    "1" { "path" "/mnt/jeux/SteamLibrary" }
}
"#;
        assert_eq!(
            vdf_paths(vdf),
            ["/home/matheo/.local/share/Steam", "/mnt/jeux/SteamLibrary"]
        );
        let old = r#"{ "libraryfolders" { "1" "/mnt/a/Steam" "2" "/mnt/b/Steam" } }"#;
        assert_eq!(vdf_paths(old), ["/mnt/a/Steam", "/mnt/b/Steam"]);
    }

    #[test]
    fn les_runtimes_et_outils_steam_ne_sont_pas_importes() {
        assert!(!is_game_manifest("Proton 9.0", 2_805_730));
        assert!(!is_game_manifest("Proton Experimental", 1_493_710));
        assert!(!is_game_manifest("Proton EasyAntiCheat Runtime", 1_823_000));
        assert!(!is_game_manifest(
            "Steam Linux Runtime 3.0 (sniper)",
            1_623_350
        ));
        assert!(!is_game_manifest(
            "Steamworks Common Redistributables",
            228_980
        ));
        assert!(is_game_manifest("The Witcher 3: Wild Hunt", 292_030));
        assert!(is_game_manifest("Proton Bus Simulator", 3_000_000));
    }

    #[test]
    fn le_scan_ne_garde_que_les_jeux_installes() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("quark-steam-scan-{}-{nonce}", std::process::id()));
        let library = root.join("steamapps");
        std::fs::create_dir_all(library.join("common/Portal 2")).unwrap();
        std::fs::create_dir_all(library.join("common/Proton 9.0")).unwrap();
        let write = |app_id: u32, name: &str, dir: &str, flags: u64| {
            std::fs::write(
                library.join(format!("appmanifest_{app_id}.acf")),
                format!(
                    "\"AppState\" {{ \"appid\" \"{app_id}\" \"name\" \"{name}\" \"installdir\" \"{dir}\" \"StateFlags\" \"{flags}\" }}"
                ),
            )
            .unwrap();
        };
        write(620, "Portal 2", "Portal 2", 4);
        write(400, "Jeu en pause", "Portal 2", 2);
        write(500, "Dossier absent", "Absent", 4);
        write(2_805_730, "Proton 9.0", "Proton 9.0", 4);

        let games = installed_in(&[library]).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].app_id, 620);
        assert_eq!(games[0].name, "Portal 2");
        assert!(games[0].dir.ends_with("common/Portal 2"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_manifeste_perime_ou_sans_dossier_n_est_pas_installe() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "quark-steam-manifest-{}-{nonce}",
            std::process::id()
        ));
        let library = root.join("steamapps");
        std::fs::create_dir_all(library.join("common/Portal 2")).unwrap();
        let current = SteamManifest {
            app_id: 620,
            name: "Portal 2".to_string(),
            installdir: "Portal 2".to_string(),
            state_flags: Some(4),
        };
        assert!(manifest_installed(&library, &current));
        let paused = SteamManifest {
            state_flags: Some(2),
            ..current.clone()
        };
        assert!(!manifest_installed(&library, &paused));
        let moved = SteamManifest {
            app_id: 621,
            installdir: "Absent".to_string(),
            ..current.clone()
        };
        assert!(!manifest_installed(&library, &moved));
        let tool = SteamManifest {
            app_id: 2_805_730,
            name: "Proton 9.0".to_string(),
            ..current
        };
        assert!(!manifest_installed(&library, &tool));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn l_environnement_reconnait_l_app_id_exact() {
        let env = b"PATH=/usr/bin\0SteamAppId=620\0SteamGameId=620\0";
        assert!(environ_has_app_id(env, 620));
        assert!(!environ_has_app_id(env, 62));
        assert!(!environ_has_app_id(env, 6200));
        assert!(!environ_has_app_id(b"SteamAppId=6200\0", 620));
        assert!(!environ_has_app_id(b"", 620));
    }

    #[test]
    fn le_temps_de_jeu_est_lu_dans_localconfig() {
        let text = r#"
"UserLocalConfigStore"
{
    "Software"
    {
        "Valve"
        {
            "Steam"
            {
                "apps"
                {
                    "620"
                    {
                        "LastPlayed" "1796325574"
                        "Playtime" "1234"
                        "playtime2wks" "90"
                    }
                    "400"
                    {
                        "Playtime" "0"
                    }
                    "730"
                    {
                        "LastPlayed" "1700000000"
                    }
                    "not-an-app"
                    {
                        "Playtime" "99"
                    }
                }
            }
        }
    }
}
"#;
        let times = parse_playtimes(text);
        assert_eq!(times.len(), 2);
        assert_eq!(times[&620].playtime_secs, 1234 * 60);
        assert_eq!(times[&620].last_played, Some(1_796_325_574));
        assert_eq!(times[&730].playtime_secs, 0);
        assert_eq!(times[&730].last_played, Some(1_700_000_000));
        assert!(!times.contains_key(&400));
        assert!(!times.contains_key(&0));
    }

    #[test]
    fn les_valeurs_echappees_ne_cassent_pas_le_temps_de_jeu() {
        // `LaunchOptions` contient des guillemets échappés dans un vrai
        // localconfig.vdf : le découpage doit les garder dans la valeur.
        let text = r#"
"UserLocalConfigStore"
{
    "Software"
    {
        "Valve"
        {
            "Steam"
            {
                "apps"
                {
                    "620"
                    {
                        "LaunchOptions" "\"MANGOHUD=1\" %command%"
                        "Playtime" "12"
                    }
                    "730"
                    {
                        "LaunchOptions" "C:\\Jeux\\cs2.exe"
                        "Playtime" "7"
                    }
                }
            }
        }
    }
}
"#;
        let times = parse_playtimes(text);
        assert_eq!(times.len(), 2);
        assert_eq!(times[&620].playtime_secs, 12 * 60);
        assert_eq!(times[&730].playtime_secs, 7 * 60);
    }

    #[test]
    fn les_temps_steam_ne_reduisent_jamais_le_temps_quark() {
        use crate::config::{Game, Library};
        let mut library = Library::default();
        let mut steam = Game::new("Portal 2", "");
        steam.steam_app_id = Some(620);
        steam.playtime_secs = 7_200;
        steam.last_played = Some(1_700_000_000);
        let mut local = Game::new("Jeu local", "/bin/sleep");
        local.playtime_secs = 60;
        library.games = vec![steam, local];
        let times = HashMap::from([(
            620,
            SteamPlaytime {
                playtime_secs: 3_600,
                last_played: Some(1_600_000_000),
            },
        )]);
        assert!(!apply_playtimes(&mut library, &times));
        assert_eq!(library.games[0].playtime_secs, 7_200);
        assert_eq!(library.games[0].last_played, Some(1_700_000_000));
        let times = HashMap::from([(
            620,
            SteamPlaytime {
                playtime_secs: 360_000,
                last_played: Some(1_800_000_000),
            },
        )]);
        assert!(apply_playtimes(&mut library, &times));
        assert_eq!(library.games[0].playtime_secs, 360_000);
        assert_eq!(library.games[0].last_played, Some(1_800_000_000));
        assert_eq!(library.games[1].playtime_secs, 60);
    }

    #[test]
    fn le_prefixe_compatdata_est_deduit_du_dossier_du_jeu() {
        let dir = Path::new("/mnt/jeux/SteamLibrary/steamapps/common/Portal 2");
        assert_eq!(
            compatdata_dir(dir, 620),
            Some(PathBuf::from(
                "/mnt/jeux/SteamLibrary/steamapps/compatdata/620"
            ))
        );
        assert_eq!(compatdata_dir(Path::new("/tmp/Portal 2"), 620), None);
    }

    #[test]
    fn un_dossier_installdir_ne_peut_pas_sortir_de_common() {
        assert!(safe_install_dir("Portal 2"));
        assert!(!safe_install_dir("../Documents"));
        assert!(!safe_install_dir("a/b"));
        assert!(!safe_install_dir("a\\b"));
        assert!(!safe_install_dir(".."));
        assert!(!safe_install_dir(""));
    }

    #[test]
    fn un_vdf_trop_profond_est_borne_sans_debordement_de_pile() {
        // 5000 blocs imbriqués : la récursion s'arrête au plafond et le bloc
        // est sauté sans lecture du reste.
        let mut deep = String::from("\"UserLocalConfigStore\" {\n");
        for index in 0..5000 {
            deep.push_str(&format!("\"k{index}\" {{\n"));
        }
        deep.push_str("\"x\" \"1\"\n");
        for _ in 0..5000 {
            deep.push_str("}\n");
        }
        deep.push_str("}\n");
        let _ = parse_playtimes(&deep);
        let _ = manifest(&deep);
        let _ = vdf_paths(&deep);

        // Bloc profond placé dans `apps` : la lecture reprend après le bloc et
        // les champs suivants du jeu restent visibles.
        let mut mixed = String::from(
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"620\" {\n\"Deep\" {\n",
        );
        for index in 0..300 {
            mixed.push_str(&format!("\"d{index}\" {{\n"));
        }
        mixed.push_str(&format!("\"n\" \"0\"\n{}", "}\n".repeat(300)));
        mixed.push_str("}\n\"Playtime\" \"5\"\n}}\n}}}}\n");
        let times = parse_playtimes(&mixed);
        assert_eq!(times.get(&620).map(|stats| stats.playtime_secs), Some(300));
    }

    #[test]
    fn un_vdf_trop_gros_ou_trop_bavard_est_refuse() {
        let big = "a".repeat(MAX_VDF_BYTES + 1);
        assert!(parse_playtimes(&big).is_empty());
        assert!(manifest(&big).is_none());
        assert!(vdf_paths(&big).is_empty());
        let braces = "{".repeat(MAX_VDF_TOKENS + 1000);
        let tokens = all_tokens(&braces);
        assert!(tokens.len() <= MAX_VDF_TOKENS, "{} jetons", tokens.len());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn l_arret_steam_reverifie_l_identite_et_l_environnement_avant_le_signal() {
        use std::process::{Command, Stdio};
        let app_id = 2_999_991;
        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .env("SteamAppId", app_id.to_string())
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let start = crate::process::start_time(pid).expect("heure de démarrage lisible");
        assert!(app_pids(app_id).contains(&pid));
        assert!(app_process_matches(pid, start, app_id));
        // PID réutilisé (autre heure de démarrage) : refusé.
        assert!(!app_process_matches(pid, start.wrapping_add(1), app_id));
        // Le même PID avec un autre jeu dans l'environnement : refusé.
        assert!(!app_process_matches(pid, start, app_id + 1));
        // L'appel réel vise le processus vérifié.
        assert_eq!(stop_app(app_id).unwrap(), 1);
        let _ = child.wait();
        assert!(!app_process_matches(pid, start, app_id));
        // Un identifiant nul ne trouve jamais personne.
        assert!(stop_app(0).is_err());
        assert!(app_pids(0).is_empty());
    }
}
