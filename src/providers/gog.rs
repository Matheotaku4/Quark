//! Adaptateur GOG limité aux commandes réellement exposées par gogdl 1.4.0.
//!
//! gogdl n'expose pas de commande CLI de découverte/liste de bibliothèque :
//! l'adaptateur ne déduit donc jamais une bibliothèque possédée de `info`.

use super::model::{CapabilityState, InstallState, Provider, ProviderGame, ProviderGameKey};
use super::runner::{CommandOutput, InstallProgress, ProviderCommand};
use super::tools::ManagedToolId;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Page d'autorisation GOG utilisée par gogdl (client public de GOG Galaxy).
/// Après la connexion, l'adresse de retour contient `?code=…`.
pub const LOGIN_URL: &str = "https://auth.gog.com/auth?client_id=46899977096215655\
&redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient\
&response_type=code&layout=galaxy";

/// Fichier de jetons gogdl, séparé de `credentials.json`.
pub fn auth_config_path() -> PathBuf {
    crate::config::data_dir().join("gogdl-auth.json")
}

/// Déconnexion GOG : retire le fichier de session partagé avec gogdl pour
/// qu'aucune requête ultérieure ne réutilise les anciens jetons. Un fichier
/// déjà absent n'est pas une erreur.
pub fn forget_auth() -> Result<(), String> {
    match std::fs::remove_file(auth_config_path()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("impossible de supprimer la session GOG enregistrée".to_string()),
    }
}

const CONTENT_SYSTEM_URL: &str = "https://content-system.gog.com";

/// Vrai quand gogdl trouve un build Windows pour ce produit. Un pack Amazon
/// Prime n'en publie aucun : lancer gogdl dans ce cas ne télécharge rien et
/// finit par l'erreur « Game doesn't support content system api ».
pub fn has_windows_content_builds(product_id: &str) -> Result<bool, String> {
    if product_id.is_empty()
        || !product_id
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return Err("identifiant GOG invalide".to_string());
    }
    let response = crate::artwork::http()?
        .get(format!(
            "{CONTENT_SYSTEM_URL}/products/{product_id}/os/windows/builds"
        ))
        .query(&[("generation", "2")])
        .send()
        .map_err(|_| "GOG injoignable pendant la vérification du téléchargement".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "GOG a répondu {} pendant la vérification du téléchargement",
            response.status().as_u16()
        ));
    }
    let body = crate::net::text(response, crate::net::MAX_JSON, "builds GOG")
        .map_err(|_| "réponse GOG illisible".to_string())?;
    Ok(parse_windows_build_count(&body)? > 0)
}

fn parse_windows_build_count(body: &str) -> Result<u64, String> {
    let root: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "réponse GOG illisible".to_string())?;
    Ok(root
        .get("total_count")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0))
}

/// gogdl garde un manifeste par jeu sous `heroic_gogdl/manifests`. S'il pointe
/// vers une installation qui n'existe plus, gogdl répond « Nothing to do » et
/// sort en 0 sans rien télécharger. Heroic supprime ce manifeste avant une
/// nouvelle installation ; Quark fait de même.
pub fn gogdl_config_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("GOGDL_CONFIG_PATH").map(PathBuf::from) {
        return path;
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| crate::config::home_dir().join(".config"))
}

fn gogdl_manifest_path_in(config_dir: &Path, product_id: &str) -> PathBuf {
    config_dir
        .join("heroic_gogdl")
        .join("manifests")
        .join(product_id)
}

/// Un manifeste gogdl ne doit être supprimé que si l'installation est neuve
/// ou si le dossier enregistré n'existe plus. Sinon, l'ancien gogdl perd la
/// base de son patch et retélécharge tout le jeu.
pub fn should_clear_install_manifest(update: bool, install_path: Option<&Path>) -> bool {
    !update || !install_path.is_some_and(Path::is_dir)
}

fn clear_gogdl_manifest_in(config_dir: &Path, product_id: &str) -> Result<(), String> {
    if product_id.is_empty()
        || !product_id
            .chars()
            .all(|character| character.is_ascii_digit())
    {
        return Err("identifiant GOG invalide".to_string());
    }
    let path = gogdl_manifest_path_in(config_dir, product_id);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => {
            Err("impossible de réinitialiser le manifeste de téléchargement gogdl".to_string())
        }
    }
}

/// Normalise un nom de dossier publié par GOG sans changer son sens.
///
/// gogdl accepte les séparateurs Windows, les niveaux multiples et les
/// composants vides (`Pack//Jeu`) ou `.` (`./Jeu`). Quark doit lire le même
/// chemin, sinon un indice valide est traité comme absent et l'installation
/// échoue alors que le dossier existe. Les composants qui remontent (`..`),
/// les chemins absolus, les préfixes de lecteur et le NUL restent refusés.
fn normalized_hint(folder_hint: &str) -> Option<String> {
    let normalized = folder_hint.trim().replace('\\', "/");
    if normalized.is_empty() || normalized.contains('\0') || normalized.starts_with('/') {
        return None;
    }
    if normalized.len() >= 2
        && normalized.as_bytes()[0].is_ascii_alphabetic()
        && normalized.as_bytes()[1] == b':'
    {
        return None;
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Chemin sûr sous la destination pour un `folder_name` publié par GOG.
fn hint_path(destination: &Path, folder_hint: &str) -> Option<PathBuf> {
    normalized_hint(folder_hint).map(|relative| destination.join(relative))
}

/// Cherche une installation GOG déjà présente dans la destination choisie.
///
/// Le manifeste `goggame-<id>.info` est la preuve que le dossier appartient
/// bien à ce produit. Sans cette vérification, Quark relançait gogdl sur un jeu
/// déjà installé, supprimait son manifeste de reprise et exigeait de nouveau
/// toute la taille du téléchargement — ce qui échoue sur un disque presque
/// plein alors que les fichiers du jeu sont déjà là.
pub fn existing_install_path(
    destination: &Path,
    folder_hint: &str,
    product_id: &str,
) -> Option<PathBuf> {
    let mut candidates = vec![destination.to_path_buf()];
    if let Some(hint) = hint_path(destination, folder_hint) {
        candidates.push(hint);
    }
    if let Ok(entries) = std::fs::read_dir(destination) {
        candidates.extend(
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir()),
        );
    }
    if let Some(path) = find_manifest_dir(destination, product_id, 3) {
        candidates.push(path);
    }
    let mut seen = std::collections::HashSet::new();
    candidates.into_iter().find(|candidate| {
        candidate.is_dir()
            && seen.insert(candidate.clone())
            && is_complete_gog_install(candidate, product_id)
    })
}

/// Vrai seulement si ce dossier est une installation GOG complète et
/// vérifiable. Toute décision qui marque un jeu « installé » (adoption avant
/// gogdl, reprise après un arrêt, synchronisation de bibliothèque, sonde
/// périodique) passe par cette fonction : un dossier partiel ne peut donc
/// jamais être présenté comme jouable.
pub fn is_complete_install(dir: &Path, product_id: &str) -> bool {
    is_complete_gog_install(dir, product_id)
}

/// Un dossier n'est adopté que si son manifeste est complet, que les
/// exécutables obligatoires qu'il déclare existent et qu'aucune reprise
/// gogdl/Galaxy n'est en cours. Un simple `goggame-<id>.info` peut en effet
/// être écrit avant la fin du téléchargement, et un installeur `setup.exe` ne
/// prouve pas que le jeu est là. Le manifeste GOG désigne la tâche primaire
/// lancée par le client ; les tâches de catégorie `game` (y compris cachées
/// derrière un lanceur) complètent la preuve. Les manuels, outils de
/// configuration et `URLTask` restent optionnels dans les manifestes réels.
fn is_complete_gog_install(dir: &Path, product_id: &str) -> bool {
    let Some(info_path) = find_info_file(dir, product_id) else {
        return false;
    };
    let Ok(info) = std::fs::read_to_string(&info_path) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&info) else {
        return false;
    };
    if !matches_product_id(&json, product_id) {
        return false;
    }
    if json
        .get("playTasks")
        .and_then(serde_json::Value::as_array)
        .is_none_or(|tasks| tasks.is_empty())
    {
        return false;
    }
    // Un ancien `.gogdl-resume` peut rester après une installation réussie par
    // une version précédente. L'état `.gogdl-quarked` est écrit seulement à la
    // fin : il prouve que le marqueur est périmé et ne doit plus bloquer le jeu.
    if contains_partial_download(dir, 0) && !has_install_state(dir, product_id) {
        return false;
    }
    let (required, has_file_task) = required_play_task_paths(&json);
    if !has_file_task {
        // Manifests anciens sans tâche de fichier : on retombe sur un
        // exécutable hors des dossiers d'installeurs redistribuables.
        return contains_executable(dir, 0);
    }
    if required.is_empty() {
        // Le manifeste ne déclare que des documents ou des outils : rien ne
        // prouve que le jeu lui-même est installé.
        return false;
    }
    // La tâche primaire et chaque exécutable de catégorie `game` doivent être
    // là : un seul absent prouve un téléchargement interrompu, même si un
    // autre `.exe` traîne dans le dossier.
    required
        .iter()
        .all(|relative| resolve_relative(dir, relative).is_some_and(|path| path.is_file()))
}

/// Dossier d'état écrit par gogdl-quarked à la fin d'une installation.
const INSTALL_STATE_DIR: &str = ".gogdl-quarked";

/// Produit inscrit dans `.gogdl-quarked/state.json`, quand ce fichier existe.
fn install_state_product(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(INSTALL_STATE_DIR).join("state.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    ["product_id", "productId"]
        .iter()
        .find_map(|key| json.get(*key).and_then(serde_json::Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

fn has_install_state(dir: &Path, product_id: &str) -> bool {
    install_state_product(dir).is_some_and(|id| id == product_id)
}

/// Cherche le dossier qui porte l'état de ce produit, y compris dans les
/// sous-dossiers créés par certains packs (`Pack/Jeu`). L'état est la preuve
/// la plus fiable : gogdl l'écrit après tous les fichiers et tous les liens.
/// Si plusieurs états du même produit existent, le plus récent gagne.
fn find_state_dir(dir: &Path, product_id: &str, depth: usize) -> Option<PathBuf> {
    let mut found = Vec::new();
    collect_state_dirs(dir, product_id, depth, &mut found);
    found.sort_by_key(|path| {
        std::fs::metadata(path.join(INSTALL_STATE_DIR).join("state.json"))
            .and_then(|metadata| metadata.modified())
            .ok()
    });
    found.pop()
}

fn collect_state_dirs(dir: &Path, product_id: &str, depth: usize, found: &mut Vec<PathBuf>) {
    if has_install_state(dir, product_id) {
        found.push(dir.to_path_buf());
    }
    if depth == 0 || found.len() >= 16 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    children.sort();
    for child in children {
        let name = child
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if is_installer_folder(&name) || name == INSTALL_STATE_DIR {
            continue;
        }
        collect_state_dirs(&child, product_id, depth - 1, found);
    }
}

fn find_info_file(dir: &Path, product_id: &str) -> Option<PathBuf> {
    let marker = format!("goggame-{product_id}.info");
    let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    if let Some(path) = entries.iter().find_map(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(&marker)
            .then(|| entry.path())
    }) {
        return Some(path);
    }
    // Certains packs nomment le manifeste avec le `rootGameId` plutôt qu'avec
    // l'identifiant du produit acheté. Le contenu reste la preuve fiable.
    entries.into_iter().find_map(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.to_ascii_lowercase().starts_with("goggame-")
            || !name.to_ascii_lowercase().ends_with(".info")
        {
            return None;
        }
        let path = entry.path();
        let json = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())?;
        matches_product_id(&json, product_id).then_some(path)
    })
}

/// Cherche le dossier qui porte le manifeste du produit, y compris dans les
/// sous-dossiers créés par certains packs (`Pack/Jeu`). Le parcours est borné
/// et ignore les dossiers d'installateurs redistribuables.
fn find_manifest_dir(dir: &Path, product_id: &str, depth: usize) -> Option<PathBuf> {
    if find_info_file(dir, product_id).is_some() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    children.sort();
    children.into_iter().find_map(|child| {
        let name = child
            .file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if is_installer_folder(&name) {
            return None;
        }
        find_manifest_dir(&child, product_id, depth - 1)
    })
}

fn matches_product_id(json: &serde_json::Value, product_id: &str) -> bool {
    ["gameId", "rootGameId"].iter().any(|key| {
        json.get(*key).is_some_and(|value| match value {
            serde_json::Value::String(value) => value == product_id,
            serde_json::Value::Number(value) => value.to_string() == product_id,
            _ => false,
        })
    })
}

/// Exécutables qu'une installation complète doit contenir. La tâche primaire
/// (celle que GOG lance) et toutes les tâches de catégorie `game` sont
/// toujours requises, y compris les tâches cachées derrière un lanceur. Si le
/// manifeste n'en déclare aucune, tous les `FileTask` non documentaires, y
/// compris ceux sans catégorie, doivent exister : un ancien manifeste peut
/// lister plusieurs exécutables sans `isPrimary`. Les manuels, outils de
/// configuration et `URLTask` restent optionnels.
fn required_play_task_paths(json: &serde_json::Value) -> (Vec<&str>, bool) {
    let Some(tasks) = json.get("playTasks").and_then(serde_json::Value::as_array) else {
        return (Vec::new(), false);
    };
    let mut primary_or_game: Vec<&str> = Vec::new();
    let mut other: Vec<&str> = Vec::new();
    let mut has_file_task = false;
    for task in tasks {
        if !is_file_task(task) {
            continue;
        }
        has_file_task = true;
        let Some(path) = task_path(task) else {
            continue;
        };
        let primary = task.get("isPrimary").and_then(serde_json::Value::as_bool) == Some(true);
        let category = task.get("category").and_then(serde_json::Value::as_str);
        let game = category.is_some_and(|category| category.eq_ignore_ascii_case("game"));
        if primary || game {
            push_unique_path(&mut primary_or_game, path);
        } else if !category.is_some_and(is_optional_play_task) {
            push_unique_path(&mut other, path);
        }
    }
    if primary_or_game.is_empty() {
        (other, has_file_task)
    } else {
        (primary_or_game, has_file_task)
    }
}

fn is_optional_play_task(category: &str) -> bool {
    ["document", "tool"]
        .iter()
        .any(|optional| category.eq_ignore_ascii_case(optional))
}

fn push_unique_path<'a>(paths: &mut Vec<&'a str>, path: &'a str) {
    if !paths
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(path))
    {
        paths.push(path);
    }
}

fn is_file_task(task: &serde_json::Value) -> bool {
    task.get("type")
        .and_then(serde_json::Value::as_str)
        .is_none_or(|kind| kind.eq_ignore_ascii_case("FileTask"))
}

fn task_path(task: &serde_json::Value) -> Option<&str> {
    task.get("path")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
}

/// Résout un chemin relatif du manifeste sans dépendre de la casse : GOG
/// écrit `Bin/Game.EXE` alors que Wine a pu créer `bin/game.exe`. Les chemins
/// absolus, remontants (`..`) et les dossiers d'installeurs sont refusés.
fn resolve_relative(dir: &Path, relative: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = relative
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty()
        || parts
            .iter()
            .any(|part| *part == ".." || part.contains(':') || is_installer_folder(part))
    {
        return None;
    }
    let mut current = dir.to_path_buf();
    for part in parts {
        let found = std::fs::read_dir(&current).ok()?.flatten().find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(part)
        })?;
        current.push(found.file_name());
    }
    Some(current)
}

fn is_installer_folder(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "__redist" | "__support" | "gog-support" | "commonappdata" | "tmp" | "!downloading"
    )
}

fn contains_executable(dir: &Path, depth: usize) -> bool {
    if depth > 3 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let path = entry.path();
        if path.is_dir() {
            // Les installeurs redistribuables, le cache et l'état interne de
            // gogdl ne prouvent jamais que le jeu lui-même a été téléchargé.
            if is_installer_folder(&name)
                || name == INSTALL_STATE_DIR
                || name == ".gogdl-download-cache"
            {
                continue;
            }
            if contains_executable(&path, depth + 1) {
                return true;
            }
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            return true;
        }
    }
    false
}

/// Marqueurs laissés par un téléchargement interrompu. `gogdl` écrit
/// `.gogdl-resume` ; GOG Galaxy utilise `.info.download` avant de renommer le
/// manifeste final. `.gogdl-download-cache` n'est pas un marqueur : Python
/// gogdl le laisse dans le dossier après une installation réussie, et le
/// compter comme une reprise faisait échouer tous les téléchargements GOG.
fn contains_partial_download(dir: &Path, depth: usize) -> bool {
    if depth > 3 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == ".gogdl-resume" || name.ends_with(".info.download") {
            return true;
        }
        let path = entry.path();
        if path.is_dir() && contains_partial_download(&path, depth + 1) {
            return true;
        }
    }
    false
}

/// Écrit le journal de la dernière résolution GOG en échec.
///
/// Le message affiché reste inchangé ; ce fichier donne l'indice brut, le
/// dossier attendu, les premiers sous-dossiers et la fin de la sortie gogdl.
/// Les lignes qui parlent de jeton ou de mot de passe sont masquées.
pub fn install_diagnostics_path() -> PathBuf {
    crate::config::data_dir().join("gog-install.log")
}

pub fn write_install_diagnostics(
    path: &Path,
    destination: &Path,
    folder_hint: &str,
    output: &CommandOutput,
) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(
        path,
        install_diagnostics_text(destination, folder_hint, output),
    );
}

fn install_diagnostics_text(
    destination: &Path,
    folder_hint: &str,
    output: &CommandOutput,
) -> String {
    let expected = hint_path(destination, folder_hint)
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "(indice inutilisable)".to_string());
    let mut children: Vec<String> = std::fs::read_dir(destination)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    children.sort();
    children.truncate(10);
    let combined = redact_install_output(&format!("{}\n{}", output.stdout, output.stderr));
    let tail: String = combined
        .chars()
        .rev()
        .take(200)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!(
        "Date : {}\nDossier demandé : {}\nIndice : {}\nDossier attendu : {}\nSous-dossiers : {}\nFin de la sortie gogdl :\n{}\n",
        crate::config::now_ts(),
        destination.display(),
        folder_hint,
        expected,
        if children.is_empty() {
            "(aucun)".to_string()
        } else {
            children.join(", ")
        },
        tail
    )
}

fn redact_install_output(text: &str) -> String {
    text.lines()
        .map(|line| {
            let lower = line.to_ascii_lowercase();
            if ["token", "password", "secret", "authorization"]
                .iter()
                .any(|word| lower.contains(word))
            {
                "[ligne masquée]".to_string()
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Message d'échec gogdl compréhensible, sans exposer ses tuples de taille.
pub fn install_failure_hint(output: &CommandOutput) -> String {
    let text = format!("{}\n{}", output.stdout, output.stderr).to_ascii_lowercase();
    if text.contains("not enough disk space")
        || text.contains("no space left")
        || text.contains("espace insuffisant")
    {
        "espace disque insuffisant pour gogdl ; libère de la place puis réessaie. ".to_string()
            + "Si le jeu est déjà installé, Quark le conserve."
    } else {
        super::runner::failure_hint(output)
    }
}

#[derive(Debug, Clone)]
pub struct GogAdapter {
    pub executable: PathBuf,
    pub auth_config: PathBuf,
    pub timeout: Duration,
}

impl GogAdapter {
    pub fn new(auth_config: PathBuf) -> Self {
        Self {
            executable: ManagedToolId::Gogdl.installed_path(),
            auth_config,
            timeout: Duration::from_secs(60),
        }
    }

    pub fn command(&self, args: impl IntoIterator<Item = String>) -> ProviderCommand {
        let mut complete = vec![
            "--auth-config-path".into(),
            self.auth_config.display().to_string(),
        ];
        complete.extend(args);
        ProviderCommand {
            program: self.executable.clone(),
            args: complete.into_iter().map(Into::into).collect(),
            env: vec![],
            cwd: None,
            // gogdl auth output may contain access/refresh tokens; callers that
            // perform auth must set discard_output before running this command.
            secrets: vec![],
            discard_output: false,
        }
    }

    /// Échange le code copié depuis l'adresse de retour GOG contre des jetons.
    ///
    /// gogdl imprime alors les jetons sur stdout et sort avec le code 0 même en
    /// cas de refus : la sortie est donc analysée ici, jamais affichée ni
    /// journalisée.
    pub fn login_with_code(&self, code: &str) -> Result<(), String> {
        let before = std::fs::read(&self.auth_config).ok();
        let mut command = self.command(Self::login_args(code));
        command.discard_output = true;
        command.secrets = vec![code.to_string()];
        let output = super::runner::run(command, self.timeout, None)?;
        if output.exit_code != Some(0) {
            return Err("gogdl a échoué pendant la connexion GOG".to_string());
        }
        let after = std::fs::read(&self.auth_config).ok();
        if super::session_written(before.as_deref(), after.as_deref())
            && Self::auth_config_has_tokens(&self.auth_config)
        {
            Ok(())
        } else {
            Err("gogdl a refusé l'autorisation GOG (code expiré ou invalide)".to_string())
        }
    }

    pub fn is_logged_in() -> bool {
        Self::auth_config_has_tokens(&auth_config_path())
    }

    fn auth_config_has_tokens(path: &Path) -> bool {
        std::fs::read_to_string(path)
            .map(|text| text.contains("access_token") && text.contains("refresh_token"))
            .unwrap_or(false)
    }

    pub fn run(
        &self,
        args: impl IntoIterator<Item = String>,
        cancellation: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) -> Result<CommandOutput, String> {
        super::runner::run(self.command(args), self.timeout, cancellation)
    }

    /// Téléchargement avec avancement publié (gogdl écrit le même format que
    /// gogdl : `= Progress: 12.50 4472…/1053…`).
    pub fn run_install_streaming(
        &self,
        args: impl IntoIterator<Item = String>,
        cancellation: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
        progress: std::sync::Arc<std::sync::Mutex<super::runner::InstallProgress>>,
    ) -> Result<CommandOutput, String> {
        super::runner::run_streaming(
            self.command(args),
            Duration::from_secs(6 * 60 * 60),
            cancellation,
            progress,
        )
    }

    /// Bibliothèque possédée, lue via l'API publique de GOG avec les jetons
    /// écrits par gogdl (qui ne sait pas lister une bibliothèque).
    pub fn sync_library(&self, fetched_at: i64) -> Result<Vec<super::model::ProviderGame>, String> {
        self.sync_library_report(fetched_at).map(|sync| sync.games)
    }

    /// Comme [`Self::sync_library`], avec l'information de complétude : une
    /// lecture coupée par un plafond de pages ne doit pas faire supprimer de
    /// fiches.
    pub fn sync_library_report(&self, fetched_at: i64) -> Result<GogSync, String> {
        let tokens = super::gog_library::usable_tokens(&self.auth_config, crate::config::now_ts())?;
        let sync = super::gog_library::library_report(&tokens.access_token)?;
        Ok(GogSync {
            games: super::gog_library::to_games(&sync.games, fetched_at),
            complete: sync.complete,
        })
    }

    pub fn login_args(code: &str) -> Vec<String> {
        vec!["auth".into(), "--code".into(), code.into()]
    }

    /// `--path` est le dossier **parent** : gogdl y ajoute le nom de dossier
    /// publié par `gogdl info` (`folder_name`). La langue et les DLC sont
    /// explicites pour que rien ne dépende d'un choix interactif.
    pub fn install_args(
        game_id: &str,
        destination: &Path,
        platform: &str,
        language: &str,
        dlcs: &[String],
    ) -> Vec<String> {
        Self::download_args("download", game_id, destination, platform, language, dlcs)
    }

    /// Même contrat que `download`, avec `repair` : gogdl ne retélécharge que
    /// les fichiers absents ou corrompus.
    pub fn repair_args(
        game_id: &str,
        destination: &Path,
        platform: &str,
        language: &str,
        dlcs: &[String],
    ) -> Vec<String> {
        Self::download_args("repair", game_id, destination, platform, language, dlcs)
    }

    fn download_args(
        command: &str,
        game_id: &str,
        destination: &Path,
        platform: &str,
        language: &str,
        dlcs: &[String],
    ) -> Vec<String> {
        let language = language_or_default(language);
        let mut args = vec![
            command.into(),
            game_id.into(),
            "--path".into(),
            destination.display().to_string(),
            "--platform".into(),
            platform.into(),
            "--lang".into(),
            language,
        ];
        let dlcs = clean_dlcs(dlcs);
        if dlcs.is_empty() {
            args.push("--skip-dlcs".into());
        } else {
            args.push("--dlcs".into());
            args.push(dlcs.join(","));
        }
        args
    }

    /// Taille, langues, DLC et nom de dossier (`gogdl info` sort du JSON).
    pub fn info_args(game_id: &str, platform: &str, language: &str) -> Vec<String> {
        vec![
            "info".into(),
            game_id.into(),
            "--platform".into(),
            platform.into(),
            "--lang".into(),
            language_or_default(language),
        ]
    }

    pub fn save_sync_args(
        save_path: &Path,
        game_id: &str,
        timestamp: i64,
        platform: &str,
        skip_upload: bool,
    ) -> Vec<String> {
        let mut args = vec![
            "save-sync".into(),
            save_path.display().to_string(),
            game_id.into(),
            "--ts".into(),
            timestamp.to_string(),
            "--platform".into(),
            platform.into(),
        ];
        if skip_upload {
            args.push("--skip-upload".into());
        }
        args
    }
}

/// Demande d'installation GOG. Le parcours vit ici, hors interface, pour être
/// testé de bout en bout avec un faux gogdl.
pub struct GogInstallRequest<'a> {
    pub adapter: &'a GogAdapter,
    pub destination: &'a Path,
    pub gogdl_config: &'a Path,
    pub diagnostics: &'a Path,
    pub record: &'a ProviderGame,
    pub update: bool,
    pub language: &'a str,
    pub dlcs: &'a [String],
}

/// Télécharge un jeu GOG et renvoie l'enregistrement installé, avec la raison
/// d'un éventuel dossier incomplet.
///
/// Une installation neuve efface le manifeste gogdl périmé ; une mise à jour
/// d'un dossier présent le garde pour ne télécharger que les différences. Une
/// sortie nulle sans dossier garde le message historique, et une sortie non
/// nulle affiche la vraie erreur de gogdl.
pub fn install_game(
    request: GogInstallRequest<'_>,
    progress: Arc<Mutex<InstallProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<(ProviderGame, Option<String>), String> {
    let GogInstallRequest {
        adapter,
        destination,
        gogdl_config,
        diagnostics,
        record,
        update,
        language,
        dlcs,
    } = request;
    let product_id = record.key.product_id.as_str();
    let info = adapter.run(GogAdapter::info_args(product_id, "windows", language), None)?;
    if info.exit_code != Some(0) {
        return Err("gogdl n'a pas pu lire les informations du jeu.".to_string());
    }
    let folder = install_info_from_json(&info.stdout)?.folder;
    if should_clear_install_manifest(update, record.install_path.as_deref()) {
        clear_gogdl_manifest_in(gogdl_config, product_id)?;
    }
    let output = adapter.run_install_streaming(
        GogAdapter::install_args(product_id, destination, "windows", language, dlcs),
        Some(cancel),
        progress,
    )?;
    if output.exit_code != Some(0) {
        write_install_diagnostics(diagnostics, destination, &folder, &output);
        return Err(format!(
            "gogdl a échoué : {}",
            install_failure_hint(&output)
        ));
    }
    let (install_path, incomplete) =
        match resolve_install_path_after_install(destination, &folder, product_id) {
            Ok(found) => found,
            Err(error) => {
                write_install_diagnostics(diagnostics, destination, &folder, &output);
                return Err(error);
            }
        };
    clear_stale_gogdl_resume(&install_path);
    let executable = find_executable(&install_path, &record.title);
    let _ = write_install_manifest(
        &install_path,
        product_id,
        &record.title,
        &info.stdout,
        executable.as_deref(),
    );
    Ok((
        ProviderGame {
            key: record.key.clone(),
            title: record.title.clone(),
            owned: true,
            install_root: Some(destination.to_path_buf()),
            install_path: Some(install_path),
            install_exe: executable,
            install_state: InstallState::Installed,
            cover_url: record.cover_url.clone(),
            quark_game_id: record.quark_game_id.clone(),
            custom_save_paths: record.custom_save_paths.clone(),
            install_language: Some(language.to_string()),
            install_dlcs: dlcs.to_vec(),
            capabilities: record.capabilities.clone(),
            last_synced: Some(crate::config::now_ts()),
        },
        incomplete,
    ))
}

/// Taille annoncée par `gogdl info`, quand gogdl la publie.
///
/// gogdl range les tailles par langue (`*` puis `en-US`) et publie aussi des
/// tailles de fichiers dans `files`, `dlcs` ou `builds`. Additionner les langues
/// gonfle la taille : les dépôts se recouvrent. On prend `install_size` s'il
/// existe, sinon la plus grande valeur du bloc `size`.
pub fn install_size_from_info(text: &str) -> Option<u64> {
    fn number(value: &serde_json::Value) -> Option<u64> {
        match value {
            serde_json::Value::Number(number) => number.as_u64(),
            serde_json::Value::String(text) => text.trim().parse::<u64>().ok(),
            _ => None,
        }
    }
    let root = super::first_json_value(text)?;
    if let Some(size) = root.get("install_size").and_then(number) {
        return Some(size);
    }
    if let Some(map) = root.get("size").and_then(serde_json::Value::as_object) {
        return map
            .values()
            .filter_map(|entry| {
                ["disk_size", "download_size", "install_size"]
                    .iter()
                    .find_map(|field| entry.get(*field).and_then(number))
            })
            .max()
            .filter(|size| *size > 0);
    }
    super::install_size_from_json(text)
}

/// Une DLC GOG publiée par `gogdl info`, avec sa taille par langue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GogDlcInfo {
    pub id: String,
    pub title: String,
    pub sizes: BTreeMap<String, u64>,
}

/// Réponse de `gogdl info` utile au choix de langue et de DLC.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GogInstallInfo {
    pub folder: String,
    /// Langues réelles, sans `*` (qui signifie « toutes »). Vide quand le jeu
    /// n'a qu'une variante indifférenciée.
    pub languages: Vec<String>,
    pub dlcs: Vec<GogDlcInfo>,
    /// Taille disque de base par langue, `*` compris.
    pub base_sizes: BTreeMap<String, u64>,
    pub install_size: Option<u64>,
}

impl GogInstallInfo {
    /// Langue à demander quand l'utilisateur ou le jeu n'en impose pas.
    pub fn preferred_language(&self, wanted: Option<&str>) -> String {
        let wanted = wanted.map(clean_language).filter(|value| !value.is_empty());
        let wanted = wanted.filter(|value| {
            self.languages.is_empty() || self.languages.iter().any(|lang| lang == value)
        });
        if let Some(wanted) = wanted {
            return wanted;
        }
        for fallback in ["en-US", "en-GB"] {
            if self.languages.iter().any(|lang| lang == fallback) {
                return fallback.to_string();
            }
        }
        self.languages
            .first()
            .cloned()
            .unwrap_or_else(|| "en-US".to_string())
    }

    /// Taille disque de la variante choisie, DLC comprises. `None` quand
    /// gogdl ne publie aucune taille exploitable.
    pub fn size_for(&self, language: &str, dlcs: &[String]) -> Option<u64> {
        let language = clean_language(language);
        let base = self
            .base_sizes
            .get(&language)
            .or_else(|| self.base_sizes.get("*"))
            .copied()
            .or(self.install_size)?;
        let selected = clean_dlcs(dlcs);
        let extra: u64 = self
            .dlcs
            .iter()
            .filter(|dlc| selected.iter().any(|id| id == &dlc.id))
            .map(|dlc| {
                dlc.sizes
                    .get(&language)
                    .or_else(|| dlc.sizes.get("*"))
                    .copied()
                    .unwrap_or(0)
            })
            .sum();
        Some(base.saturating_add(extra))
    }
}

/// Lit `gogdl info` sans perdre les langues ni les DLC publiés.
pub fn install_info_from_json(text: &str) -> Result<GogInstallInfo, String> {
    fn number(value: &serde_json::Value) -> Option<u64> {
        match value {
            serde_json::Value::Number(number) => number.as_u64(),
            serde_json::Value::String(text) => text.trim().parse::<u64>().ok(),
            _ => None,
        }
    }
    let folder = folder_from_info(text)?;
    let root =
        super::first_json_value(text).ok_or_else(|| "réponse gogdl illisible".to_string())?;
    let mut languages: Vec<String> = Vec::new();
    for language in root
        .get("languages")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
    {
        let language = clean_language(language);
        if language.is_empty()
            || language == "*"
            || languages.iter().any(|known| known == &language)
        {
            continue;
        }
        languages.push(language);
    }
    languages.sort();
    let mut base_sizes = BTreeMap::new();
    if let Some(map) = root.get("size").and_then(serde_json::Value::as_object) {
        for (language, entry) in map {
            if let Some(size) = ["disk_size", "download_size", "install_size"]
                .iter()
                .find_map(|field| entry.get(*field).and_then(number))
                .filter(|size| *size > 0)
            {
                base_sizes.insert(language.clone(), size);
            }
        }
    }
    let mut dlcs = Vec::new();
    for dlc in root
        .get("dlcs")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = dlc
            .get("id")
            .and_then(|value| match value {
                serde_json::Value::String(text) => Some(text.clone()),
                serde_json::Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .map(|id| clean_dlcs(std::slice::from_ref(&id)))
            .and_then(|ids| ids.into_iter().next());
        let Some(id) = id else { continue };
        if dlcs.iter().any(|known: &GogDlcInfo| known.id == id) {
            continue;
        }
        let title = dlc
            .get("title")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .unwrap_or(&id)
            .to_string();
        let mut sizes = BTreeMap::new();
        if let Some(map) = dlc.get("size").and_then(serde_json::Value::as_object) {
            for (language, entry) in map {
                if let Some(size) = ["disk_size", "download_size", "install_size"]
                    .iter()
                    .find_map(|field| entry.get(*field).and_then(number))
                    .filter(|size| *size > 0)
                {
                    sizes.insert(language.clone(), size);
                }
            }
        }
        dlcs.push(GogDlcInfo { id, title, sizes });
    }
    Ok(GogInstallInfo {
        folder,
        languages,
        dlcs,
        base_sizes,
        install_size: root.get("install_size").and_then(number),
    })
}

/// Interroge gogdl pour la langue demandée et renvoie toutes les informations
/// nécessaires au choix de l'utilisateur.
pub fn install_info(game_id: &str, language: &str) -> Result<GogInstallInfo, String> {
    let adapter = GogAdapter::new(auth_config_path());
    if !adapter.executable.is_file() {
        return Err("gogdl n'est pas installé".to_string());
    }
    let output = adapter.run(GogAdapter::info_args(game_id, "windows", language), None)?;
    if output.exit_code != Some(0) {
        return Err("gogdl n'a pas pu lire la taille du jeu".to_string());
    }
    install_info_from_json(&output.stdout)
}

/// Taille de la variante choisie, DLC comprises.
pub fn gog_install_size(
    game_id: &str,
    language: &str,
    dlcs: &[String],
) -> Result<Option<u64>, String> {
    let info = install_info(game_id, language)?;
    Ok(info.size_for(language, dlcs))
}

/// Code de langue GOG valide, ou chaîne vide. `*` (toutes les langues) est
/// volontairement refusé : ce n'est pas une valeur à passer à `--lang`.
fn clean_language(language: &str) -> String {
    let language = language.trim();
    if language.is_empty()
        || language.len() > 16
        || !language
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        String::new()
    } else {
        language.to_string()
    }
}

fn language_or_default(language: &str) -> String {
    let language = clean_language(language);
    if language.is_empty() {
        "en-US".to_string()
    } else {
        language
    }
}

fn clean_dlcs(dlcs: &[String]) -> Vec<String> {
    let mut clean = Vec::new();
    for id in dlcs {
        let id = id.trim();
        if id.is_empty()
            || id.len() > 32
            || !id
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
            || clean.iter().any(|known| known == id)
        {
            continue;
        }
        clean.push(id.to_string());
        if clean.len() >= 200 {
            break;
        }
    }
    clean
}

/// Nom du dossier d'installation publié par `gogdl info`.
pub fn folder_from_info(text: &str) -> Result<String, String> {
    if super::first_json_value(text).is_none() {
        return Err("réponse gogdl illisible".to_string());
    }
    let root = super::json_object_with_key(text, "folder_name")
        .ok_or_else(|| "gogdl ne publie pas de dossier pour ce jeu".to_string())?;
    root.get("folder_name")
        .and_then(serde_json::Value::as_str)
        .and_then(normalized_hint)
        .ok_or_else(|| "gogdl ne publie pas de dossier pour ce jeu".to_string())
}

/// Identifiant de build publié par `gogdl info`, ou par le manifeste
/// `.goggame-<id>.info` d'une installation existante.
pub fn build_id_from_info(text: &str) -> Option<String> {
    let root = super::first_json_value(text)?;
    fn find(value: &serde_json::Value, depth: usize) -> Option<String> {
        if depth > 6 {
            return None;
        }
        match value {
            serde_json::Value::Object(map) => {
                for key in ["buildId", "build_id", "buildVersion"] {
                    if let Some(found) = map.get(key).and_then(|value| match value {
                        serde_json::Value::String(text) => Some(text.trim().to_string()),
                        serde_json::Value::Number(number) => Some(number.to_string()),
                        _ => None,
                    }) && !found.is_empty()
                    {
                        return Some(found);
                    }
                }
                map.values().find_map(|value| find(value, depth + 1))
            }
            serde_json::Value::Array(items) => {
                items.iter().find_map(|value| find(value, depth + 1))
            }
            _ => None,
        }
    }
    find(&root, 0)
}

/// Build installé, lu dans le manifeste GOG du dossier du jeu.
pub fn installed_build_id(install_path: &Path, product_id: &str) -> Option<String> {
    let path = find_info_file(install_path, product_id)?;
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    build_id_from_info(&text)
}

/// Compare le build installé au build publié par GOG.
///
/// Renvoie `(installé, disponible)` seulement quand les deux valeurs existent
/// et diffèrent. Un manifeste absent ne déclenche jamais une fausse mise à jour.
pub fn update_status(
    record: &super::model::ProviderGame,
) -> Result<Option<(String, String)>, String> {
    let install_path = record
        .install_path
        .as_deref()
        .filter(|path| path.is_dir())
        .ok_or_else(|| "dossier d'installation GOG introuvable".to_string())?;
    let Some(installed) = installed_build_id(install_path, &record.key.product_id) else {
        return Ok(None);
    };
    let adapter = GogAdapter::new(auth_config_path());
    if !adapter.executable.is_file() {
        return Err("gogdl n'est pas installé".to_string());
    }
    let output = adapter.run(
        GogAdapter::info_args(
            &record.key.product_id,
            "windows",
            record.install_language.as_deref().unwrap_or("en-US"),
        ),
        None,
    )?;
    if output.exit_code != Some(0) {
        return Ok(None);
    }
    let Some(latest) = build_id_from_info(&output.stdout) else {
        return Ok(None);
    };
    if latest != installed {
        Ok(Some((installed, latest)))
    } else {
        Ok(None)
    }
}

/// Retrouve le dossier réellement créé par gogdl. `gogdl info` publie un
/// `folder_name`, mais certaines versions ou certains jeux créent un dossier
/// légèrement différent (ponctuation, suffixe de langue, ancien dossier déjà
/// présent). On vérifie donc le dossier annoncé, puis les dossiers voisins qui
/// portent le manifeste GOG du jeu avant de déclarer l'installation échouée.
pub fn resolve_install_path(
    destination: &Path,
    folder_hint: &str,
    product_id: &str,
) -> Option<PathBuf> {
    if let Some(exact) = hint_path(destination, folder_hint)
        && is_complete_gog_install(&exact, product_id)
    {
        return Some(exact);
    }
    // Certaines versions installent directement dans le dossier choisi.
    if is_complete_gog_install(destination, product_id) {
        return Some(destination.to_path_buf());
    }
    // Après un code de sortie nul, gogdl peut avoir laissé un dossier partiel :
    // seuls les dossiers complets sont retenus.
    let candidates: Vec<PathBuf> = install_subdirs(destination)
        .into_iter()
        .filter(|path| is_complete_gog_install(path, product_id))
        .collect();
    // Le dossier annoncé par `info` d'abord, puis l'unique dossier complet :
    // jamais un autre jeu installé à côté.
    let hint_key = folder_key(folder_hint);
    if !hint_key.is_empty()
        && let Some(path) = candidates.iter().find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| folder_key(name) == hint_key)
        })
    {
        return Some(path.clone());
    }
    (candidates.len() == 1).then(|| candidates[0].clone())
}

/// Dossier qui porte le manifeste du produit, sans exiger que toutes les
/// tâches du manifeste soient présentes. Sert après un `gogdl download` réussi
/// et au désinstaller : le dossier du jeu reste identifiable même si une tâche
/// secondaire (DLC ignoré, variante de langue, lanceur) manque.
pub fn find_install_folder(
    destination: &Path,
    folder_hint: &str,
    product_id: &str,
) -> Option<PathBuf> {
    install_candidates(destination, folder_hint, product_id)
        .into_iter()
        .find(|path| {
            find_info_file(path, product_id).is_some() || has_install_state(path, product_id)
        })
}

/// Dossiers à examiner, du plus précis au plus large : indice publié, état
/// gogdl, destination, puis manifeste imbriqué.
fn install_candidates(destination: &Path, folder_hint: &str, product_id: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = hint_path(destination, folder_hint) {
        candidates.push(path);
    }
    if let Some(path) = find_state_dir(destination, product_id, 4) {
        candidates.push(path);
    }
    candidates.push(destination.to_path_buf());
    if let Some(path) = find_manifest_dir(destination, product_id, 3) {
        candidates.push(path);
    }
    candidates
}

/// Sous-dossiers de la destination, triés.
fn install_subdirs(destination: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(destination) else {
        return Vec::new();
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    children.sort();
    children
}

/// Résolution après un `gogdl download` sorti en 0. Le contrôle strict peut
/// refuser un jeu complet dont une tâche `game` secondaire n'a pas été
/// téléchargée : on retient alors le dossier qui porte le manifeste et on
/// explique ce qui manque, au lieu de perdre l'installation.
///
/// gogdl 1.x n'écrit pas `goggame-<id>.info` dans le dossier du jeu : après
/// une sortie 0, le dossier qu'il a créé est l'installation. On l'accepte donc
/// quand il existe, qu'il contient des fichiers et qu'aucune reprise n'est en
/// cours. Le manifeste est écrit ensuite par [`write_install_manifest`].
pub fn resolve_install_path_after_install(
    destination: &Path,
    folder_hint: &str,
    product_id: &str,
) -> Result<(PathBuf, Option<String>), String> {
    // 1. Un dossier complet selon son manifeste : c'est le dossier que gogdl
    //    vient de créer.
    if let Some(path) = resolve_install_path(destination, folder_hint, product_id) {
        return Ok((path, None));
    }
    // 2. Après une sortie 0, l'état gogdl nomme le dossier même si son nom a
    //    changé. Sinon, l'indice exact ou l'unique sous-dossier non vide.
    if let Some(path) =
        find_state_dir(destination, product_id, 4).filter(|path| folder_ok(path, Some(product_id)))
    {
        return Ok(with_incomplete_reason(path, product_id));
    }
    if let Some(path) = install_folder_with(destination, folder_hint, Some(product_id)) {
        return Ok(with_incomplete_reason(path, product_id));
    }
    Err("gogdl a terminé sans dossier d'installation complet.".to_string())
}

fn with_incomplete_reason(path: PathBuf, product_id: &str) -> (PathBuf, Option<String>) {
    let reason = find_info_file(&path, product_id)
        .map(|_| incomplete_reason(&path, product_id))
        .filter(|reason| !reason.is_empty());
    (path, reason)
}

/// Vrai pour un dossier non vide qui peut être adopté. `after_success` porte
/// l'identifiant du produit quand gogdl est sorti en 0 : son état prouve alors
/// que l'ancien marqueur `.gogdl-resume` est périmé.
fn folder_ok(dir: &Path, after_success: Option<&str>) -> bool {
    let no_resume = after_success.is_some_and(|product_id| has_install_state(dir, product_id))
        || !contains_partial_download(dir, 0);
    dir.is_dir() && no_resume && contains_any_file(dir, 0)
}

/// Dossier créé par gogdl après un téléchargement réussi. On vérifie d'abord le
/// nom publié par `gogdl info`, puis un unique sous-dossier non vide. Les
/// dossiers d'installeurs redistribuables ne comptent jamais.
fn install_folder_with(
    destination: &Path,
    folder_hint: &str,
    after_success: Option<&str>,
) -> Option<PathBuf> {
    let hint = hint_path(destination, folder_hint);
    // gogdl ajoute le nom publié par `info` à la destination. Quand ce dossier
    // existe et contient des fichiers, c'est lui, sans consulter le repli.
    if let Some(path) = hint.as_ref().filter(|path| folder_ok(path, after_success)) {
        return Some(path.clone());
    }
    // Un indice imbriqué ne retombe jamais sur un dossier parent : `Editeur`
    // ne contient pas le jeu et fausserait le manifeste, l'exécutable et la
    // désinstallation. Un indice absent ou invalide garde le repli ci-dessous.
    if hint.as_ref().is_some_and(|path| {
        path.strip_prefix(destination)
            .is_ok_and(|relative| relative.components().count() > 1)
    }) {
        return None;
    }
    // La destination seule n'est jamais retenue par ce chemin : elle contient
    // les autres jeux installés. Le secours ci-dessous couvre un nom
    // légèrement différent pour un indice simple.
    let mut complete: Vec<PathBuf> = install_subdirs(destination)
        .into_iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| !is_installer_folder(&name.to_string_lossy()))
        })
        .filter(|path| folder_ok(path, after_success))
        .collect();
    (complete.len() == 1).then(|| complete.remove(0))
}

/// Supprime le marqueur de reprise laissé par une ancienne version de gogdl
/// après une installation réussie. Sans cela, un dossier complet resterait
/// marqué incomplet au prochain démarrage.
pub fn clear_stale_gogdl_resume(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(".gogdl-resume"));
}

fn contains_any_file(dir: &Path, depth: usize) -> bool {
    if depth > 3 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let path = entry.path();
        if path.is_dir() {
            if !is_installer_folder(&name)
                && name != INSTALL_STATE_DIR
                && name != ".gogdl-download-cache"
                && contains_any_file(&path, depth + 1)
            {
                return true;
            }
        } else if path.is_file() && name != ".gogdl-resume" && !name.ends_with(".info.download") {
            return true;
        }
    }
    false
}

/// Écrit le manifeste GOG absent après un téléchargement gogdl réussi.
///
/// Sans `goggame-<id>.info`, Quark ne peut ni vérifier une installation
/// existante, ni comparer les builds pour les mises à jour. Le manifeste
/// reprend le build publié et la tâche primaire réellement trouvée. Un
/// manifeste déjà présent n'est jamais modifié et aucun fichier n'est écrit
/// quand l'exécutable manque (le dossier reste alors utilisable, mais ne sera
/// pas adopté comme complet au prochain démarrage).
pub fn write_install_manifest(
    dir: &Path,
    product_id: &str,
    title: &str,
    info: &str,
    executable: Option<&Path>,
) -> Option<PathBuf> {
    if find_info_file(dir, product_id).is_some() {
        return None;
    }
    let relative = executable?
        .strip_prefix(dir)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    if relative.is_empty() {
        return None;
    }
    let mut root = serde_json::Map::new();
    root.insert("gameId".into(), serde_json::json!(product_id));
    root.insert("rootGameId".into(), serde_json::json!(product_id));
    root.insert("name".into(), serde_json::json!(title));
    if let Some(build) = build_id_from_info(info) {
        root.insert("buildId".into(), serde_json::json!(build));
    }
    root.insert(
        "playTasks".into(),
        serde_json::json!([{
            "type": "FileTask",
            "path": relative,
            "isPrimary": true,
            "category": "game"
        }]),
    );
    let path = dir.join(format!("goggame-{product_id}.info"));
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(root)).ok()?;
    let tmp = dir.join(format!(
        ".goggame-{product_id}.{}-{}.tmp",
        std::process::id(),
        crate::config::new_id()
    ));
    if std::fs::write(&tmp, text).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(path)
}

/// Ce qui empêche [`is_complete_gog_install`] d'accepter ce dossier, en clair.
fn incomplete_reason(dir: &Path, product_id: &str) -> String {
    if contains_partial_download(dir, 0) {
        return "une reprise de téléchargement gogdl est encore présente : le jeu est peut-être incomplet."
            .to_string();
    }
    let missing: Vec<String> = find_info_file(dir, product_id)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .map(|json| {
            let (required, _) = required_play_task_paths(&json);
            required
                .into_iter()
                .filter(|relative| {
                    resolve_relative(dir, relative).is_none_or(|path| !path.is_file())
                })
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if missing.is_empty() {
        "le dossier ne correspond pas au manifeste GOG attendu.".to_string()
    } else {
        format!(
            "exécutable(s) déclaré(s) mais absent(s) : {}",
            missing.join(", ")
        )
    }
}

fn folder_key(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Exécutable le plus plausible dans un dossier GOG installé : le plus court
/// chemin `.exe` sous la racine, sinon un binaire Linux portant le nom du jeu.
pub fn find_executable(root: &Path, title: &str) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
        if depth > 3 || found.len() > 40 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let path = entry.path();
            if path.is_dir() {
                // Les redistribuables, le cache et l'état gogdl ne sont jamais
                // le jeu.
                if is_installer_folder(&name)
                    || name == INSTALL_STATE_DIR
                    || name == ".gogdl-download-cache"
                {
                    continue;
                }
                walk(&path, depth + 1, found);
            } else if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    extension.eq_ignore_ascii_case("exe") || extension.is_empty()
                })
            {
                found.push(path);
            }
        }
    }
    let mut candidates = Vec::new();
    walk(root, 0, &mut candidates);
    let normalized = title.to_lowercase();
    candidates.sort_by_key(|path| path.components().count());
    let by_name = candidates.iter().find(|path| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| {
                let stem = stem.to_lowercase();
                stem.len() > 3 && (normalized.contains(&stem) || stem.contains(&normalized))
            })
    });
    by_name.cloned().or_else(|| {
        candidates
            .into_iter()
            .find(|path| path.extension().is_some())
    })
}

/// Fusionne la bibliothèque GOG rafraîchie sans perdre l'état local.
fn gog_title_key(title: &str) -> String {
    super::gog_library::clean_gog_title(title)
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Résultat d'une synchronisation de bibliothèque GOG, avec sa complétude.
#[derive(Debug, Clone)]
pub struct GogSync {
    pub games: Vec<ProviderGame>,
    /// Vrai seulement si toutes les pages de la bibliothèque ont été lues ;
    /// faux si un plafond de pages a coupé la lecture.
    pub complete: bool,
}

/// Fusionne la bibliothèque GOG rafraîchie sans perdre l'état local. La liste
/// rafraîchie fait foi (les fiches absentes sont retirées).
pub fn merge_gog(existing: &[ProviderGame], refreshed: &[ProviderGame]) -> Vec<ProviderGame> {
    merge_gog_sync(existing, refreshed, true)
}

/// Fusionne une synchronisation GOG. `complete` faux signifie que la lecture
/// de la bibliothèque a été coupée (plafond de pages) : les fiches déjà
/// connues mais absentes de la réponse sont alors conservées telles quelles
/// au lieu d'être supprimées. Une synchro complète fait foi et retire les
/// fiches absentes.
pub fn merge_gog_sync(
    existing: &[ProviderGame],
    refreshed: &[ProviderGame],
    complete: bool,
) -> Vec<ProviderGame> {
    // Index construits une seule fois (clé et titre) : la fusion reste
    // linéaire au lieu de reparcourir `existing` pour chaque fiche. Un titre
    // en double préfère la fiche installée, puis la dernière rencontrée,
    // comme l'ancien `max_by_key`.
    let mut by_key: HashMap<&ProviderGameKey, &ProviderGame> = HashMap::new();
    let mut by_title: HashMap<String, &ProviderGame> = HashMap::new();
    for previous in existing
        .iter()
        .filter(|game| game.key.provider == Provider::Gog)
    {
        by_key.entry(&previous.key).or_insert(previous);
        let title = gog_title_key(&previous.title);
        let installed = previous.install_state == InstallState::Installed;
        match by_title.get(&title) {
            Some(current) if current.install_state == InstallState::Installed && !installed => {}
            _ => {
                by_title.insert(title, previous);
            }
        }
    }
    let mut merged: Vec<ProviderGame> = existing
        .iter()
        .filter(|game| game.key.provider != Provider::Gog)
        .cloned()
        .collect();
    for incoming in refreshed {
        let mut game = incoming.clone();
        // La déduplication GOG peut garder l'identifiant de la fiche normale
        // alors que l'installation suivie appartient à l'ancienne fiche
        // « Amazon Prime » : on récupère l'état par titre en priorité.
        let previous = by_key
            .get(&incoming.key)
            .copied()
            .or_else(|| by_title.get(&gog_title_key(&incoming.title)).copied());
        if let Some(previous) = previous {
            game.custom_save_paths = previous.custom_save_paths.clone();
            game.install_language = previous.install_language.clone();
            game.install_dlcs = previous.install_dlcs.clone();
            if game.quark_game_id.is_none() {
                game.quark_game_id = previous.quark_game_id.clone();
            }
            if game.cover_url.is_none() {
                game.cover_url = previous.cover_url.clone();
            }
            if game.install_exe.is_none() {
                game.install_exe = previous.install_exe.clone();
            }
            if game.install_root.is_none() {
                game.install_root = previous.install_root.clone();
            }
            let complete = previous.install_path.as_ref().is_some_and(|path| {
                is_complete_install(path, &previous.key.product_id)
                    || (incoming.key.product_id != previous.key.product_id
                        && is_complete_install(path, &incoming.key.product_id))
            });
            if previous.install_state == InstallState::Installed && complete {
                game.install_state = InstallState::Installed;
                game.install_path = previous.install_path.clone();
            } else if matches!(
                previous.install_state,
                InstallState::Installing | InstallState::Queued
            ) {
                game.install_state = previous.install_state;
                game.install_path = previous.install_path.clone();
            }
            if game.capabilities.achievements == CapabilityState::Unknown {
                game.capabilities.achievements = previous.capabilities.achievements.clone();
            }
            if game.capabilities.cloud_saves == CapabilityState::Unknown {
                game.capabilities.cloud_saves = previous.capabilities.cloud_saves.clone();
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
            .map(|incoming| gog_title_key(&incoming.title))
            .collect();
        let mut merged_keys: HashSet<ProviderGameKey> =
            merged.iter().map(|game| game.key.clone()).collect();
        for previous in existing
            .iter()
            .filter(|game| game.key.provider == Provider::Gog)
        {
            let previous_title = gog_title_key(&previous.title);
            let represented = refreshed_keys.contains(&previous.key)
                || (!previous_title.is_empty() && refreshed_titles.contains(&previous_title));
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
    fn une_synchro_gog_ne_perd_pas_une_installation_en_cours() {
        let existing = ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: Provider::Gog,
                product_id: "123".into(),
            },
            title: "Jeu GOG".into(),
            install_state: InstallState::Installing,
            ..Default::default()
        };
        let mut refreshed = existing.clone();
        refreshed.install_state = InstallState::NotInstalled;
        let merged = merge_gog(&[existing], &[refreshed]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].install_state, InstallState::Installing);
    }

    #[test]
    fn une_synchro_gog_tronquee_conserve_les_fiches_absentes() {
        let kept = ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: Provider::Gog,
                product_id: "123".into(),
            },
            title: "Jeu GOG".into(),
            install_state: InstallState::Installed,
            last_synced: Some(10),
            ..Default::default()
        };
        let absent = ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: Provider::Gog,
                product_id: "456".into(),
            },
            title: "Autre jeu GOG".into(),
            last_synced: Some(10),
            ..Default::default()
        };
        let refreshed = vec![ProviderGame {
            last_synced: Some(20),
            install_state: InstallState::NotInstalled,
            ..kept.clone()
        }];
        let complete = merge_gog_sync(&[kept.clone(), absent.clone()], &refreshed, true);
        assert!(
            !complete.iter().any(|game| game.key == absent.key),
            "une synchro complète retire la fiche absente"
        );
        let partial = merge_gog_sync(&[kept.clone(), absent.clone()], &refreshed, false);
        let missing = partial
            .iter()
            .find(|game| game.key == absent.key)
            .expect("une synchro tronquée garde la fiche absente");
        assert_eq!(missing.last_synced, Some(10));
        assert_eq!(missing.title, "Autre jeu GOG");
        let merged_kept = partial
            .iter()
            .find(|game| game.key == kept.key)
            .expect("fiche rafraîchie");
        assert_eq!(merged_kept.last_synced, Some(20));
    }

    #[test]
    fn un_ancien_manifeste_gogdl_est_supprime_avant_une_installation() {
        let root =
            std::env::temp_dir().join(format!("quark-gogdl-manifest-{}", std::process::id()));
        let manifests = root.join("heroic_gogdl").join("manifests");
        std::fs::create_dir_all(&manifests).unwrap();
        let manifest = gogdl_manifest_path_in(&root, "2015389384");
        std::fs::write(&manifest, "{}").unwrap();
        assert_eq!(manifest, manifests.join("2015389384"));
        clear_gogdl_manifest_in(&root, "2015389384").unwrap();
        assert!(!manifest.exists());
        // Une installation neuve n'a pas de manifeste : ce n'est pas une erreur.
        clear_gogdl_manifest_in(&root, "2015389384").unwrap();
        assert!(clear_gogdl_manifest_in(&root, "../jeu").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_builds_windows_sont_lus_avant_de_lancer_gogdl() {
        assert_eq!(
            parse_windows_build_count(r#"{"total_count":5,"items":[]}"#).unwrap(),
            5
        );
        assert_eq!(
            parse_windows_build_count(r#"{"total_count":0}"#).unwrap(),
            0
        );
        assert_eq!(parse_windows_build_count("{}").unwrap(), 0);
        assert!(parse_windows_build_count("pas du json").is_err());
    }

    #[test]
    #[ignore = "nécessite le réseau GOG"]
    fn le_vrai_pack_na_pas_de_builds_et_le_jeu_en_a() {
        assert!(!has_windows_content_builds("1662043288").unwrap());
        assert!(has_windows_content_builds("2015389384").unwrap());
    }

    #[test]
    fn gogdl_install_keeps_game_id_and_destination_as_separate_arguments() {
        assert_eq!(
            GogAdapter::install_args(
                "game; $(touch x)",
                Path::new("/Games With Space"),
                "windows",
                "fr-FR",
                &["123".to_string(), "456".to_string()]
            ),
            vec![
                "download",
                "game; $(touch x)",
                "--path",
                "/Games With Space",
                "--platform",
                "windows",
                "--lang",
                "fr-FR",
                "--dlcs",
                "123,456"
            ]
        );
    }

    #[test]
    fn une_langue_invalide_retombe_sur_l_anglais_et_les_dlc_sont_nettoyes() {
        assert_eq!(
            GogAdapter::install_args(
                "1",
                Path::new("/Games"),
                "windows",
                "../fr",
                &["12 3".to_string(), "456".to_string(), "456".to_string()]
            ),
            vec![
                "download",
                "1",
                "--path",
                "/Games",
                "--platform",
                "windows",
                "--lang",
                "en-US",
                "--dlcs",
                "456"
            ]
        );
    }

    #[test]
    fn les_langues_et_les_dlc_de_gogdl_info_sont_lus_et_tarifes() {
        let info = install_info_from_json(
            r#"{"buildId":"42","folder_name":"Jeu","languages":["*","en-US","fr-FR","en-US"],
                 "size":{"*":{"disk_size":1000,"download_size":500},"fr-FR":{"disk_size":1200,"download_size":600}},
                 "dlcs":[{"id":"9","title":"Extension","size":{"*":{"disk_size":300},"fr-FR":{"disk_size":350}}}]}"#,
        )
        .unwrap();
        assert_eq!(info.folder, "Jeu");
        assert_eq!(info.languages, vec!["en-US", "fr-FR"]);
        assert_eq!(info.preferred_language(Some("fr-FR")), "fr-FR");
        assert_eq!(info.preferred_language(Some("de-DE")), "en-US");
        assert_eq!(info.size_for("fr-FR", &[]), Some(1200));
        assert_eq!(info.size_for("fr-FR", &["9".to_string()]), Some(1550));
        assert_eq!(info.size_for("de-DE", &[]), Some(1000));
        assert_eq!(info.dlcs[0].title, "Extension");
    }

    #[test]
    fn gogdl_repair_reprend_la_meme_langue_et_les_memes_dlc() {
        assert_eq!(
            GogAdapter::repair_args(
                "42",
                Path::new("/Games"),
                "windows",
                "fr-FR",
                &["9".to_string()]
            )
            .first()
            .map(String::as_str),
            Some("repair")
        );
    }

    #[test]
    fn le_build_installe_et_le_build_publie_sont_compareables() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-build-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("goggame-123.info"),
            r#"{"gameId":"123","buildId":"111"}"#,
        )
        .unwrap();
        assert_eq!(installed_build_id(&root, "123"), Some("111".to_string()));
        assert_eq!(
            build_id_from_info(r#"[INFO] lecture\n{"game":{"buildId":222}}"#),
            Some("222".to_string())
        );
        assert!(build_id_from_info("pas de json").is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn gogdl_runs_as_a_direct_binary_and_places_auth_config_first() {
        let adapter = GogAdapter::new(PathBuf::from("/private/auth config.json"));
        let command = adapter.command(GogAdapter::login_args("code"));
        assert_eq!(command.program, adapter.executable);
        assert_eq!(command.args[0], "--auth-config-path");
        assert_eq!(command.args[1], "/private/auth config.json");
        assert_eq!(command.args[2], "auth");
        assert_eq!(command.args[3], "--code");
        assert_eq!(command.args[4], "code");
        assert!(!command.discard_output);
    }

    #[cfg(unix)]
    #[test]
    fn la_connexion_gog_exige_des_jetons_ecrits_meme_avec_un_code_de_sortie_nul() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!(
            "quark-gog-login-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let auth = root.join("gogdl-auth.json");
        let adapter = GogAdapter {
            executable: root.join("gogdl"),
            auth_config: auth.clone(),
            timeout: Duration::from_secs(5),
        };

        // gogdl imprime {"error": true} et sort en 0 quand le code est refusé.
        std::fs::write(&adapter.executable, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&adapter.executable, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        assert!(adapter.login_with_code("code").is_err());

        std::fs::write(
            &adapter.executable,
            format!(
                "#!/bin/sh\nprintf '%s' '{{\"access_token\":\"a\",\"refresh_token\":\"r\"}}' > '{}'\n",
                auth.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&adapter.executable, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        assert!(adapter.login_with_code("code").is_ok());
        assert!(GogAdapter::auth_config_has_tokens(&auth));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_installation_gog_deja_presente_est_reconnue_avant_de_relancer_gogdl() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-existing-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Call of Juarez")).unwrap();
        std::fs::write(
            root.join("Call of Juarez/goggame-123.info"),
            r#"{"gameId":"123","name":"Call of Juarez: Gunslinger","playTasks":[{"type":"FileTask","path":"CoJ.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(root.join("Call of Juarez/CoJ.exe"), b"exe").unwrap();
        std::fs::create_dir_all(root.join("Autre jeu")).unwrap();
        std::fs::write(
            root.join("Autre jeu/goggame-999.info"),
            r#"{"gameId":"999"}"#,
        )
        .unwrap();
        std::fs::write(root.join("Autre jeu/autre.exe"), b"exe").unwrap();

        assert_eq!(
            existing_install_path(&root, "", "123"),
            Some(root.join("Call of Juarez"))
        );
        assert_eq!(
            existing_install_path(&root, "Call of Juarez Prime", "123"),
            Some(root.join("Call of Juarez"))
        );
        assert!(existing_install_path(&root, "", "404").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_dossier_gog_incomplet_n_est_jamais_adopte() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-incomplete-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Call of Juarez");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("goggame-123.info"), r#"{"gameId":"123"#).unwrap();
        std::fs::write(game.join("CoJ.exe"), b"exe").unwrap();
        assert!(existing_install_path(&root, "", "123").is_none());

        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[]}"#,
        )
        .unwrap();
        assert!(existing_install_path(&root, "", "123").is_none());
        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"type":"FileTask","path":"CoJ.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(game.join(".gogdl-resume"), b"resume").unwrap();
        assert!(existing_install_path(&root, "", "123").is_none());

        std::fs::remove_file(game.join(".gogdl-resume")).unwrap();
        std::fs::write(game.join("goggame-123.info.download"), b"partial").unwrap();
        assert!(existing_install_path(&root, "", "123").is_none());

        std::fs::remove_file(game.join("goggame-123.info.download")).unwrap();
        std::fs::remove_file(game.join("CoJ.exe")).unwrap();
        std::fs::create_dir_all(game.join("__redist")).unwrap();
        std::fs::write(game.join("__redist/setup.exe"), b"redist").unwrap();
        assert!(existing_install_path(&root, "", "123").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_echec_de_disque_gogdl_est_explique_sans_tuple_de_taille() {
        let output = CommandOutput {
            stdout: "(4.631216532550752, 'GB') 4972730887\n\
                     Unable to proceed, Not enough disk space\n"
                .to_string(),
            stderr: String::new(),
            exit_code: Some(2),
        };
        let hint = install_failure_hint(&output);
        assert!(hint.contains("espace disque insuffisant"), "{hint}");
        assert!(!hint.contains("4.631216532550752"), "{hint}");
    }

    #[test]
    fn le_dossier_reel_est_retrouve_meme_si_gogdl_a_change_son_nom() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-install-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Call of Juarez")).unwrap();
        std::fs::write(
            root.join("Call of Juarez/goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"type":"FileTask","path":"CoJ.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(root.join("Call of Juarez/CoJ.exe"), b"exe").unwrap();
        // Un autre jeu installé à côté ne doit jamais être choisi.
        std::fs::create_dir_all(root.join("Autre jeu")).unwrap();
        std::fs::write(
            root.join("Autre jeu/goggame-999.info"),
            r#"{"gameId":"999","playTasks":[{"type":"FileTask","path":"autre.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(root.join("Autre jeu/autre.exe"), b"exe").unwrap();
        let found = resolve_install_path(&root, "Call of Juarez Prime", "123").unwrap();
        assert_eq!(found, root.join("Call of Juarez"));
        assert_eq!(
            resolve_install_path(&root, "Call of Juarez", "123").unwrap(),
            root.join("Call of Juarez")
        );
        assert!(resolve_install_path(&root, "Call of Juarez", "404").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-{name}-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn write_install_state(dir: &Path, product_id: &str) {
        let state = dir.join(".gogdl-quarked");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join("state.json"),
            format!(
                r#"{{"product_id":"{product_id}","build_id":"42","files":["jeu.exe"],"support_files":[]}}"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn un_jeu_installe_garde_son_dossier_meme_si_une_tache_secondaire_manque() {
        // gogdl sort en 0 mais `--skip-dlcs` ou une variante de langue laisse
        // un exécutable secondaire absent : l'installation ne doit pas être
        // perdue pour autant.
        let root = temp_root("partiel");
        let game = root.join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[
                {"type":"FileTask","isPrimary":true,"category":"game","path":"jeu.exe"},
                {"type":"FileTask","category":"game","path":"jeu_dx8.exe"}
            ]}"#,
        )
        .unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();

        assert!(!is_complete_install(&game, "123"));
        let (path, reason) = resolve_install_path_after_install(&root, "Jeu", "123").unwrap();
        assert_eq!(path, game);
        let reason = reason.expect("la raison du contrôle partiel est expliquée");
        assert!(reason.contains("jeu_dx8.exe"), "{reason}");
        assert_eq!(
            find_install_folder(&root, "", "123").unwrap(),
            game,
            "le dossier reste identifiable par son manifeste"
        );
    }

    #[test]
    fn le_cache_gogdl_d_une_installation_reussie_ne_bloque_pas_le_dossier() {
        // Python gogdl laisse `.gogdl-download-cache` après une installation
        // réussie. Ce n'est pas une reprise : le refuser faisait échouer chaque
        // téléchargement avec « gogdl a terminé sans dossier d'installation
        // complet ».
        let root = temp_root("cache-gogdl");
        let game = root.join("Jeu");
        std::fs::create_dir_all(game.join(".gogdl-download-cache")).unwrap();
        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"type":"FileTask","isPrimary":true,"category":"game","path":"jeu.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();

        assert!(is_complete_install(&game, "123"));
        let (path, reason) = resolve_install_path_after_install(&root, "Jeu", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_dossier_imbrique_est_retrouve_meme_avec_d_autres_jeux() {
        let root = temp_root("imbrique");
        let game = root.join("Pack").join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        // Un autre jeu complet à côté ne doit pas masquer le dossier imbriqué.
        let other = root.join("Autre jeu");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(
            other.join("goggame-999.info"),
            r#"{"gameId":"999","playTasks":[{"type":"FileTask","path":"autre.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(other.join("autre.exe"), b"exe").unwrap();

        let (path, reason) = resolve_install_path_after_install(&root, "Pack/Jeu", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_indice_imbrique_choisit_toujours_le_bon_niveau() {
        // Indice simple, destination vide.
        let root = temp_root("indice-simple");
        let game = root.join("Cyber Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        let (path, reason) =
            resolve_install_path_after_install(&root, "Cyber Game", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());

        // Indice simple, avec d'autres jeux dans la destination.
        let root = temp_root("indice-simple-voisins");
        let game = root.join("Cyber Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        let other = root.join("Autre jeu");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("autre.exe"), b"exe").unwrap();
        let (path, reason) =
            resolve_install_path_after_install(&root, "Cyber Game", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());

        // Indice imbriqué, avec d'autres jeux dans la destination.
        let root = temp_root("indice-imbrique-voisins");
        let game = root.join("Editeur").join("Cyber Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        let other = root.join("Autre jeu");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("autre.exe"), b"exe").unwrap();
        let (path, reason) =
            resolve_install_path_after_install(&root, "Editeur/Cyber Game", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());

        // Indice imbriqué, destination vide : jamais le dossier `Editeur`.
        let root = temp_root("indice-imbrique-vide");
        let game = root.join("Editeur").join("Cyber Game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        let (path, reason) =
            resolve_install_path_after_install(&root, "Editeur/Cyber Game", "123").unwrap();
        assert_eq!(path, game);
        assert_ne!(path, root.join("Editeur"));
        assert!(reason.is_none());
    }

    #[test]
    fn un_etat_gogdl_prouve_une_installation_malgre_un_ancien_marqueur() {
        let root = temp_root("etat-marqueur");
        let game = root.join("Editeur").join("Cyber Game");
        std::fs::create_dir_all(&game).unwrap();
        write_install_state(&game, "123");
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        std::fs::write(game.join(".gogdl-resume"), b"ancien").unwrap();

        // gogdl a terminé : l'état écrit en dernier prouve que le marqueur est
        // périmé. Le dossier complet ne doit plus être refusé.
        let (path, reason) =
            resolve_install_path_after_install(&root, "Editeur/Cyber Game", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());

        // Quark écrit le manifeste, puis supprime le marqueur pour que le
        // prochain démarrage reconnaisse aussi le jeu.
        let info = r#"{"buildId":"42","folder_name":"Editeur/Cyber Game"}"#;
        assert!(
            write_install_manifest(
                &game,
                "123",
                "Cyber Game",
                info,
                Some(&game.join("jeu.exe"))
            )
            .is_some()
        );
        clear_stale_gogdl_resume(&game);
        assert!(!game.join(".gogdl-resume").exists());
        assert!(is_complete_install(&game, "123"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn l_executable_du_jeu_n_est_pas_pris_dans_les_support_files() {
        let root = temp_root("exe-support");
        std::fs::create_dir_all(root.join("gog-support")).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("gog-support/game.exe"), b"redist").unwrap();
        std::fs::write(root.join("bin/launcher.exe"), b"jeu").unwrap();

        assert_eq!(
            find_executable(&root, "Game"),
            Some(root.join("bin/launcher.exe"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_etat_seul_ne_prouve_pas_une_installation() {
        let root = temp_root("etat-seul");
        let game = root.join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        write_install_state(&game, "123");

        assert!(!folder_ok(&game, Some("123")));
        assert!(resolve_install_path_after_install(&root, "Jeu", "123").is_err());

        // Un marqueur de reprise n'est pas un fichier de jeu non plus.
        std::fs::write(game.join(".gogdl-resume"), b"reprise").unwrap();
        assert!(!folder_ok(&game, Some("123")));
        assert!(resolve_install_path_after_install(&root, "Jeu", "123").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_manifeste_est_garde_pour_une_mise_a_jour_d_un_dossier_present() {
        let root = temp_root("manifeste-update");
        assert!(!should_clear_install_manifest(true, Some(&root)));
        assert!(should_clear_install_manifest(
            true,
            Some(&root.join("dossier-absent"))
        ));
        assert!(should_clear_install_manifest(false, Some(&root)));
        assert!(should_clear_install_manifest(false, None));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_etat_gogdl_retrouve_un_dossier_imbrique_renomme() {
        let root = temp_root("etat-renomme");
        let game = root.join("Editeur").join("Cyber Game");
        std::fs::create_dir_all(&game).unwrap();
        write_install_state(&game, "123");
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();

        // Un autre jeu complet à côté ne doit jamais être choisi à la place.
        let other = root.join("Autre jeu");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(
            other.join("goggame-999.info"),
            r#"{"gameId":"999","playTasks":[{"type":"FileTask","path":"autre.exe"}]}"#,
        )
        .unwrap();
        std::fs::write(other.join("autre.exe"), b"exe").unwrap();

        let (path, reason) =
            resolve_install_path_after_install(&root, "Editeur/nom publie different", "123")
                .unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_indice_avec_deux_points_et_des_niveaux_profonds_reste_utilisable() {
        let root = temp_root("indice-profond");
        let game = root.join("Studio: Games").join("A/B/C/D");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();

        let (path, reason) =
            resolve_install_path_after_install(&root, "Studio: Games//./A/B/C/D", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_indice_imbrique_absent_ne_retombe_pas_sur_le_parent() {
        let root = temp_root("indice-imbrique-absent");
        let parent = root.join("Editeur");
        std::fs::create_dir_all(&parent).unwrap();
        std::fs::write(parent.join("lisez-moi.txt"), b"x").unwrap();
        assert_eq!(
            resolve_install_path_after_install(&root, "Editeur/Cyber Game", "123").unwrap_err(),
            "gogdl a terminé sans dossier d'installation complet."
        );
        assert_eq!(install_folder_with(&root, "Editeur/Cyber Game", None), None);
    }

    #[test]
    fn les_indices_de_dossier_invalides_sont_ignores_sans_panique() {
        let root = temp_root("indice-invalide");
        assert_eq!(hint_path(&root, ""), None);
        assert_eq!(hint_path(&root, ".."), None);
        assert_eq!(hint_path(&root, "../Jeu"), None);
        assert_eq!(hint_path(&root, "/tmp/Jeu"), None);
        assert_eq!(hint_path(&root, "C:/Jeu"), None);
        // gogdl accepte les niveaux profonds, les composants vides, `.` et les
        // deux-points dans un nom : Quark doit lire le même chemin.
        assert_eq!(hint_path(&root, "1/2/3/4/5"), Some(root.join("1/2/3/4/5")));
        assert_eq!(
            hint_path(&root, "Editeur//./Cyber Game"),
            Some(root.join("Editeur").join("Cyber Game"))
        );
        assert_eq!(
            hint_path(&root, "Studio: Games/Jeu"),
            Some(root.join("Studio: Games").join("Jeu"))
        );
        assert_eq!(
            hint_path(&root, r"Editeur\Cyber Game"),
            Some(root.join("Editeur").join("Cyber Game"))
        );

        // Un indice invalide est traité comme absent : le repli reste permis.
        let game = root.join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        assert_eq!(install_folder_with(&root, "..", None), Some(game.clone()));
        assert_eq!(install_folder_with(&root, "/tmp/Jeu", None), Some(game));
    }

    #[test]
    fn les_marqueurs_de_reprise_refusent_toujours_le_dossier() {
        for marker in [".gogdl-resume", "goggame-123.info.download"] {
            let root = temp_root(&format!("reprise-{}", marker.replace('.', "-")));
            let game = root.join("Editeur").join("Cyber Game");
            std::fs::create_dir_all(&game).unwrap();
            std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
            std::fs::write(game.join(marker), b"reprise").unwrap();
            assert!(!folder_ok(&game, None), "{marker}");
            assert!(
                resolve_install_path_after_install(&root, "Editeur/Cyber Game", "123").is_err(),
                "{marker}"
            );
        }
    }

    #[test]
    fn le_dossier_d_etat_de_gogdl_quarked_ne_rend_pas_le_jeu_partiel() {
        let root = temp_root("etat-gogdl-quarked");
        let game = root.join("Editeur").join("Cyber Game");
        std::fs::create_dir_all(game.join(".gogdl-quarked")).unwrap();
        std::fs::write(game.join(".gogdl-quarked/state.json"), b"{}").unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        assert!(folder_ok(&game, None));
        let (path, reason) =
            resolve_install_path_after_install(&root, "Editeur/Cyber Game", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
    }

    #[test]
    fn le_journal_d_installation_gog_masque_les_jetons() {
        let root = temp_root("journal-gog");
        std::fs::create_dir_all(root.join("Editeur")).unwrap();
        let output = CommandOutput {
            stdout: format!("{} access_token: secret-123", "x".repeat(300)),
            stderr: "refresh_token: secret-456".to_string(),
            exit_code: Some(0),
        };
        let text = install_diagnostics_text(&root, r"Editeur\Cyber Game", &output);
        assert!(text.contains("Indice : Editeur\\Cyber Game"));
        assert!(text.contains("Dossier attendu :"));
        assert!(text.contains("Sous-dossiers : Editeur"));
        assert!(!text.contains("secret-123"));
        assert!(!text.contains("secret-456"));
        assert!(!text.contains("access_token"));
    }

    #[test]
    fn un_dossier_gogdl_sans_manifeste_est_accepte_puis_complete_par_quark() {
        let root = temp_root("sans-manifeste");
        let game = root.join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("jeu.exe"), b"exe").unwrap();
        // Avant l'installation, un dossier sans manifeste n'est jamais adopté.
        assert!(existing_install_path(&root, "Jeu", "123").is_none());
        // gogdl 1.x sort en 0 sans écrire goggame-<id>.info : le dossier est
        // accepté, sans faux avertissement sur un manifeste absent.
        let (path, reason) = resolve_install_path_after_install(&root, "Jeu", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
        // Quark écrit le manifeste manquant pour les mises à jour.
        let info = r#"{"buildId":"42","folder_name":"Jeu"}"#;
        assert!(
            write_install_manifest(&game, "123", "Jeu", info, Some(&game.join("jeu.exe")))
                .is_some()
        );
        assert!(is_complete_install(&game, "123"));
        assert_eq!(installed_build_id(&game, "123").as_deref(), Some("42"));
        let leftovers: Vec<String> = std::fs::read_dir(&game)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".goggame") && name.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_taille_gog_prend_le_maximum_et_ne_somme_pas_les_langues() {
        // Sortie réelle de `gogdl info`, encadrée par les lignes de journal.
        let output = "[INFO] Reading manifest\n\
                      {\"buildId\": \"42\", \"folder_name\": \"Test Game\", \"size\": {\"*\": {\"download_size\": 1000, \"disk_size\": 4000}, \"en-US\": {\"download_size\": 500, \"disk_size\": 1000}}}\n\
                      [INFO] Finished";
        // Le dépôt `en-US` recouvre `*` : 4000, pas 5000.
        assert_eq!(install_size_from_info(output), Some(4000));
        // `install_size` est prioritaire sur le bloc `size`.
        let with_install_size = r#"{"install_size": 6442450944, "size":{"*":{"disk_size":4000}}}"#;
        assert_eq!(
            install_size_from_info(with_install_size),
            Some(6_442_450_944)
        );
        // Les tailles de fichiers de `files` et `dlcs` ne servent pas.
        let files =
            r#"{"size":{"*":{"disk_size":44}},"files":[{"size":203}],"dlcs":[{"size":999999}]}"#;
        assert_eq!(install_size_from_info(files), Some(44));
    }

    #[test]
    fn le_dossier_est_lu_meme_entoure_de_journaux_gogdl() {
        // gogdl 1.4 écrit le JSON au milieu de lignes de journal : l'ancien
        // `from_str` sur toute la sortie échouait avec « réponse illisible ».
        let output = "[INFO] Getting Dependencies repository {\"repository_manifest\": \"x\"}\n\
                      [API] INFO: reading manifest\n\
                      {\"size\": {\"*\": {\"download_size\": 42}}, \"folder_name\": \"Call of Juarez Gunslinger\", \"buildId\": \"7\"}\n\
                      [INFO] Finished";
        assert_eq!(
            folder_from_info(output).unwrap(),
            "Call of Juarez Gunslinger"
        );
        assert_eq!(
            folder_from_info(r#"{"folder_name":"Pack/Jeu"}"#).unwrap(),
            "Pack/Jeu"
        );
        assert_eq!(
            folder_from_info(r#"{"folder_name":"Pack//./Jeu"}"#).unwrap(),
            "Pack/Jeu"
        );
        assert!(folder_from_info(r#"{"folder_name":"../Jeu"}"#).is_err());
        assert!(folder_from_info("[INFO] aucune réponse").is_err());
    }

    #[test]
    fn la_page_de_connexion_gog_est_l_url_officielle_du_client_public() {
        assert!(LOGIN_URL.starts_with("https://auth.gog.com/auth?client_id=46899977096215655"));
        assert!(LOGIN_URL.contains("response_type=code"));
    }

    #[test]
    fn un_manifeste_incomplet_ne_prouve_jamais_une_installation() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-declared-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Jeu");
        std::fs::create_dir_all(game.join("__redist")).unwrap();
        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"type":"FileTask","path":"Bin/Game.EXE"}]}"#,
        )
        .unwrap();
        // Un installeur et un redistribuable ne remplacent pas le jeu.
        std::fs::write(game.join("setup.exe"), b"exe").unwrap();
        std::fs::write(game.join("__redist/vcredist.exe"), b"exe").unwrap();
        assert!(!is_complete_install(&game, "123"));
        assert!(resolve_install_path(&root, "Jeu", "123").is_none());
        assert!(existing_install_path(&root, "Jeu", "123").is_none());

        // Le chemin déclaré existe, avec une casse différente : c'est complet.
        std::fs::create_dir_all(game.join("bin")).unwrap();
        std::fs::write(game.join("bin/Game.EXE"), b"exe").unwrap();
        assert!(is_complete_install(&game, "123"));
        assert_eq!(
            resolve_install_path(&root, "Jeu", "123"),
            Some(game.clone())
        );

        // Une tâche qui pointe vers un redistribuable ne suffit pas.
        std::fs::remove_file(game.join("bin/Game.EXE")).unwrap();
        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"type":"FileTask","path":"__redist/vcredist.exe"}]}"#,
        )
        .unwrap();
        assert!(!is_complete_install(&game, "123"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_manifeste_nomme_avec_le_root_game_id_reste_reconnu() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-root-id-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Pack");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Game.exe"), b"exe").unwrap();
        std::fs::write(
            game.join("goggame-999.info"),
            r#"{"gameId":"999","rootGameId":"123","playTasks":[{"type":"FileTask","path":"Game.exe","isPrimary":true}]}"#,
        )
        .unwrap();
        assert!(is_complete_install(&game, "123"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_manifeste_dans_un_sous_dossier_reste_retrouve() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-nested-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("Pack").join("Jeu");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Game.exe"), b"exe").unwrap();
        std::fs::write(
            game.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"type":"FileTask","path":"Game.exe","isPrimary":true}]}"#,
        )
        .unwrap();
        assert_eq!(find_install_folder(&root, "", "123").unwrap(), game);
        let (path, reason) = resolve_install_path_after_install(&root, "Pack/Jeu", "123").unwrap();
        assert_eq!(path, game);
        assert!(reason.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn les_manifestes_reels_multi_playtasks_adoptent_les_executables_obligatoires() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-real-tasks-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);

        // Beneath a Steel Sky : ScummVM est la tâche primaire ; le manuel, la
        // carte de référence et le support sont optionnels.
        let bss = root.join("Beneath a Steel Sky");
        std::fs::create_dir_all(bss.join("ScummVM")).unwrap();
        std::fs::write(
            bss.join("goggame-1207658695.info"),
            r#"{
                "gameId": "1207658695",
                "name": "Beneath a Steel Sky",
                "playTasks": [
                    {"arguments": "-c \"beneath.ini\" beneath", "category": "game", "isPrimary": true, "languages": ["*"], "name": "Beneath a Steel Sky", "path": "ScummVM\\scummvm.exe", "type": "FileTask", "workingDir": "ScummVM"},
                    {"category": "document", "languages": ["*"], "name": "Manual", "path": "Manual.pdf", "type": "FileTask"},
                    {"category": "document", "languages": ["*"], "link": "gog.com/support/beneath_a_steel_sky", "name": "Support", "type": "URLTask"},
                    {"category": "document", "languages": ["*"], "name": "Reference card", "path": "Reference.pdf", "type": "FileTask"}
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(bss.join("ScummVM/scummvm.exe"), b"exe").unwrap();
        assert!(is_complete_install(&bss, "1207658695"));
        assert_eq!(
            resolve_install_path(&root, "Beneath a Steel Sky", "1207658695"),
            Some(bss.clone())
        );
        // Les manuels absents ne comptent pas, mais la tâche primaire si.
        std::fs::remove_file(bss.join("ScummVM/scummvm.exe")).unwrap();
        std::fs::write(bss.join("Manual.pdf"), b"pdf").unwrap();
        std::fs::write(bss.join("Reference.pdf"), b"pdf").unwrap();
        assert!(!is_complete_install(&bss, "1207658695"));

        // Trails in the Sky SC : le DX9 est primaire, le DX8 est une seconde
        // tâche `game` ; les outils de configuration sont optionnels.
        let trails = root.join("Trails in the Sky SC");
        std::fs::create_dir_all(&trails).unwrap();
        std::fs::write(
            trails.join("goggame-1444826419.info"),
            r#"{
                "gameId": "1444826419",
                "name": "The Legend of Heroes: Trails in the Sky SC",
                "playTasks": [
                    {"category": "game", "isPrimary": true, "languages": ["en-US"], "name": "The Legend of Heroes: Trails in the Sky SC", "path": "ed6_win2_DX9.exe", "type": "FileTask"},
                    {"category": "launcher", "languages": ["en-US"], "name": "Configuration Tool", "path": "Config2_DX9.exe", "type": "FileTask"},
                    {"category": "game", "isHidden": true, "languages": ["en-US"], "name": "Configuration Tool - launcher process", "path": "ed6_win2_DX9.exe", "type": "FileTask"},
                    {"category": "game", "languages": ["en-US"], "name": "DirectX 8 Version", "path": "ed6_win2.exe", "type": "FileTask"},
                    {"category": "launcher", "languages": ["en-US"], "name": "Configuration Tool (DX8)", "path": "Config2.exe", "type": "FileTask"}
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(trails.join("ed6_win2_DX9.exe"), b"exe").unwrap();
        std::fs::write(trails.join("ed6_win2.exe"), b"exe").unwrap();
        assert!(is_complete_install(&trails, "1444826419"));
        // La variante DX8 est un exécutable de jeu : son absence doit bloquer,
        // même si l'outil de configuration vient d'être ajouté.
        std::fs::remove_file(trails.join("ed6_win2.exe")).unwrap();
        std::fs::write(trails.join("Config2_DX9.exe"), b"exe").unwrap();
        assert!(!is_complete_install(&trails, "1444826419"));

        // Prison Architect : la tâche primaire est le lanceur, le vrai jeu est
        // une tâche cachée `game` ; les deux sont nécessaires.
        let prison = root.join("Prison Architect");
        std::fs::create_dir_all(prison.join("Launcher")).unwrap();
        std::fs::write(
            prison.join("goggame-1444483811.info"),
            r#"{
                "gameId": "1444483811",
                "name": "Prison Architect",
                "playTasks": [
                    {"category": "launcher", "isPrimary": true, "path": "Launcher/dowser.exe", "type": "FileTask"},
                    {"category": "game", "isHidden": true, "path": "Prison Architect64.exe", "type": "FileTask"}
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(prison.join("Launcher/dowser.exe"), b"exe").unwrap();
        std::fs::write(prison.join("Prison Architect64.exe"), b"exe").unwrap();
        assert!(is_complete_install(&prison, "1444483811"));
        std::fs::remove_file(prison.join("Prison Architect64.exe")).unwrap();
        assert!(!is_complete_install(&prison, "1444483811"));

        // The Witcher 3 : chemin Windows à doubles séparateurs et URLTask.
        // Un ancien manifeste sans tâche primaire ni catégorie : tous les
        // chemins non documentaires comptent, pas seulement le premier.
        let legacy = root.join("Ancien manifeste");
        std::fs::create_dir_all(legacy.join("Game")).unwrap();
        std::fs::write(
            legacy.join("goggame-123.info"),
            r#"{
                "gameId": "123",
                "playTasks": [
                    {"type": "FileTask", "path": "setup.exe"},
                    {"type": "FileTask", "path": "Game/game.exe"},
                    {"category": "document", "type": "FileTask", "path": "Manual.pdf"}
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(legacy.join("setup.exe"), b"exe").unwrap();
        assert!(!is_complete_install(&legacy, "123"));
        std::fs::write(legacy.join("Game/game.exe"), b"exe").unwrap();
        assert!(is_complete_install(&legacy, "123"));
        std::fs::remove_file(legacy.join("Game/game.exe")).unwrap();
        std::fs::write(legacy.join("Manual.pdf"), b"pdf").unwrap();
        assert!(!is_complete_install(&legacy, "123"));
        // Un manifeste qui ne déclare qu'un document ne prouve pas le jeu.
        std::fs::write(
            legacy.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"category":"document","type":"FileTask","path":"Manual.pdf"}]}"#,
        )
        .unwrap();
        assert!(!is_complete_install(&legacy, "123"));

        // The Witcher 3 : chemin Windows à doubles séparateurs et URLTask.
        let witcher = root.join("The Witcher 3");
        std::fs::create_dir_all(witcher.join("bin/x64")).unwrap();
        std::fs::write(
            witcher.join("goggame-1495134320.info"),
            r#"{
                "gameId": "1495134320",
                "name": "The Witcher 3: Wild Hunt - Game of the Year Edition",
                "playTasks": [
                    {"category": "game", "isPrimary": true, "languages": ["*"], "name": "The Witcher 3", "path": "bin//x64//witcher3.exe", "type": "FileTask", "workingDir": "bin//x64"},
                    {"languages": ["*"], "link": "gog.com/en/support/the_witcher_3_wild_hunt", "name": "Support", "type": "URLTask"}
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(witcher.join("bin/x64/witcher3.exe"), b"exe").unwrap();
        assert!(is_complete_install(&witcher, "1495134320"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_synchro_gog_ne_marque_pas_installe_un_dossier_incomplet() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-merge-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let game_dir = root.join("Jeu");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(
            game_dir.join("goggame-123.info"),
            r#"{"gameId":"123","playTasks":[{"path":"game.exe"}]}"#,
        )
        .unwrap();
        let existing = ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: Provider::Gog,
                product_id: "123".into(),
            },
            title: "Jeu".into(),
            install_state: InstallState::Installed,
            install_path: Some(game_dir.clone()),
            ..Default::default()
        };
        let refreshed = ProviderGame {
            key: existing.key.clone(),
            title: "Jeu".into(),
            install_state: InstallState::NotInstalled,
            ..Default::default()
        };
        let merged = merge_gog(
            std::slice::from_ref(&existing),
            std::slice::from_ref(&refreshed),
        );
        assert_eq!(merged[0].install_state, InstallState::NotInstalled);
        assert!(merged[0].install_path.is_none());

        std::fs::write(game_dir.join("game.exe"), b"exe").unwrap();
        let merged = merge_gog(
            std::slice::from_ref(&existing),
            std::slice::from_ref(&refreshed),
        );
        assert_eq!(merged[0].install_state, InstallState::Installed);
        assert_eq!(merged[0].install_path.as_deref(), Some(game_dir.as_path()));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Faux gogdl : `info` publie le dossier, `download` suit le mode écrit
    /// par le test. Le script vérifie lui-même le manifeste gogdl, ce qui
    /// prouve que Quark l'a effacé ou gardé au bon moment.
    #[cfg(unix)]
    fn fake_gogdl(root: &Path, destination: &Path, config: &Path) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let tool = root.join("gogdl-factice");
        let log = root.join("gogdl-appels.log");
        let mode = root.join("gogdl-mode");
        let manifest = gogdl_manifest_path_in(config, "123");
        let script = format!(
            r#"#!/bin/sh
printf '%s\n' "$@" >> "{log}"
for arg in "$@"; do
  [ "$arg" = "info" ] && info=1
done
if [ "$info" = "1" ]; then
  echo '{{"buildId":"42","folder_name":"Jeu test","size":{{"*":{{"disk_size":1000}}}}}}'
  exit 0
fi
mode=$(cat "{mode}" 2>/dev/null || echo installation)
case "$mode" in
  echec) echo "erreur de test gogdl" >&2; exit 7 ;;
  vide) echo "Nothing to do"; exit 0 ;;
  mise-a-jour)
    [ -f "{manifest}" ] || {{ echo "manifeste absent en mise a jour" >&2; exit 8; }}
    ;;
  installation)
    [ ! -f "{manifest}" ] || {{ echo "ancien manifeste encore present" >&2; exit 9; }}
    ;;
  partiel) ;;
esac
mkdir -p "{game}"
echo jeu > "{game}/jeu.exe"
mkdir -p "{game}/.gogdl-quarked"
echo '{{"product_id":"123","build_id":"42"}}' > "{game}/.gogdl-quarked/state.json"
if [ "$mode" = "partiel" ]; then
  echo '{{"gameId":"123","playTasks":[{{"type":"FileTask","isPrimary":true,"category":"game","path":"jeu.exe"}},{{"type":"FileTask","category":"game","path":"jeu_dx8.exe"}}]}}' > "{game}/goggame-123.info"
fi
mkdir -p "$(dirname "{manifest}")"
echo '{{"build_id":"42"}}' > "{manifest}"
echo "= Progress: 100.00 10/10"
exit 0
"#,
            log = log.display(),
            mode = mode.display(),
            manifest = manifest.display(),
            game = destination.join("Jeu test").display(),
        );
        std::fs::write(&tool, script).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        (tool, log)
    }

    #[cfg(unix)]
    #[test]
    fn le_parcours_gog_complet_fonctionne_avec_un_faux_gogdl() {
        use std::sync::atomic::AtomicBool;
        use std::sync::{Arc, Mutex};

        let root = temp_root("parcours-complet");
        let destination = root.join("jeux");
        let config = root.join("config");
        std::fs::create_dir_all(&destination).unwrap();
        std::fs::create_dir_all(&config).unwrap();
        let (tool, log) = fake_gogdl(&root, &destination, &config);
        let adapter = GogAdapter {
            executable: tool,
            auth_config: root.join("auth.json"),
            timeout: Duration::from_secs(30),
        };
        let diagnostics = root.join("gog-install.log");
        let record = ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: Provider::Gog,
                product_id: "123".into(),
            },
            title: "Jeu test".into(),
            ..Default::default()
        };
        let progress = Arc::new(Mutex::new(InstallProgress::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let run = |mode: &str, record: &ProviderGame, update: bool, destination: &Path| {
            std::fs::write(root.join("gogdl-mode"), mode).unwrap();
            install_game(
                GogInstallRequest {
                    adapter: &adapter,
                    destination,
                    gogdl_config: &config,
                    diagnostics: &diagnostics,
                    record,
                    update,
                    language: "fr-FR",
                    dlcs: &[],
                },
                progress.clone(),
                cancel.clone(),
            )
        };

        // 1. Installation neuve : gogdl sort en erreur, rien n'est créé.
        let error = run("echec", &record, false, &destination).unwrap_err();
        assert!(error.starts_with("gogdl a échoué :"), "{error}");
        assert!(error.contains("erreur de test gogdl"), "{error}");
        assert!(!destination.join("Jeu test").exists());
        assert!(diagnostics.is_file());

        // 2. Nouvelle tentative après l'échec : un ancien manifeste traîne.
        //    Quark doit l'effacer, sinon le faux gogdl sort en 9.
        let manifest = gogdl_manifest_path_in(&config, "123");
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(&manifest, b"ancien").unwrap();
        let (installed, incomplete) = run("installation", &record, false, &destination).unwrap();
        let game = destination.join("Jeu test");
        assert!(incomplete.is_none());
        assert_eq!(installed.install_path.as_deref(), Some(game.as_path()));
        assert_eq!(installed.install_state, InstallState::Installed);
        assert!(game.join("jeu.exe").is_file());
        assert!(game.join("goggame-123.info").is_file());
        // Le faux gogdl recrée son manifeste après le téléchargement ; le
        // script aurait refusé de démarrer si Quark ne l'avait pas effacé.
        assert!(manifest.is_file());
        let calls = std::fs::read_to_string(&log).unwrap();
        assert!(calls.contains("download"));
        assert!(calls.contains("--path"));

        // 3. Mise à jour : le manifeste gogdl reste, le dossier est réutilisé.
        let update_record = ProviderGame {
            install_path: Some(game.clone()),
            install_state: InstallState::Installed,
            ..record.clone()
        };
        let (updated, incomplete) = run("mise-a-jour", &update_record, true, &destination).unwrap();
        assert!(incomplete.is_none());
        assert_eq!(updated.install_path.as_deref(), Some(game.as_path()));
        assert!(manifest.is_file());
        assert!(game.join("goggame-123.info").is_file());

        // 4. Sortie 0 sans dossier : le message historique reste exact.
        let empty = root.join("vide");
        std::fs::create_dir_all(&empty).unwrap();
        let error = run("vide", &record, false, &empty).unwrap_err();
        assert_eq!(
            error,
            "gogdl a terminé sans dossier d'installation complet."
        );

        // 5. Dossier accepté mais incomplet : la raison remonte à l'interface.
        let (partial, reason) = run("partiel", &record, false, &destination).unwrap();
        assert_eq!(partial.install_path.as_deref(), Some(game.as_path()));
        let reason = reason.expect("la raison du dossier incomplet est remontée");
        assert!(reason.contains("jeu_dx8.exe"), "{reason}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
