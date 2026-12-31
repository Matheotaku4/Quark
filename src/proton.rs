//! Détection des runtimes Proton et construction de la commande de lancement.

use crate::config::{AnticheatMode, Game, ProtonMode, Settings, WineSync};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Nature d'un runtime détecté.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    /// Un vrai Proton (compatibilité générale).
    Proton,
    /// Runtime fourni par Steam pour BattlEye / EasyAntiCheat.
    AntiCheat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtonRuntime {
    /// Clé stable (nom du dossier), utilisée dans la config.
    pub key: String,
    pub name: String,
    pub version: Option<String>,
    /// Script `proton` du runtime.
    pub path: PathBuf,
    /// Racine Steam à passer dans STEAM_COMPAT_CLIENT_INSTALL_PATH.
    pub steam_root: PathBuf,
    pub kind: RuntimeKind,
    /// Vrai si le dossier contient le script `proton`. Les runtimes
    /// anti-triche de Steam n'en ont pas : ils ne se lancent pas, ils se
    /// déclarent à Proton par une variable d'environnement (voir
    /// [`anticheat_env_name`]).
    pub has_proton_script: bool,
}

impl ProtonRuntime {
    pub fn label(&self) -> String {
        let base = match self.version.as_ref().filter(|v| !v.is_empty()) {
            Some(v) => format!("{} · {}", self.name, v),
            None => self.name.clone(),
        };
        match self.kind {
            RuntimeKind::Proton => base,
            RuntimeKind::AntiCheat => format!("{base} · anti-triche"),
        }
    }

    /// Dossier du runtime. `path` pointe sur le script `proton` pour un Proton
    /// lançable, sur le dossier lui-même pour un runtime anti-triche.
    pub fn dir(&self) -> PathBuf {
        if self.has_proton_script {
            self.path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.path.clone())
        } else {
            self.path.clone()
        }
    }
}

/// Variable que Proton lit pour trouver un runtime anti-triche :
/// `PROTON_BATTLEYE_RUNTIME` ou `PROTON_EAC_RUNTIME`. C'est le mécanisme
/// officiel de Proton pour ces dossiers, qui ne contiennent pas de script
/// `proton` et ne peuvent donc pas être lancés directement.
pub fn anticheat_env_name(keyword: &str) -> &'static str {
    if anticheat_family(keyword) == Some("battleye") {
        "PROTON_BATTLEYE_RUNTIME"
    } else {
        "PROTON_EAC_RUNTIME"
    }
}

pub fn steam_root_candidates() -> Vec<PathBuf> {
    let h = crate::config::home_dir();
    vec![
        h.join(".steam/steam"),
        h.join(".steam/root"),
        h.join(".local/share/Steam"),
        h.join(".var/app/com.valvesoftware.Steam/data/Steam"),
        h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        h.join("snap/steam/common/.local/share/Steam"),
    ]
}

/// Première racine Steam plausible (contient `steamapps` ou `compatibilitytools.d`).
pub fn steam_root() -> Option<PathBuf> {
    steam_root_candidates()
        .into_iter()
        .find(|p| p.join("steamapps").is_dir() || p.join("compatibilitytools.d").is_dir())
}

/// Normalise un nom pour les correspondances anti-triche : lettres et chiffres
/// ASCII en minuscules, séparateurs et espaces retirés.
fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Famille canonique d'après un nom déjà normalisé : `battleye` ou
/// `easyanticheat`.
fn anticheat_family_normalized(norm: &str) -> Option<&'static str> {
    if norm.contains("battleye") || norm.contains("battleeye") {
        Some("battleye")
    } else if norm.contains("easyanticheat")
        || norm.contains("eacruntime")
        || norm.contains("eacrunt")
    {
        Some("easyanticheat")
    } else {
        None
    }
}

/// Famille canonique d'un runtime anti-triche d'après son nom (casse, `_`,
/// `-` et espaces ignorés) : `battleye` ou `easyanticheat`. C'est la seule
/// table de correspondance : détection, résolution et interface s'en servent.
fn anticheat_family(name: &str) -> Option<&'static str> {
    anticheat_family_normalized(&normalize_name(name))
}

/// Vrai pour un dossier de runtime anti-triche installé par Steam, Heroic ou
/// Lutris (« BattlEye_Runtime », « battle_eye », « Proton EasyAntiCheat
/// Runtime », « eac_runtime », « eacruntime »…).
fn is_anticheat_name(name: &str) -> bool {
    anticheat_family(name).is_some()
}

/// Rang de priorité d'un runtime anti-triche, indépendant du nom et donc du
/// tri alphabétique : les dossiers Steam (`steamapps`, `compatibilitytools.d`)
/// passent avant ceux de Heroic et Lutris. À rang égal, l'ordre de détection
/// départage (racines Steam puis bibliothèques secondaires).
fn anticheat_source_rank(runtime: &ProtonRuntime) -> u8 {
    let dir = runtime.dir();
    let path = dir.to_string_lossy().to_lowercase();
    if path.contains("steamapps") || path.contains("compatibilitytools") {
        0
    } else {
        1
    }
}

/// Runtime anti-triche correspondant à un motif (`battleye`, `easyanticheat`,
/// `eac_runt`…), quels que soient les alias du nom du dossier. Le runtime de
/// plus haute priorité (Steam avant Heroic/Lutris) l'emporte, quel que soit
/// l'ordre de la liste fournie.
pub fn anticheat_runtime<'a>(
    runtimes: &'a [ProtonRuntime],
    keyword: &str,
) -> Option<&'a ProtonRuntime> {
    let family = anticheat_family(keyword);
    runtimes
        .iter()
        .filter(|runtime| runtime.kind == RuntimeKind::AntiCheat)
        .filter(|runtime| match family {
            Some(wanted) => anticheat_family(&runtime.name) == Some(wanted),
            None => runtime
                .name
                .to_lowercase()
                .contains(&keyword.to_lowercase()),
        })
        .min_by_key(|runtime| anticheat_source_rank(runtime))
}

/// Résumé lisible des runtimes anti-triche détectés (chemins compris), pour
/// les messages et l'interface : « aucun » quand il n'y en a pas.
pub fn anticheat_summary(runtimes: &[ProtonRuntime]) -> String {
    let list: Vec<String> = runtimes
        .iter()
        .filter(|runtime| runtime.kind == RuntimeKind::AntiCheat)
        .map(|runtime| format!("{} ({})", runtime.name, runtime.path.display()))
        .collect();
    if list.is_empty() {
        "aucun".to_string()
    } else {
        list.join(" · ")
    }
}

/// Dossiers où Heroic et Lutris rangent leurs runtimes anti-triche téléchargés.
/// Seuls les chemins XDG absolus sont retenus : un `XDG_CONFIG_HOME` ou
/// `XDG_DATA_HOME` relatif désignerait un dossier dépendant du répertoire
/// courant et est ignoré, comme le veut la spécification XDG.
fn extra_anticheat_roots_from(
    home: &Path,
    xdg_config: Option<&str>,
    xdg_data: Option<&str>,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !roots.contains(&path) {
            roots.push(path);
        }
    };
    if let Some(raw) = xdg_config.map(str::trim).filter(|value| !value.is_empty()) {
        let base = PathBuf::from(raw);
        if base.is_absolute() {
            push(base.join("heroic/tools/runtimes"));
        }
    }
    if let Some(raw) = xdg_data.map(str::trim).filter(|value| !value.is_empty()) {
        let base = PathBuf::from(raw);
        if base.is_absolute() {
            push(base.join("lutris/runtime"));
        }
    }
    for path in [
        home.join(".config/heroic/tools/runtimes"),
        home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic/tools/runtimes"),
        home.join("snap/heroic-games-launcher/current/.config/heroic/tools/runtimes"),
        home.join(".local/share/lutris/runtime"),
        home.join(".var/app/net.lutris.Lutris/data/lutris/runtime"),
    ] {
        push(path);
    }
    roots
}

fn extra_anticheat_roots() -> Vec<PathBuf> {
    let config = std::env::var("XDG_CONFIG_HOME").ok();
    let data = std::env::var("XDG_DATA_HOME").ok();
    extra_anticheat_roots_from(
        &crate::config::home_dir(),
        config.as_deref(),
        data.as_deref(),
    )
}

/// Sous-dossiers d'un dossier, triés par nom (casse ignorée) pour que la
/// détection ne dépende pas de l'ordre de `read_dir`.
fn sorted_subdirs(base: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(base) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            if !dir.is_dir() {
                return None;
            }
            Some((entry.file_name().to_string_lossy().to_string(), dir))
        })
        .collect();
    out.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    out
}

/// Profondeur maximale explorée dans un dossier anti-triche pour trouver un
/// marqueur : les runtimes Steam rangent leurs bibliothèques sous
/// `v2/lib64/` (EasyAntiCheat) et `v1/lib64/wine/` (BattlEye).
const ANTICHEAT_SCAN_DEPTH: usize = 4;
/// Nombre maximal d'entrées visitées dans un dossier anti-triche.
const ANTICHEAT_SCAN_ENTRIES: usize = 20_000;

/// Vrai pour un nom déjà normalisé qui désigne un marqueur anti-triche connu
/// (`BattlEye`, `EasyAntiCheat`, `BEClient`, `BEService`, `EACLauncher`…).
fn is_anticheat_marker(norm: &str) -> bool {
    !norm.is_empty()
        && (anticheat_family_normalized(norm).is_some()
            || norm.contains("beservice")
            || norm.contains("beclient")
            || norm.contains("eaclauncher")
            || norm == "eac")
}

/// Cherche un marqueur dans `dir` et ses sous-dossiers, jusqu'à
/// `ANTICHEAT_SCAN_DEPTH` niveaux. À la racine, un fichier `version` ou
/// `compatibilitytool.vdf` suffit. Les liens symboliques de dossier ne sont
/// pas suivis et le parcours est borné en entrées.
fn contains_runtime_marker(dir: &Path, depth: usize, budget: &mut usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let name = entry.file_name();
        let norm = normalize_name(&name.to_string_lossy());
        if is_anticheat_marker(&norm) {
            return true;
        }
        if depth == 0
            && (norm == "version" || norm == "compatibilitytoolvdf")
            && entry.path().is_file()
        {
            return true;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() && depth + 1 < ANTICHEAT_SCAN_DEPTH {
            subdirs.push(entry.path());
        }
    }
    for subdir in subdirs {
        if contains_runtime_marker(&subdir, depth + 1, budget) {
            return true;
        }
    }
    false
}

/// Vrai si le dossier contient de quoi reconnaître un runtime : script
/// `proton` à la racine, fichier `version` ou `compatibilitytool.vdf` à la
/// racine, ou contenu anti-triche connu (BattlEye, EasyAntiCheat, lanceur),
/// y compris dans les sous-dossiers `v1/`/`v2/` des runtimes Steam. Un
/// dossier vide ou sans rapport est ignoré.
fn has_runtime_content(dir: &Path) -> bool {
    if dir.join("proton").is_file() {
        return true;
    }
    let mut budget = ANTICHEAT_SCAN_ENTRIES;
    contains_runtime_marker(dir, 0, &mut budget)
}

/// Runtimes anti-triche rangés directement dans `base` (dossiers Heroic,
/// Lutris ou `steamapps/common` d'une bibliothèque Steam).
fn detect_anticheat_dir(base: &Path, root: &Path) -> Vec<ProtonRuntime> {
    let mut out: Vec<ProtonRuntime> = Vec::new();
    for (name, dir) in sorted_subdirs(base) {
        if !is_anticheat_name(&name) || !has_runtime_content(&dir) {
            continue;
        }
        out.push(runtime_from_dir(&dir, name, root, RuntimeKind::AntiCheat));
    }
    out
}

fn push_runtime_unique(
    out: &mut Vec<ProtonRuntime>,
    seen: &mut Vec<PathBuf>,
    runtime: ProtonRuntime,
) {
    let dir = runtime.dir();
    let canon = std::fs::canonicalize(&dir).unwrap_or(dir);
    if seen.contains(&canon) {
        return;
    }
    seen.push(canon);
    out.push(runtime);
}

/// Ajoute les runtimes anti-triche trouvés dans les racines Steam, toutes les
/// bibliothèques Steam (`libraryfolders.vdf`) et les dossiers Heroic/Lutris.
fn append_anticheat_runtimes(
    out: &mut Vec<ProtonRuntime>,
    steam_roots: &[PathBuf],
    libraries: &[PathBuf],
    extra_roots: &[PathBuf],
) {
    let mut seen: Vec<PathBuf> = out
        .iter()
        .map(|runtime| {
            let dir = runtime.dir();
            std::fs::canonicalize(&dir).unwrap_or(dir)
        })
        .collect();
    for root in steam_roots {
        for runtime in detect_in(root) {
            if runtime.kind == RuntimeKind::AntiCheat {
                push_runtime_unique(out, &mut seen, runtime);
            }
        }
    }
    for library in libraries {
        let root = library.parent().unwrap_or(library);
        for runtime in detect_anticheat_dir(&library.join("common"), root) {
            push_runtime_unique(out, &mut seen, runtime);
        }
    }
    for root in extra_roots {
        for runtime in detect_anticheat_dir(root, root) {
            push_runtime_unique(out, &mut seen, runtime);
        }
    }
}

/// Taille maximale lue dans le fichier `version` d'un runtime : un fichier
/// anormal ne doit pas être chargé en entier.
const MAX_VERSION_FILE_BYTES: u64 = 128;

fn read_version_file(dir: &Path) -> Option<String> {
    use std::io::Read as _;
    let file = std::fs::File::open(dir.join("version")).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let mut limited = file.take(MAX_VERSION_FILE_BYTES);
    limited.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn runtime_from_dir(dir: &Path, name: String, root: &Path, kind: RuntimeKind) -> ProtonRuntime {
    let script = dir.join("proton");
    let has_proton_script = script.is_file();
    let version = read_version_file(dir);
    ProtonRuntime {
        key: name.clone(),
        name,
        version,
        path: if has_proton_script {
            script
        } else {
            dir.to_path_buf()
        },
        steam_root: root.to_path_buf(),
        kind,
        has_proton_script,
    }
}

/// Runtimes trouvés dans une racine Steam donnée.
///
/// Les runtimes anti-triche que Steam installe à côté des Proton
/// (« Proton BattlEye Runtime », « Proton EasyAntiCheat Runtime ») en font
/// partie : ils ne remplacent pas Proton, mais un jeu peut les demander.
pub fn detect_in(root: &Path) -> Vec<ProtonRuntime> {
    let mut out: Vec<ProtonRuntime> = Vec::new();
    for base in [
        root.join("compatibilitytools.d"),
        root.join("steamapps/common"),
    ] {
        for (name, dir) in sorted_subdirs(&base) {
            let lower = name.to_lowercase();
            let anticheat = is_anticheat_name(&lower);
            // Un Proton expose un script `proton` ; un runtime anti-triche est
            // reconnu à son nom, même sans script (c'est le cas des dossiers
            // « BattlEye_Runtime » / « EasyAntiCheat_Runtime » de Steam), mais
            // son dossier doit contenir un fichier reconnaissable.
            let has_proton_script = dir.join("proton").is_file();
            if anticheat {
                if !has_runtime_content(&dir) {
                    continue;
                }
            } else if !has_proton_script || !lower.contains("proton") {
                continue;
            }
            let kind = if anticheat {
                RuntimeKind::AntiCheat
            } else {
                RuntimeKind::Proton
            };
            out.push(runtime_from_dir(&dir, name, root, kind));
        }
    }
    out
}

/// Classe les runtimes : les Proton par nom, puis les anti-triche dans leur
/// ordre de détection (Steam, bibliothèques secondaires, Heroic/Lutris). Le tri
/// alphabétique ne s'applique jamais aux anti-triche.
fn sort_runtimes(runtimes: &mut Vec<ProtonRuntime>) {
    let mut protons: Vec<ProtonRuntime> = Vec::new();
    let mut anticheat: Vec<ProtonRuntime> = Vec::new();
    for runtime in runtimes.drain(..) {
        if runtime.kind == RuntimeKind::Proton {
            protons.push(runtime);
        } else {
            anticheat.push(runtime);
        }
    }
    protons.sort_by_key(|r| r.name.to_lowercase());
    runtimes.extend(protons);
    runtimes.extend(anticheat);
}

/// Liste les runtimes de toutes les installations Steam détectées.
pub fn detect_runtimes() -> Vec<ProtonRuntime> {
    // Seuls les builds installés par le gestionnaire Proton sont proposés :
    // Steam, Flatpak et compatibilitytools.d ne remplissent plus la liste.
    let mut out: Vec<ProtonRuntime> = crate::proton_manager::detect_managed()
        .into_iter()
        .map(|runtime| ProtonRuntime {
            key: runtime.id,
            name: runtime.name,
            version: runtime.version,
            path: runtime.path,
            steam_root: runtime.steam_root,
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        })
        .collect();
    // Les runtimes anti-triche viennent de toutes les racines Steam, de chaque
    // bibliothèque déclarée par Steam, et des dossiers Heroic/Lutris (comme
    // Heroic, qui télécharge ses propres runtimes EAC et BattlEye).
    let roots = steam_root_candidates();
    let libraries = crate::steamlib::libraries();
    let extra = extra_anticheat_roots();
    append_anticheat_runtimes(&mut out, &roots, &libraries, &extra);

    sort_runtimes(&mut out);
    out
}

/// Runtime proposé par défaut quand l'utilisateur n'en a choisi aucun.
pub fn suggested_default(runtimes: &[ProtonRuntime]) -> Option<&ProtonRuntime> {
    // Un runtime anti-triche ne remplace jamais un Proton comme choix par
    // défaut : il ne sert qu'aux jeux qui le demandent explicitement.
    let protons: Vec<&ProtonRuntime> = runtimes
        .iter()
        .filter(|runtime| runtime.kind == RuntimeKind::Proton)
        .collect();
    protons
        .iter()
        .copied()
        .filter(|r| r.name.to_lowercase().contains("ge-proton"))
        .max_by_key(|r| numeric_weight(&r.name))
        .or_else(|| {
            protons
                .iter()
                .copied()
                .find(|r| r.name.to_lowercase().contains("experimental"))
        })
        .or_else(|| {
            protons
                .iter()
                .copied()
                .rfind(|r| r.name.to_lowercase().starts_with("proton "))
        })
        .or_else(|| protons.last().copied())
}

fn numeric_weight(name: &str) -> u64 {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    pub program: PathBuf,
    /// Arguments en `OsString` : un chemin Linux n'est pas forcément UTF-8 et
    /// `display().to_string()` le remplacerait par U+FFFD.
    pub args: Vec<OsString>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchKind {
    Native,
    Proton,
    /// umu-launcher (`umu-run`) : Proton sans Steam, umu gérant le préfixe et
    /// le GAMEID.
    Umu,
}

/// Outils externes trouvés sur le PATH.
///
/// Une case cochée alors que l'outil n'est pas installé ne doit pas empêcher le
/// jeu de démarrer : l'option est ignorée et l'interface le dit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tools {
    pub gamescope: bool,
    pub gamemoderun: bool,
    pub umu_run: bool,
}

impl Tools {
    pub fn detect() -> Self {
        Self {
            gamescope: on_path("gamescope"),
            gamemoderun: on_path("gamemoderun"),
            umu_run: on_path("umu-run"),
        }
    }
}

fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join(program).is_file())
}

#[derive(Debug)]
pub struct Resolved {
    pub kind: LaunchKind,
    pub spec: LaunchSpec,
    pub runtime: Option<ProtonRuntime>,
    pub prefix: Option<PathBuf>,
    /// Option anti-triche effectivement appliquée au lancement.
    pub anticheat: AnticheatMode,
    /// Options de lancement appliquées (« gamescope 2560×1440 », « GameMode »…).
    pub extras: Vec<String>,
    /// Options demandées mais impossibles (outil absent) : dites, pas tues.
    pub warnings: Vec<String>,
}

impl Resolved {
    pub fn label(&self) -> String {
        let base = match (&self.kind, &self.runtime) {
            (LaunchKind::Native, _) => "Linux (natif)".to_string(),
            (LaunchKind::Proton, Some(rt)) => rt.label(),
            (LaunchKind::Proton, None) => "Proton".to_string(),
            (LaunchKind::Umu, Some(rt)) => format!("umu · {}", rt.name),
            (LaunchKind::Umu, None) => "umu · Proton auto".to_string(),
        };
        let mut parts = vec![base];
        if self.anticheat != AnticheatMode::None {
            parts.push(format!("anti-triche {}", self.anticheat.label()));
        }
        parts.extend(self.extras.iter().cloned());
        parts.join(" · ")
    }
}

/// Échappement pour `sh` : un mot sans caractère spécial reste tel quel, sinon
/// il est entouré de guillemets simples (un guillemet simple interne devient
/// `'\''`).
pub fn shell_quote(word: &str) -> String {
    let safe = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/:+=@%,".contains(c));
    if safe {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

fn shell_join(words: &[String]) -> String {
    words
        .iter()
        .map(|word| shell_quote(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Applique les options graphiques à la commande du jeu.
///
/// Ordre des enveloppes, de l'extérieur vers l'intérieur : wrapper de
/// l'utilisateur, gamescope, gamemoderun, puis le jeu — c'est l'ordre que Steam
/// obtient avec `gamescope -- gamemoderun %command%`.
fn finalize(
    program: PathBuf,
    args: Vec<OsString>,
    env: Vec<(String, String)>,
    opts: &crate::config::LaunchOptions,
    tools: Tools,
    extras: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> LaunchSpec {
    let mut tokens: Vec<OsString> = std::iter::once(program.into_os_string())
        .chain(args)
        .collect();
    // Noms des enveloppes, de la plus interne à la plus externe.
    let mut wrappers: Vec<String> = Vec::new();

    if opts.gamemode {
        if tools.gamemoderun {
            let mut wrapped = vec![OsString::from("gamemoderun")];
            wrapped.extend(tokens);
            tokens = wrapped;
            wrappers.push("GameMode".to_string());
        } else {
            warnings.push("gamemoderun n'est pas installé : l'option est ignorée".to_string());
        }
    }

    if opts.gamescope {
        if tools.gamescope {
            let (width, height) = opts.gamescope_size();
            let mut wrapped = vec![
                OsString::from("gamescope"),
                OsString::from("-W"),
                OsString::from(width.to_string()),
                OsString::from("-H"),
                OsString::from(height.to_string()),
                OsString::from("-f"),
            ];
            if opts.gamescope_fsr {
                wrapped.push(OsString::from("-F"));
                wrapped.push(OsString::from("fsr"));
            }
            if opts.gamescope_hdr {
                wrapped.push(OsString::from("--hdr-enabled"));
            }
            if opts.gamescope_vrr {
                wrapped.push(OsString::from("--adaptive-sync"));
            }
            if opts.gamescope_fps > 0 {
                wrapped.push(OsString::from("--framerate-limit"));
                wrapped.push(OsString::from(opts.gamescope_fps.min(1000).to_string()));
            }
            wrapped.push(OsString::from("--"));
            wrapped.extend(tokens);
            tokens = wrapped;
            let mut label = format!("gamescope {width}×{height}");
            if opts.gamescope_fsr {
                label.push_str(" FSR");
            }
            if opts.gamescope_hdr {
                label.push_str(" HDR");
            }
            if opts.gamescope_vrr {
                label.push_str(" VRR");
            }
            wrappers.push(label);
        } else {
            warnings.push("gamescope n'est pas installé : l'option est ignorée".to_string());
        }
    }

    // À l'affichage, la plus externe d'abord : gamescope, puis GameMode.
    wrappers.reverse();
    extras.splice(0..0, wrappers);

    let wrapper = opts.wrapper.trim();
    if wrapper.is_empty() {
        let mut iter = tokens.into_iter();
        let program = iter.next().map(PathBuf::from).unwrap_or_default();
        return LaunchSpec {
            program,
            args: iter.collect(),
            env,
        };
    }

    // `%command%` remplacé par la commande complète, comme dans les options de
    // lancement Steam ; sans joker, la commande est préfixée.
    let display_tokens: Vec<String> = tokens
        .iter()
        .map(|token| token.to_string_lossy().into_owned())
        .collect();
    let command = shell_join(&display_tokens);
    let line = if wrapper.contains("%command%") {
        wrapper.replace("%command%", &command)
    } else {
        format!("{wrapper} {command}")
    };
    extras.insert(0, "wrapper".to_string());
    // La ligne passe par un shell : c'est ce qui permet `env FOO=1 %command%`,
    // les pipes ou les redirections.
    LaunchSpec {
        program: PathBuf::from("sh"),
        args: vec![OsString::from("-c"), OsString::from(line)],
        env,
    }
}

pub fn looks_windows(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(ext.to_lowercase().as_str(), "exe" | "bat" | "msi"),
        None => false,
    }
}

/// Découpe une ligne d'arguments en respectant les guillemets simples/doubles.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_content = false;

    for ch in s.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    has_content = true;
                }
                c if c.is_whitespace() => {
                    if has_content || !current.is_empty() {
                        out.push(std::mem::take(&mut current));
                        has_content = false;
                    }
                }
                c => current.push(c),
            },
        }
    }
    if has_content || !current.is_empty() {
        out.push(current);
    }
    out
}

/// Variables d'environnement effectives du jeu.
///
/// Les réglages généraux ne sont plus fusionnées ici : leurs variables sont
/// recopiées dans le jeu au moment de l'ajout, ce qui permet à chaque jeu de
/// garder les siennes. Un nom saisi deux fois est dédoublonné (dernière valeur
/// gagnante) sans changer l'ordre de saisie.
pub fn launch_env(game: &Game) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for var in game.env.iter() {
        if !var.is_valid() {
            continue;
        }
        let name = var.name.trim();
        let entry = (name.to_string(), var.value.clone());
        match out
            .iter_mut()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
        {
            Some(slot) => *slot = entry,
            None => out.push(entry),
        }
    }
    out
}

/// Applique les backends de synchronisation Wine cochés pour le jeu.
///
/// Les variables sont posées après celles du jeu : le choix explicite de
/// l'interface gagne sur une variable héritée ou copiée. Proton 11 utilise
/// ntsync par défaut ; `PROTON_NO_NTSYNC` le désactive quand seuls esync et/ou
/// fsync sont demandés. Plusieurs backends peuvent coexister : Proton choisit
/// alors celui qu'il sait initialiser en premier.
fn apply_wine_sync(env: &mut Vec<(String, String)>, sync: WineSync) {
    if sync.is_auto() {
        return;
    }
    let mut vars: Vec<(&str, &str)> = Vec::new();
    if sync.esync {
        vars.push(("WINEESYNC", "1"));
    }
    if sync.fsync {
        vars.push(("WINEFSYNC", "1"));
    }
    if sync.ntsync {
        vars.push(("PROTON_USE_NTSYNC", "1"));
    } else if sync.esync || sync.fsync {
        vars.push(("PROTON_NO_NTSYNC", "1"));
    }
    for (name, value) in vars {
        let entry = (name.to_string(), value.to_string());
        match env
            .iter_mut()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
        {
            Some(slot) => *slot = entry,
            None => env.push(entry),
        }
    }
}

/// Détermine le mode de lancement effectif et construit la commande.
/// Réduit une clé ou un nom de runtime à ses lettres et chiffres en minuscules
/// (« Proton-CachyOS Latest » → « protoncachyoslatest »).
fn key_fold(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

/// Retrouve un runtime Proton à partir d'une clé de configuration.
///
/// La clé exacte (identifiant géré `proton`, `experimental`, `cachyos`, `ge`)
/// est prioritaire. Les clés héritées de l'interface Tauri, qui enregistrait
/// le nom du dossier (`Proton - Experimental`, `Proton-CachyOS Latest`,
/// `GE-Proton9-20`, `cachyos`…), sont reconnues par le nom, la famille ou la
/// version du runtime détecté.
pub fn resolve_runtime<'a>(key: &str, runtimes: &'a [ProtonRuntime]) -> Option<&'a ProtonRuntime> {
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    if let Some(exact) = runtimes
        .iter()
        .find(|runtime| runtime.key.eq_ignore_ascii_case(key))
    {
        return Some(exact);
    }
    // 1. Famille connue (identifiants gérés) : « Proton - Experimental »,
    //    « Proton-CachyOS Latest », « GE-Proton9-20 », « cachyos »…
    let lower = key.to_lowercase();
    let family = if lower.contains("cachy") {
        Some("cachyos")
    } else if lower.contains("experimental") {
        Some("experimental")
    } else if lower == "ge"
        || lower.starts_with("ge-proton")
        || lower.starts_with("ge_proton")
        || lower.starts_with("geproton")
        || lower.contains("ge-proton")
        || lower.contains("ge_proton")
        || lower.starts_with("proton-ge")
        || lower.starts_with("proton_ge")
    {
        Some("ge")
    } else if lower == "proton" || lower == "proton-stable" || lower == "proton stable" {
        Some("proton")
    } else {
        None
    };
    if let Some(id) = family {
        // Une famille reconnue ne se rabat jamais sur un autre Proton : sans
        // runtime de cette famille, la clé reste introuvable.
        return runtimes.iter().find(|runtime| {
            runtime.kind == RuntimeKind::Proton
                && runtime.has_proton_script
                && runtime.key.eq_ignore_ascii_case(id)
        });
    }
    // 2. Nom du runtime contenu dans la clé (« Proton 9.0-4 » → Proton), du
    //    plus long au plus court pour préférer « Proton Experimental ».
    let folded = key_fold(key);
    let mut by_name: Vec<&ProtonRuntime> = runtimes
        .iter()
        .filter(|runtime| runtime.kind == RuntimeKind::Proton && runtime.has_proton_script)
        .filter(|runtime| {
            let name = key_fold(&runtime.name);
            !name.is_empty() && folded.contains(&name)
        })
        .collect();
    by_name.sort_by_key(|runtime| std::cmp::Reverse(key_fold(&runtime.name).len()));
    if let Some(found) = by_name.first() {
        return Some(found);
    }
    // 3. Version exacte (« 9.0-4 », « 10.0-2 »…).
    runtimes.iter().find(|runtime| {
        runtime.kind == RuntimeKind::Proton
            && runtime.has_proton_script
            && runtime
                .version
                .as_deref()
                .is_some_and(|version| version.eq_ignore_ascii_case(key))
    })
}

/// Clé canonique à enregistrer pour un runtime : identifiant du runtime
/// détecté qui correspond, sinon la clé nettoyée telle quelle.
pub fn normalize_runtime_key(key: &str, runtimes: &[ProtonRuntime]) -> String {
    resolve_runtime(key, runtimes)
        .map(|runtime| runtime.key.clone())
        .unwrap_or_else(|| key.trim().to_string())
}

/// Migre les clés Proton héritées de la configuration (défaut global, jeux et
/// profils de lancement) vers les identifiants des runtimes détectés. Renvoie
/// vrai si une clé a changé.
pub fn migrate_proton_keys(
    settings: &mut Settings,
    games: &mut [Game],
    profiles: &mut [crate::config::LaunchProfile],
    runtimes: &[ProtonRuntime],
) -> bool {
    let mut changed = false;
    if let Some(key) = settings.default_proton.as_deref() {
        let next = normalize_runtime_key(key, runtimes);
        if next != key {
            settings.default_proton = Some(next);
            changed = true;
        }
    }
    for game in games {
        if let ProtonMode::Runtime(key) = &game.proton {
            let next = normalize_runtime_key(key, runtimes);
            if &next != key {
                game.proton = ProtonMode::Runtime(next);
                changed = true;
            }
        }
    }
    for profile in profiles {
        if let Some(key) = profile.proton.as_deref() {
            let next = normalize_runtime_key(key, runtimes);
            if next != key {
                profile.proton = Some(next);
                changed = true;
            }
        }
    }
    changed
}

pub fn resolve(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
) -> Result<Resolved, String> {
    resolve_with(game, settings, runtimes, Tools::detect())
}

/// Comme [`resolve`], avec des paramètres fournis par la boutique (Epic).
/// Ils sont placés après les arguments du jeu, donc à l'intérieur des wrappers
/// et de `gamescope`/`gamemoderun`, comme le fait Steam.
pub fn resolve_with_parameters(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    parameters: &[String],
) -> Result<Resolved, String> {
    resolve_with_extra(game, settings, runtimes, Tools::detect(), parameters)
}

/// Même chose avec des outils imposés (les tests n'ont pas gamescope installé).
pub fn resolve_with(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    tools: Tools,
) -> Result<Resolved, String> {
    resolve_with_extra(game, settings, runtimes, tools, &[])
}

/// Proton local facultatif pour umu : umu peut utiliser son propre build
/// (UMU-Proton). On ne transmet `PROTONPATH` que si un runtime lançable a été
/// choisi explicitement (jeu ou réglages généraux).
fn umu_runtime(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    warnings: &mut Vec<String>,
) -> Option<ProtonRuntime> {
    let launchable =
        |runtime: &ProtonRuntime| runtime.kind == RuntimeKind::Proton && runtime.has_proton_script;
    let by_key = |key: &str| {
        resolve_runtime(key, runtimes)
            .filter(|runtime| launchable(runtime))
            .cloned()
    };
    match &game.proton {
        ProtonMode::Runtime(key) => {
            if let Some(found) = by_key(key) {
                return Some(found);
            }
            if let Some(fallback) = settings.default_proton.as_deref().and_then(by_key) {
                warnings.push(format!(
                    "Runtime Proton « {key} » introuvable ou non lançable : « {} » utilisé à la place par umu.",
                    fallback.name
                ));
                return Some(fallback);
            }
            warnings.push(format!(
                "Runtime Proton « {key} » introuvable ou non lançable : umu utilisera son Proton par défaut."
            ));
            None
        }
        _ => {
            let key = settings.default_proton.as_deref()?;
            match by_key(key) {
                Some(found) => Some(found),
                None => {
                    warnings.push(format!(
                        "Runtime Proton « {key} » introuvable ou non lançable : umu utilisera son Proton par défaut."
                    ));
                    None
                }
            }
        }
    }
}

fn resolve_with_extra(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    tools: Tools,
    store_parameters: &[String],
) -> Result<Resolved, String> {
    if game.exe.trim().is_empty() {
        return Err("Aucun exécutable défini pour ce jeu.".to_string());
    }
    let exe = game.exe_path();
    if !exe.exists() {
        return Err(format!("Exécutable introuvable : {}", exe.display()));
    }
    let mut extra = split_args(&game.args);
    extra.extend(store_parameters.iter().cloned());
    let want_proton = match &game.proton {
        ProtonMode::Native => false,
        ProtonMode::Runtime(_) => true,
        ProtonMode::Default => looks_windows(&exe),
    };

    let mut env = launch_env(game);
    let mut extras: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    // PRIME : le rendu part sur la carte NVIDIA dédiée (portables hybrides).
    if game.launch.prime {
        for (name, value) in [
            ("__NV_PRIME_RENDER_OFFLOAD", "1"),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
            ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
            ("DRI_PRIME", "1"),
        ] {
            env.push((name.to_string(), value.to_string()));
        }
        extras.push("PRIME".to_string());
    }

    // MangoHud : la variable suffit (couche Vulkan implicite) ; aucun lanceur à
    // installer en plus du paquet MangoHud.
    if game.launch.mangohud {
        env.push(("MANGOHUD".to_string(), "1".to_string()));
        if let Some(config) = game.launch.mangohud_options.config() {
            env.push(("MANGOHUD_CONFIG".to_string(), config));
        }
        extras.push("MangoHud".to_string());
    }

    // Overlay FPS Quark : actif par défaut, il ajoute un petit compteur FPS
    // et journalise la session pour les FPS moyens. Les options MangoHud
    // propres au jeu gardent la main sur l'affichage ; des variables
    // MANGOHUD* saisies par l'utilisateur ne sont jamais écrasées.
    if settings.fps_overlay.enabled {
        let user_mangohud = game.env.iter().any(|var| {
            var.is_valid()
                && matches!(
                    var.name.trim().to_ascii_uppercase().as_str(),
                    "MANGOHUD" | "MANGOHUD_CONFIG"
                )
        });
        if game.launch.mangohud {
            // La configuration de Quark est poussée après celles du jeu : la
            // dernière variable l'emporte. On n'ajoute le journal qu'à cette
            // configuration Quark, jamais à une variable de l'utilisateur.
            if game.launch.mangohud_options.config().is_some() {
                if let Some(entry) = env
                    .iter_mut()
                    .rev()
                    .find(|(name, _)| name == "MANGOHUD_CONFIG")
                    && let Some(merged) = crate::fps::append_logging(&entry.1, &game.id)
                {
                    entry.1 = merged;
                }
            } else if !user_mangohud && let Some(keys) = crate::fps::log_keys_for_game(&game.id) {
                env.push(("MANGOHUD_CONFIG".to_string(), keys));
            }
        } else if !user_mangohud {
            env.push(("MANGOHUD".to_string(), "1".to_string()));
            env.push((
                "MANGOHUD_CONFIG".to_string(),
                crate::fps::overlay_config(&settings.fps_overlay, &game.id),
            ));
            extras.push("Overlay FPS".to_string());
        }
    }

    if game.proton_log {
        env.push(("PROTON_LOG".to_string(), "1".to_string()));
        env.push((
            "PROTON_LOG_DIR".to_string(),
            crate::config::log_dir(&game.id).display().to_string(),
        ));
        extras.push("PROTON_LOG".to_string());
    }

    apply_wine_sync(&mut env, game.launch.wine_sync);
    extras.extend(
        game.launch
            .wine_sync
            .labels()
            .into_iter()
            .map(str::to_string),
    );

    if !want_proton {
        if game.umu {
            warnings.push("umu-launcher ne sert qu'aux jeux Windows : lancement natif".to_string());
        }
        let spec = finalize(
            exe,
            extra.into_iter().map(OsString::from).collect(),
            env,
            &game.launch,
            tools,
            &mut extras,
            &mut warnings,
        );
        return Ok(Resolved {
            kind: LaunchKind::Native,
            spec,
            runtime: None,
            prefix: None,
            anticheat: AnticheatMode::None,
            extras,
            warnings,
        });
    }

    // umu n'exige aucun Proton local : sans runtime choisi explicitement, il
    // utilise son propre build (UMU-Proton). Le chemin Proton classique, lui,
    // garde la sélection stricte ci-dessous.
    let umu = game.umu;
    let runtime = if umu {
        umu_runtime(game, settings, runtimes, &mut warnings)
    } else {
        Some(match &game.proton {
            ProtonMode::Runtime(key) => match resolve_runtime(key, runtimes).cloned() {
                Some(runtime) => runtime,
                None => {
                    // Un runtime choisi puis supprimé ou renommé par Steam ne doit
                    // pas bloquer tous les lancements : on se rabat sur le défaut
                    // disponible et on explique le changement.
                    let fallback = settings
                        .default_proton
                        .as_deref()
                        .and_then(|k| resolve_runtime(k, runtimes).cloned())
                        .filter(|r| r.kind == RuntimeKind::Proton)
                        .or_else(|| suggested_default(runtimes).cloned())
                        .ok_or_else(|| {
                            format!(
                                "Runtime Proton « {key} » introuvable et aucun autre Proton détecté. Vérifie les paramètres."
                            )
                        })?;
                    warnings.push(format!(
                        "Runtime Proton « {key} » introuvable : « {} » utilisé à la place.",
                        fallback.name
                    ));
                    fallback
                }
            },
            _ => {
                let chosen = settings
                    .default_proton
                    .as_deref()
                    .and_then(|k| resolve_runtime(k, runtimes).cloned());
                chosen
                    .or_else(|| suggested_default(runtimes).cloned())
                    .ok_or_else(|| {
                        "Aucun Proton installé : ouvre le gestionnaire Proton pour en installer un."
                            .to_string()
                    })?
            }
        })
    };

    if let Some(runtime) = &runtime {
        // Un runtime anti-triche est un dossier de données, pas un Proton
        // lançable. Il peut être choisi par erreur comme runtime par défaut ou
        // dans les réglages du jeu : refuser ici évite d'exécuter un dossier.
        if runtime.kind == RuntimeKind::AntiCheat {
            return Err(format!(
                "« {} » est un runtime anti-triche, pas un Proton lançable. Choisis un runtime Proton \
                 dans les paramètres du jeu.",
                runtime.name
            ));
        }
        // Un runtime Proton sans script `proton` (installation incomplète ou
        // dossier supprimé) ne doit pas non plus être exécuté comme un dossier.
        if !runtime.has_proton_script {
            return Err(format!(
                "« {} » n'est pas un Proton lançable : son script `proton` est introuvable. \
                 Réinstalle ce runtime ou choisis-en un autre dans les paramètres du jeu.",
                runtime.name
            ));
        }
    }

    // Option anti-triche : Steam installe ces dossiers à part (« Proton
    // BattlEye Runtime », « Proton EasyAntiCheat Runtime ») et Proton ne les
    // lance pas — il les trouve par une variable d'environnement.
    let mut anticheat_env: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<&'static str> = Vec::new();
    for keyword in game.anticheat.keywords() {
        let label = if anticheat_family(keyword) == Some("battleye") {
            "BattlEye"
        } else {
            "EasyAntiCheat"
        };
        let env_name = anticheat_env_name(keyword);
        // Plusieurs motifs peuvent désigner le même anti-triche (dossier Steam
        // ou dossier Heroic `eac_runtime`) : une seule variable par runtime.
        if anticheat_env.iter().any(|(name, _)| name == env_name) {
            continue;
        }
        match anticheat_runtime(runtimes, keyword) {
            Some(runtime) => {
                anticheat_env.push((env_name.to_string(), runtime.dir().display().to_string()));
                missing.retain(|entry| *entry != label);
            }
            None => {
                if !missing.contains(&label) {
                    missing.push(label);
                }
            }
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "Runtime {} introuvable (dossiers anti-triche vus : {}). Vérifie le nom du \
             dossier, ou installe le runtime depuis Steam, Heroic ou Lutris (« Proton {} \
             Runtime » pour Steam).",
            missing.join(" et "),
            anticheat_summary(runtimes),
            missing[0]
        ));
    }

    let prefix = game.prefix_path(settings);
    // Les variables de l'utilisateur d'abord, puis celles que Quark exige :
    // `Command::env` garde la dernière valeur.
    env.extend(anticheat_env);

    let cache = crate::maintenance::shader_cache_path(game, settings);
    for name in [
        "DXVK_SHADER_CACHE_PATH",
        "DXVK_STATE_CACHE_PATH",
        "VKD3D_SHADER_CACHE_PATH",
        "MESA_SHADER_CACHE_DIR",
        "__GL_SHADER_DISK_CACHE_PATH",
    ] {
        if !env.iter().any(|(key, _)| key.eq_ignore_ascii_case(name)) {
            env.push((name.to_string(), cache.display().to_string()));
        }
    }

    if umu {
        if !tools.umu_run {
            return Err(
                "umu-run introuvable : installe umu-launcher (paquet `umu-launcher` ou \
                 ~/.local/bin/umu-run), ou décoche « Lancer via umu » dans les paramètres du jeu."
                    .to_string(),
            );
        }
        env.push(("WINEPREFIX".to_string(), prefix.display().to_string()));
        let game_id = if game.umu_game_id.trim().is_empty() {
            "0".to_string()
        } else {
            game.umu_game_id.trim().to_string()
        };
        env.push(("GAMEID".to_string(), game_id));
        // Un Proton choisi explicitement et lançable est transmis à umu ;
        // sinon umu prend son propre build (UMU-Proton).
        if let Some(runtime) = &runtime {
            env.push((
                "PROTONPATH".to_string(),
                runtime.dir().display().to_string(),
            ));
        }
        let mut args = vec![exe.into_os_string()];
        args.extend(extra.into_iter().map(OsString::from));
        let spec = finalize(
            PathBuf::from("umu-run"),
            args,
            env,
            &game.launch,
            tools,
            &mut extras,
            &mut warnings,
        );
        return Ok(Resolved {
            kind: LaunchKind::Umu,
            spec,
            runtime,
            prefix: Some(prefix),
            anticheat: game.anticheat,
            extras,
            warnings,
        });
    }

    let Some(runtime) = runtime else {
        return Err(
            "Aucun Proton installé : ouvre le gestionnaire Proton pour en installer un."
                .to_string(),
        );
    };

    // ProtonFixes lit ces variables avant de retomber sur les chiffres du
    // chemin du préfixe. Un préfixe Quark n'en contient pas : sans elles,
    // ProtonFixes plante au lancement du jeu.
    let steam_id = game
        .steam_app_id
        .filter(|id| *id > 0)
        .map(|id| id.to_string())
        .unwrap_or_else(|| "0".to_string());
    for name in ["SteamAppId", "SteamGameId"] {
        if let Some((_, value)) = env
            .iter_mut()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
        {
            *value = steam_id.clone();
        } else {
            env.push((name.to_string(), steam_id.clone()));
        }
    }
    env.push((
        "STEAM_COMPAT_DATA_PATH".to_string(),
        prefix.display().to_string(),
    ));
    env.push((
        "STEAM_COMPAT_CLIENT_INSTALL_PATH".to_string(),
        runtime.steam_root.display().to_string(),
    ));

    // `waitforexitandrun` garde le script Proton attaché au jeu : le chef de
    // session ne se termine pas avant le vrai processus, même derrière un
    // lanceur-relais.
    let mut args = vec![OsString::from("waitforexitandrun"), exe.into_os_string()];
    args.extend(extra.into_iter().map(OsString::from));
    let spec = finalize(
        runtime.path.clone(),
        args,
        env,
        &game.launch,
        tools,
        &mut extras,
        &mut warnings,
    );

    Ok(Resolved {
        kind: LaunchKind::Proton,
        spec,
        runtime: Some(runtime),
        prefix: Some(prefix),
        anticheat: game.anticheat,
        extras,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::EnvVar;

    fn jeu(env: Vec<EnvVar>) -> Game {
        let mut game = Game::new("Test", "/tmp/jeu.exe");
        game.env = env;
        game
    }

    #[test]
    fn un_numero_de_version_absurde_sature_au_lieu_de_deborder() {
        assert_eq!(numeric_weight(&"9".repeat(100)), 999);
        assert_eq!(numeric_weight("Proton 999999999999999999999"), 999);
        assert_eq!(numeric_weight(&"999 ".repeat(100)), u64::MAX);
    }

    #[test]
    fn une_variable_ecrite_deux_fois_garde_la_derniere_valeur() {
        let env = launch_env(&jeu(vec![
            EnvVar::new("WINEDLLOVERRIDES", "winmm=n"),
            EnvVar::new("WINEDLLOVERRIDES", "winmm=n,b;steam_api64"),
        ]));
        // Un seul nom, une seule variable, dernière valeur gagnante.
        assert_eq!(env.len(), 1);
        assert_eq!(
            env[0],
            (
                "WINEDLLOVERRIDES".to_string(),
                "winmm=n,b;steam_api64".to_string()
            )
        );
    }

    #[test]
    fn env_sans_nom_est_ignoree() {
        assert!(launch_env(&jeu(vec![EnvVar::new("   ", "x"), EnvVar::new("", "y")])).is_empty());
    }

    fn jeu_binaire(dir: &Path) -> Game {
        let exe = dir.join("jeu.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let mut game = Game::new("Jeu", exe.display().to_string());
        // Un exécutable Windows voudrait Proton ; ces tests portent sur la
        // ligne de commande, donc on force le lancement direct.
        game.proton = ProtonMode::Native;
        game
    }

    fn dossier(nom: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quark-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn outils(gamescope: bool, gamemoderun: bool, umu_run: bool) -> Tools {
        Tools {
            gamescope,
            gamemoderun,
            umu_run,
        }
    }

    fn valeur(env: &[(String, String)], name: &str) -> Option<String> {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    }

    #[test]
    fn les_parametres_epic_finissent_sur_la_ligne_de_commande() {
        let dir = dossier("parametres-epic");
        let game = jeu_binaire(&dir);
        let parameters = vec![
            "-AUTH_PASSWORD=jeton-ephemere".to_string(),
            "-EpicPortal".to_string(),
        ];
        let resolu = resolve_with_extra(
            &game,
            &Settings::default(),
            &[],
            Tools::default(),
            &parameters,
        )
        .unwrap();
        let args: Vec<String> = resolu
            .spec
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-AUTH_PASSWORD=jeton-ephemere".to_string()));
        assert!(args.contains(&"-EpicPortal".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_options_graphiques_s_enchainent_comme_dans_steam() {
        let dir = dossier("lancement");
        let mut game = jeu_binaire(&dir);
        game.launch.gamescope = true;
        game.launch.gamescope_width = 2560;
        game.launch.gamescope_height = 1440;
        game.launch.gamescope_fsr = true;
        game.launch.gamescope_hdr = true;
        game.launch.gamescope_vrr = true;
        game.launch.gamescope_fps = 60;
        game.launch.gamemode = true;

        let resolu =
            resolve_with(&game, &Settings::default(), &[], outils(true, true, false)).unwrap();
        // gamescope enveloppe gamemoderun, qui enveloppe le jeu.
        assert_eq!(resolu.spec.program, PathBuf::from("gamescope"));
        let expected: Vec<OsString> = [
            "-W",
            "2560",
            "-H",
            "1440",
            "-f",
            "-F",
            "fsr",
            "--hdr-enabled",
            "--adaptive-sync",
            "--framerate-limit",
            "60",
            "--",
            "gamemoderun",
            game.exe.as_str(),
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        assert_eq!(resolu.spec.args, expected);
        assert_eq!(
            resolu.extras,
            ["gamescope 2560×1440 FSR HDR VRR", "GameMode", "Overlay FPS"]
        );
        assert!(resolu.warnings.is_empty());
        assert_eq!(
            resolu.label(),
            "Linux (natif) · gamescope 2560×1440 FSR HDR VRR · GameMode · Overlay FPS"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_wrapper_remplace_le_joker_ou_prefixe_la_commande() {
        let dir = dossier("wrapper");
        let mut game = jeu_binaire(&dir);

        game.launch.wrapper = "env FOO=1 %command%".to_string();
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        // Une ligne de wrapper passe par sh, comme dans Steam.
        assert_eq!(resolu.spec.program, PathBuf::from("sh"));
        assert_eq!(resolu.spec.args[0], OsString::from("-c"));
        assert_eq!(
            resolu.spec.args[1],
            OsString::from(format!("env FOO=1 {}", game.exe))
        );

        // Sans joker, la commande est préfixée par le wrapper.
        game.launch.wrapper = "prime-run".to_string();
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        assert_eq!(
            resolu.spec.args[1],
            OsString::from(format!("prime-run {}", game.exe))
        );
        assert!(resolu.extras.contains(&"wrapper".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_parametres_de_boutique_entrent_dans_la_commande_du_jeu_meme_avec_un_wrapper() {
        let dir = dossier("parametres-boutique");
        let mut game = jeu_binaire(&dir);
        game.launch.wrapper = "env FOO=1 %command%".to_string();
        let resolu = resolve_with_extra(
            &game,
            &Settings::default(),
            &[],
            Tools::default(),
            &[
                "-AUTH_PASSWORD=jeton".to_string(),
                "-EpicPortal".to_string(),
            ],
        )
        .unwrap();
        // La ligne du wrapper est un seul argument de `sh -c` : les paramètres
        // doivent être dedans, pas après le shell.
        let commande = resolu.spec.args[1].to_string_lossy();
        assert!(commande.contains("-AUTH_PASSWORD=jeton"));
        assert!(commande.contains("-EpicPortal"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_case_cochee_sans_outil_est_ignoree_et_signalee() {
        let dir = dossier("outils-absents");
        let mut game = jeu_binaire(&dir);
        game.launch.gamescope = true;
        game.launch.gamemode = true;

        let mut settings = Settings::default();
        settings.fps_overlay.enabled = false;
        let resolu = resolve_with(&game, &settings, &[], outils(false, false, false)).unwrap();
        // Le jeu démarre quand même : aucune option n'est appliquée.
        assert_eq!(resolu.spec.program, game.exe_path());
        assert!(resolu.extras.is_empty());
        assert_eq!(resolu.warnings.len(), 2);
        assert!(resolu.warnings.iter().any(|w| w.contains("gamescope")));
        assert!(resolu.warnings.iter().any(|w| w.contains("gamemoderun")));
        assert_eq!(resolu.label(), "Linux (natif)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_backends_de_synchronisation_ajoutent_leurs_variables() {
        let dir = dossier("sync-wine");
        let mut game = jeu_binaire(&dir);
        let settings = Settings::default();

        game.launch.wine_sync = WineSync::esync();
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        assert_eq!(valeur(&resolu.spec.env, "WINEESYNC").as_deref(), Some("1"));
        assert_eq!(
            valeur(&resolu.spec.env, "PROTON_NO_NTSYNC").as_deref(),
            Some("1")
        );
        assert!(resolu.extras.contains(&"ESYNC".to_string()));

        game.launch.wine_sync = WineSync::fsync();
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        assert_eq!(valeur(&resolu.spec.env, "WINEFSYNC").as_deref(), Some("1"));
        assert_eq!(
            valeur(&resolu.spec.env, "PROTON_NO_NTSYNC").as_deref(),
            Some("1")
        );
        assert!(resolu.extras.contains(&"FSYNC".to_string()));

        game.launch.wine_sync = WineSync::ntsync();
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        assert_eq!(
            valeur(&resolu.spec.env, "PROTON_USE_NTSYNC").as_deref(),
            Some("1")
        );
        assert!(resolu.extras.contains(&"NTSYNC".to_string()));

        // Plusieurs backends : les variables sont toutes posées.
        game.launch.wine_sync = WineSync {
            esync: true,
            fsync: true,
            ntsync: true,
        };
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        for (name, value) in [
            ("WINEESYNC", "1"),
            ("WINEFSYNC", "1"),
            ("PROTON_USE_NTSYNC", "1"),
        ] {
            assert_eq!(valeur(&resolu.spec.env, name).as_deref(), Some(value));
        }

        game.launch.wine_sync = WineSync::none();
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        assert!(valeur(&resolu.spec.env, "WINEESYNC").is_none());
        assert!(valeur(&resolu.spec.env, "WINEFSYNC").is_none());
        assert!(valeur(&resolu.spec.env, "PROTON_USE_NTSYNC").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prime_mangohud_et_journal_passent_par_l_environnement() {
        let dir = dossier("env-lancement");
        let mut game = jeu_binaire(&dir);
        game.launch.prime = true;
        game.launch.mangohud = true;
        game.proton_log = true;

        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        assert_eq!(valeur(&resolu.spec.env, "MANGOHUD").as_deref(), Some("1"));
        let config = valeur(&resolu.spec.env, "MANGOHUD_CONFIG").unwrap_or_default();
        assert!(config.contains("fps"));
        assert!(config.contains("gpu_stats"));
        assert_eq!(
            valeur(&resolu.spec.env, "__NV_PRIME_RENDER_OFFLOAD").as_deref(),
            Some("1")
        );
        assert_eq!(
            valeur(&resolu.spec.env, "__GLX_VENDOR_LIBRARY_NAME").as_deref(),
            Some("nvidia")
        );
        assert_eq!(valeur(&resolu.spec.env, "PROTON_LOG").as_deref(), Some("1"));
        assert_eq!(
            valeur(&resolu.spec.env, "PROTON_LOG_DIR"),
            Some(crate::config::log_dir(&game.id).display().to_string())
        );
        assert!(resolu.extras.contains(&"PRIME".to_string()));
        assert!(resolu.extras.contains(&"MangoHud".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn l_overlay_fps_est_actif_par_defaut_et_journalise_la_session() {
        let dir = dossier("overlay-fps");
        let game = jeu_binaire(&dir);
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        assert_eq!(valeur(&resolu.spec.env, "MANGOHUD").as_deref(), Some("1"));
        let config = valeur(&resolu.spec.env, "MANGOHUD_CONFIG").unwrap_or_default();
        assert!(config.starts_with("fps,"), "{config}");
        assert!(!config.contains("fps_only"), "{config}");
        assert!(config.contains("font_size=16"), "{config}");
        assert!(config.contains("toggle_hud=F8"), "{config}");
        assert!(config.contains("autostart_log=1"), "{config}");
        assert!(!config.contains("gpu_stats"), "{config}");
        assert!(resolu.extras.contains(&"Overlay FPS".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn l_overlay_fps_desactive_ne_touche_pas_a_mangohud() {
        let dir = dossier("overlay-off");
        let mut game = jeu_binaire(&dir);
        let mut settings = Settings::default();
        settings.fps_overlay.enabled = false;
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        assert!(valeur(&resolu.spec.env, "MANGOHUD").is_none());
        assert!(valeur(&resolu.spec.env, "MANGOHUD_CONFIG").is_none());
        game.launch.mangohud = true;
        let resolu = resolve_with(&game, &settings, &[], Tools::default()).unwrap();
        let config = valeur(&resolu.spec.env, "MANGOHUD_CONFIG").unwrap_or_default();
        assert!(config.contains("gpu_stats"), "{config}");
        assert!(!config.contains("output_folder"), "{config}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_variables_mangohud_de_l_utilisateur_gardent_la_main() {
        let dir = dossier("overlay-env");
        let mut game = jeu_binaire(&dir);
        game.env = vec![EnvVar::new("MANGOHUD", "0")];
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        let entries: Vec<_> = resolu
            .spec
            .env
            .iter()
            .filter(|(name, _)| name == "MANGOHUD" || name == "MANGOHUD_CONFIG")
            .collect();
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].1, "0");
        assert!(!resolu.extras.contains(&"Overlay FPS".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_options_mangohud_du_jeu_recoivent_seulement_le_journal() {
        let dir = dossier("overlay-hud-jeu");
        let mut game = jeu_binaire(&dir);
        game.launch.mangohud = true;
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        let config = valeur(&resolu.spec.env, "MANGOHUD_CONFIG").unwrap_or_default();
        assert!(config.contains("gpu_stats"), "{config}");
        assert!(!config.contains("fps_only"), "{config}");
        assert!(config.contains("output_folder="), "{config}");
        assert!(config.contains("log_interval=1000"), "{config}");
        assert!(!resolu.extras.contains(&"Overlay FPS".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_options_mangohud_du_jeu_gardent_la_configuration_utilisateur() {
        let dir = dossier("overlay-hud-precedence");
        let mut game = jeu_binaire(&dir);
        game.launch.mangohud = true;
        game.env = vec![EnvVar::new("MANGOHUD_CONFIG", "fps_only=1")];
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        let configs: Vec<&str> = resolu
            .spec
            .env
            .iter()
            .filter(|(name, _)| name == "MANGOHUD_CONFIG")
            .map(|(_, value)| value.as_str())
            .collect();
        // La variable du joueur reste intacte ; la dernière configuration,
        // celle de Quark, gagne et contient le journal.
        assert_eq!(configs.len(), 2, "{configs:?}");
        assert_eq!(configs[0], "fps_only=1");
        assert!(configs[1].contains("gpu_stats"), "{}", configs[1]);
        assert!(configs[1].contains("output_folder="), "{}", configs[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_variable_mangohud_config_seule_desactive_l_overlay() {
        let dir = dossier("overlay-env-config");
        let mut game = jeu_binaire(&dir);
        game.env = vec![EnvVar::new("MANGOHUD_CONFIG", "fps_only=1")];
        let resolu = resolve_with(&game, &Settings::default(), &[], Tools::default()).unwrap();
        assert!(valeur(&resolu.spec.env, "MANGOHUD").is_none());
        let entries: Vec<_> = resolu
            .spec
            .env
            .iter()
            .filter(|(name, _)| name == "MANGOHUD_CONFIG")
            .collect();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1, "fps_only=1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_caches_de_shaders_pointent_vers_le_dossier_gere() {
        let dir = dossier("cache-shaders");
        let root = dir.join("steam");
        faux_runtime(&root, "Proton 9.0");
        let runtimes = detect_in(&root);
        let mut game = jeu_binaire(&dir);
        game.proton = ProtonMode::Runtime(runtimes[0].key.clone());
        let settings = Settings::default();
        let resolu = resolve_with(&game, &settings, &runtimes, Tools::default()).unwrap();
        let cache = crate::maintenance::shader_cache_path(&game, &settings)
            .display()
            .to_string();
        for name in [
            "DXVK_SHADER_CACHE_PATH",
            "DXVK_STATE_CACHE_PATH",
            "VKD3D_SHADER_CACHE_PATH",
            "MESA_SHADER_CACHE_DIR",
            "__GL_SHADER_DISK_CACHE_PATH",
        ] {
            assert_eq!(
                valeur(&resolu.spec.env, name).as_deref(),
                Some(cache.as_str())
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_identifiants_steam_sont_numeriques_pour_protonfixes() {
        let dir = dossier("steam-ids");
        let root = dir.join("steam");
        faux_runtime(&root, "Proton 11.0");
        let runtimes = detect_in(&root);
        let mut game = jeu_binaire(&dir);
        game.proton = ProtonMode::Runtime(runtimes[0].key.clone());
        let resolu =
            resolve_with(&game, &Settings::default(), &runtimes, Tools::default()).unwrap();
        assert_eq!(valeur(&resolu.spec.env, "SteamAppId").as_deref(), Some("0"));
        assert_eq!(
            valeur(&resolu.spec.env, "SteamGameId").as_deref(),
            Some("0")
        );

        game.steam_app_id = Some(1234);
        let resolu =
            resolve_with(&game, &Settings::default(), &runtimes, Tools::default()).unwrap();
        assert_eq!(
            valeur(&resolu.spec.env, "SteamAppId").as_deref(),
            Some("1234")
        );
        assert_eq!(
            valeur(&resolu.spec.env, "SteamGameId").as_deref(),
            Some("1234")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn umu_remplace_le_script_proton() {
        let dir = dossier("umu");
        let root = dir.join("steam");
        std::fs::create_dir_all(&root).unwrap();
        let mut game = jeu_binaire(&dir);
        game.proton = ProtonMode::Runtime("GE-Proton9-20".to_string());
        game.umu = true;
        game.umu_game_id = "367520".to_string();

        let runtime = ProtonRuntime {
            key: "GE-Proton9-20".to_string(),
            name: "GE-Proton9-20".to_string(),
            version: None,
            path: root.join("GE-Proton9-20/proton"),
            steam_root: root.clone(),
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        };
        let resolu = resolve_with(
            &game,
            &Settings::default(),
            std::slice::from_ref(&runtime),
            outils(false, false, true),
        )
        .unwrap();
        assert_eq!(resolu.kind, LaunchKind::Umu);
        assert_eq!(resolu.spec.program, PathBuf::from("umu-run"));
        assert_eq!(resolu.spec.args, [OsString::from(game.exe.clone())]);
        // umu gère le préfixe et le GAMEID ; le Proton choisi lui est transmis.
        assert_eq!(
            valeur(&resolu.spec.env, "WINEPREFIX"),
            Some(game.prefix_path(&Settings::default()).display().to_string())
        );
        assert_eq!(
            valeur(&resolu.spec.env, "GAMEID").as_deref(),
            Some("367520")
        );
        assert_eq!(
            valeur(&resolu.spec.env, "PROTONPATH"),
            Some(root.join("GE-Proton9-20").display().to_string())
        );
        assert_eq!(resolu.label(), "umu · GE-Proton9-20 · Overlay FPS");

        // GAMEID vide : umu reçoit « 0 » plutôt qu'une variable absente.
        game.umu_game_id.clear();
        let resolu = resolve_with(
            &game,
            &Settings::default(),
            std::slice::from_ref(&runtime),
            outils(false, false, true),
        )
        .unwrap();
        assert_eq!(valeur(&resolu.spec.env, "GAMEID").as_deref(), Some("0"));

        // umu-run absent : message clair plutôt qu'un jeu qui ne démarre pas.
        let err = resolve_with(
            &game,
            &Settings::default(),
            &[runtime],
            outils(false, false, false),
        )
        .unwrap_err();
        assert!(err.contains("umu"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn umu_sans_proton_local_demarre_avec_son_proton_auto() {
        let dir = dossier("umu-sans-proton");
        let mut game = jeu_binaire(&dir);
        game.umu = true;
        game.umu_game_id = "367520".to_string();
        game.proton = ProtonMode::Default;
        let resolu =
            resolve_with(&game, &Settings::default(), &[], outils(false, false, true)).unwrap();
        assert_eq!(resolu.kind, LaunchKind::Umu);
        assert_eq!(resolu.spec.program, PathBuf::from("umu-run"));
        assert!(valeur(&resolu.spec.env, "PROTONPATH").is_none());
        assert!(resolu.runtime.is_none());
        assert_eq!(resolu.label(), "umu · Proton auto · Overlay FPS");

        // Runtime explicite absent : umu reste lancé avec son Proton par défaut.
        game.proton = ProtonMode::Runtime("GE-Proton9-20".to_string());
        let resolu =
            resolve_with(&game, &Settings::default(), &[], outils(false, false, true)).unwrap();
        assert_eq!(resolu.kind, LaunchKind::Umu);
        assert!(resolu.runtime.is_none());
        assert!(valeur(&resolu.spec.env, "PROTONPATH").is_none());
        assert!(
            resolu.warnings.iter().any(|line| line.contains("umu")),
            "{:?}",
            resolu.warnings
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_cache_shaders_est_configure_sans_ecraser_l_utilisateur() {
        let dir = dossier("cache-shaders-utilisateur");
        let root = dir.join("steam");
        std::fs::create_dir_all(&root).unwrap();
        let mut game = jeu_binaire(&dir);
        game.proton = ProtonMode::Runtime("GE-Proton9-20".to_string());
        game.env = vec![EnvVar::new("DXVK_SHADER_CACHE_PATH", "/tmp/perso")];
        let runtime = ProtonRuntime {
            key: "GE-Proton9-20".to_string(),
            name: "GE-Proton9-20".to_string(),
            version: None,
            path: root.join("GE-Proton9-20/proton"),
            steam_root: root.clone(),
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        };
        let resolu = resolve_with(
            &game,
            &Settings::default(),
            std::slice::from_ref(&runtime),
            outils(false, false, false),
        )
        .unwrap();
        assert_eq!(
            valeur(&resolu.spec.env, "DXVK_SHADER_CACHE_PATH").as_deref(),
            Some("/tmp/perso")
        );
        let expected = crate::maintenance::shader_cache_path(&game, &Settings::default())
            .display()
            .to_string();
        assert_eq!(
            valeur(&resolu.spec.env, "DXVK_STATE_CACHE_PATH"),
            Some(expected.clone())
        );
        assert_eq!(
            valeur(&resolu.spec.env, "VKD3D_SHADER_CACHE_PATH"),
            Some(expected)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_chemin_avec_espace_est_protege() {
        assert_eq!(shell_quote("simple"), "simple");
        assert_eq!(
            shell_quote("/jeux/mon jeu/jeu.exe"),
            "'/jeux/mon jeu/jeu.exe'"
        );
        assert_eq!(shell_quote("l'a"), "'l'\\''a'");
        assert_eq!(shell_quote(""), "''");
    }

    fn faux_runtime(root: &Path, name: &str) {
        let dir = root.join("steamapps/common").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("proton"), "#!/bin/sh\n").unwrap();
        std::fs::write(dir.join("version"), "9.0\n").unwrap();
    }

    /// Dossier anti-triche minimal mais reconnu : un sous-dossier de la
    /// famille et son lanceur, sans script `proton`.
    fn faux_anticheat(dir: &Path) {
        let lower = dir
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        std::fs::create_dir_all(dir).unwrap();
        let marker = if lower.contains("battle") {
            dir.join("BattlEye")
        } else {
            dir.join("EasyAntiCheat")
        };
        std::fs::create_dir_all(&marker).unwrap();
        std::fs::write(marker.join("Launcher.exe"), b"MZ").unwrap();
    }

    #[test]
    fn detecte_les_runtimes_anti_triche() {
        let root = std::env::temp_dir().join(format!("quark-runtimes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        faux_runtime(&root, "Proton 9.0");
        faux_runtime(&root, "Proton BattlEye Runtime");
        faux_runtime(&root, "Proton EasyAntiCheat Runtime");
        // Un jeu installé (aucun script `proton`) n'est pas un runtime.
        std::fs::create_dir_all(root.join("steamapps/common/UnJeu")).unwrap();

        let runtimes = detect_in(&root);
        assert_eq!(runtimes.len(), 3);
        let anti: Vec<&ProtonRuntime> = runtimes
            .iter()
            .filter(|runtime| runtime.kind == RuntimeKind::AntiCheat)
            .collect();
        assert_eq!(anti.len(), 2, "BattlEye et EasyAntiCheat étaient ignorés");
        assert!(anti.iter().any(|r| r.name.contains("BattlEye")));
        // Le Proton proposé par défaut n'est jamais un runtime anti-triche.
        let suggested = suggested_default(&runtimes).unwrap();
        assert_eq!(suggested.kind, RuntimeKind::Proton);
        assert_eq!(suggested.name, "Proton 9.0");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pointe_proton_vers_les_runtimes_anti_triche() {
        let dir = std::env::temp_dir().join(format!("quark-anti-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("jeu.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let root = dir.join("steam");
        std::fs::create_dir_all(&root).unwrap();

        // Runtimes anti-triche tels que Steam les installe : un dossier, pas de
        // script `proton` dedans.
        let anticheat = |name: &str| ProtonRuntime {
            key: name.to_string(),
            name: name.to_string(),
            version: None,
            path: root.join("steamapps/common").join(name),
            steam_root: root.clone(),
            kind: RuntimeKind::AntiCheat,
            has_proton_script: false,
        };
        let proton = ProtonRuntime {
            key: "Proton 9.0".to_string(),
            name: "Proton 9.0".to_string(),
            version: None,
            path: root.join("Proton 9.0").join("proton"),
            steam_root: root.clone(),
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        };
        let runtimes = vec![
            proton,
            anticheat("Proton BattlEye Runtime"),
            anticheat("Proton EasyAntiCheat Runtime"),
        ];

        // Les deux cases cochées : Proton reste le lanceur, et les deux
        // dossiers sont déclarés à Proton par variable d'environnement.
        let mut game = Game::new("Jeu", exe.display().to_string());
        game.anticheat = AnticheatMode::Both;
        let resolu = resolve(&game, &Settings::default(), &runtimes).unwrap();
        assert_eq!(
            resolu.runtime.as_ref().map(|r| r.name.as_str()),
            Some("Proton 9.0")
        );
        let env = &resolu.spec.env;
        let value = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            value("PROTON_BATTLEYE_RUNTIME"),
            Some(
                root.join("steamapps/common/Proton BattlEye Runtime")
                    .display()
                    .to_string()
            )
        );
        assert_eq!(
            value("PROTON_EAC_RUNTIME"),
            Some(
                root.join("steamapps/common/Proton EasyAntiCheat Runtime")
                    .display()
                    .to_string()
            )
        );

        // Sans l'option, aucune variable anti-triche n'est ajoutée.
        game.anticheat = AnticheatMode::None;
        let resolu = resolve(&game, &Settings::default(), &runtimes).unwrap();
        assert!(
            resolu
                .spec
                .env
                .iter()
                .all(|(key, _)| !key.contains("ANTICHEAT") && !key.contains("_RUNTIME"))
        );

        // Option cochée mais runtime absent : message clair, pas de lancement.
        let seul_proton: Vec<ProtonRuntime> = runtimes
            .iter()
            .filter(|r| r.kind == RuntimeKind::Proton)
            .cloned()
            .collect();
        game.anticheat = AnticheatMode::EasyAntiCheat;
        let err = resolve(&game, &Settings::default(), &seul_proton).unwrap_err();
        assert!(err.contains("EasyAntiCheat"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_runtime_anti_triche_ne_peut_pas_etre_lance_comme_proton() {
        let dir = std::env::temp_dir().join(format!("quark-anti-lance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("jeu.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let root = dir.join("steam");
        std::fs::create_dir_all(&root).unwrap();
        let runtime = ProtonRuntime {
            key: "Proton BattlEye Runtime".to_string(),
            name: "Proton BattlEye Runtime".to_string(),
            version: None,
            path: root.join("steamapps/common/Proton BattlEye Runtime"),
            steam_root: root.clone(),
            kind: RuntimeKind::AntiCheat,
            has_proton_script: false,
        };
        let mut game = Game::new("Jeu", exe.display().to_string());
        game.proton = ProtonMode::Runtime(runtime.key.clone());
        let error = resolve(&game, &Settings::default(), &[runtime]).unwrap_err();
        assert!(error.contains("anti-triche"), "{error}");

        // Un runtime Proton incomplet est refusé avec un message distinct.
        let broken = ProtonRuntime {
            key: "Proton casse".to_string(),
            name: "Proton casse".to_string(),
            version: None,
            path: root.join("steamapps/common/Proton casse"),
            steam_root: root,
            kind: RuntimeKind::Proton,
            has_proton_script: false,
        };
        game.proton = ProtonMode::Runtime(broken.key.clone());
        let error = resolve(&game, &Settings::default(), &[broken]).unwrap_err();
        assert!(error.contains("script `proton`"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_runtime_supprime_se_rabat_sur_un_proton_disponible() {
        let root = std::env::temp_dir().join(format!("quark-runtime-perdu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        faux_runtime(&root, "GE-Proton9-20");
        let exe = root.join("jeu.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let runtimes = detect_in(&root);
        let mut game = Game::new("Jeu", exe.display().to_string());
        game.proton = ProtonMode::Runtime("GE-Proton9-19".to_string());

        let resolu = resolve(&game, &Settings::default(), &runtimes).unwrap();
        assert_eq!(
            resolu.runtime.as_ref().map(|r| r.name.as_str()),
            Some("GE-Proton9-20")
        );
        assert!(
            resolu.warnings.iter().any(|w| w.contains("GE-Proton9-19")),
            "{:?}",
            resolu.warnings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reconnait_les_runtimes_anti_triche_de_heroic_et_des_bibliotheques_secondaires() {
        let base = std::env::temp_dir().join(format!("quark-anti-heroic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let steam = base.join("steam");
        let secondary = base.join("second-library");
        let heroic = base.join("heroic-runtimes");
        faux_anticheat(&steam.join("steamapps/common/BattlEye_Runtime"));
        faux_anticheat(&secondary.join("steamapps/common/EasyAntiCheat_Runtime"));
        faux_anticheat(&heroic.join("eac_runtime"));
        faux_anticheat(&heroic.join("battleye_runtime"));
        std::fs::create_dir_all(steam.join("steamapps/common/UnJeu")).unwrap();

        let mut anti = Vec::new();
        append_anticheat_runtimes(
            &mut anti,
            std::slice::from_ref(&steam),
            &[steam.join("steamapps"), secondary.join("steamapps")],
            std::slice::from_ref(&heroic),
        );
        let names: Vec<&str> = anti.iter().map(|r| r.name.as_str()).collect();
        assert!(
            names.contains(&"BattlEye_Runtime")
                && names.contains(&"EasyAntiCheat_Runtime")
                && names.contains(&"eac_runtime")
                && names.contains(&"battleye_runtime"),
            "{names:?}"
        );
        // La bibliothèque Steam principale est vue à la fois par la racine et
        // par `libraries` : le même dossier n'est gardé qu'une fois.
        assert_eq!(anti.len(), 4, "{names:?}");
        assert!(anti.iter().all(|r| r.kind == RuntimeKind::AntiCheat));

        // Un jeu qui coche les deux trouve les runtimes Steam, y compris dans
        // une bibliothèque secondaire, et n'écrit qu'une variable par anti-triche.
        let exe = base.join("jeu.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let proton = ProtonRuntime {
            key: "proton".to_string(),
            name: "Proton".to_string(),
            version: Some("9.0".to_string()),
            path: steam.join("proton"),
            steam_root: steam.clone(),
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        };
        let mut runtimes = vec![proton.clone()];
        runtimes.extend(anti);
        let mut game = Game::new("Jeu", exe.display().to_string());
        game.anticheat = AnticheatMode::Both;
        let resolu = resolve(&game, &Settings::default(), &runtimes).unwrap();
        let env = &resolu.spec.env;
        let valeur = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            valeur("PROTON_BATTLEYE_RUNTIME"),
            Some(
                steam
                    .join("steamapps/common/BattlEye_Runtime")
                    .display()
                    .to_string()
            )
        );
        assert_eq!(
            valeur("PROTON_EAC_RUNTIME"),
            Some(
                secondary
                    .join("steamapps/common/EasyAntiCheat_Runtime")
                    .display()
                    .to_string()
            )
        );
        assert_eq!(
            env.iter()
                .filter(|(key, _)| key == "PROTON_EAC_RUNTIME")
                .count(),
            1
        );

        // Sans runtime EAC dans Steam, le dossier `eac_runtime` de Heroic prend
        // le relais pour l'option « les deux », comme dans Heroic.
        let mut heroic_only = Vec::new();
        append_anticheat_runtimes(&mut heroic_only, &[], &[], std::slice::from_ref(&heroic));
        let mut runtimes = vec![proton.clone()];
        runtimes.extend(heroic_only);
        let resolu = resolve(&game, &Settings::default(), &runtimes).unwrap();
        let eac = resolu
            .spec
            .env
            .iter()
            .find(|(key, _)| key == "PROTON_EAC_RUNTIME")
            .map(|(_, value)| value.clone());
        assert_eq!(eac, Some(heroic.join("eac_runtime").display().to_string()));

        // Les alias de noms (battle_eye, eacruntime) sont résolus par la même
        // table que les noms Steam/Heroic.
        let aliases = base.join("alias-runtimes");
        faux_anticheat(&aliases.join("battle_eye"));
        faux_anticheat(&aliases.join("eacruntime"));
        let mut alias_runtimes = Vec::new();
        append_anticheat_runtimes(
            &mut alias_runtimes,
            &[],
            &[],
            std::slice::from_ref(&aliases),
        );
        assert_eq!(alias_runtimes.len(), 2, "{alias_runtimes:?}");
        let mut runtimes = vec![proton];
        runtimes.extend(alias_runtimes);
        let resolu = resolve(&game, &Settings::default(), &runtimes).unwrap();
        let env = &resolu.spec.env;
        let valeur = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            valeur("PROTON_BATTLEYE_RUNTIME"),
            Some(aliases.join("battle_eye").display().to_string())
        );
        assert_eq!(
            valeur("PROTON_EAC_RUNTIME"),
            Some(aliases.join("eacruntime").display().to_string())
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn detecte_les_dossiers_anti_triche_sans_script_proton() {
        // Cas réel de Steam : « BattlEye_Runtime » et « EasyAntiCheat_Runtime »
        // n'ont pas forcément de script `proton` dans le dossier.
        let root = std::env::temp_dir().join(format!("quark-anti-nu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for name in ["BattlEye_Runtime", "EasyAntiCheat_Runtime"] {
            faux_anticheat(&root.join("steamapps/common").join(name));
        }

        let runtimes = detect_in(&root);
        assert_eq!(runtimes.len(), 2, "{runtimes:?}");
        assert!(runtimes.iter().all(|r| r.kind == RuntimeKind::AntiCheat));
        assert!(runtimes.iter().all(|r| !r.has_proton_script));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reconnait_les_runtimes_anti_triche_installes_par_steam() {
        // Arborescence réelle des outils Steam : le dossier EAC n'a que `v2/`
        // à sa racine (fichiers dans `v2/lib64/`), celui de BattlEye a
        // `BEClient*.so` et `v1/` (bibliothèques dans `v1/lib64/wine/`).
        // Aucun fichier `version` ni `compatibilitytool.vdf` à la racine.
        let base = std::env::temp_dir().join(format!("quark-anti-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let steam = base.join("steam");
        let secondary = base.join("second-library");
        let eac = steam.join("steamapps/common/Proton EasyAntiCheat Runtime");
        std::fs::create_dir_all(eac.join("v2/lib64")).unwrap();
        std::fs::write(eac.join("v2/lib64/easyanticheat_x64.dll"), b"MZ").unwrap();
        std::fs::write(eac.join("v2/lib64/easyanticheat_x64.so"), b"\x7fELF").unwrap();
        let battleye = secondary.join("steamapps/common/Proton BattlEye Runtime");
        std::fs::create_dir_all(battleye.join("v1/lib64/wine")).unwrap();
        std::fs::write(battleye.join("BEClient.so"), b"\x7fELF").unwrap();
        std::fs::write(battleye.join("BEClient_x64.so"), b"\x7fELF").unwrap();
        std::fs::write(battleye.join("v1/lib64/wine/beclient_x64.dll"), b"MZ").unwrap();

        let mut anti = Vec::new();
        append_anticheat_runtimes(
            &mut anti,
            std::slice::from_ref(&steam),
            &[steam.join("steamapps"), secondary.join("steamapps")],
            &[],
        );
        let names: Vec<&str> = anti.iter().map(|runtime| runtime.name.as_str()).collect();
        assert_eq!(anti.len(), 2, "{names:?}");
        assert!(
            names.contains(&"Proton EasyAntiCheat Runtime")
                && names.contains(&"Proton BattlEye Runtime"),
            "{names:?}"
        );
        assert!(
            anti.iter()
                .all(|runtime| runtime.kind == RuntimeKind::AntiCheat && !runtime.has_proton_script)
        );
        let eac_found = anticheat_runtime(&anti, "easyanticheat").expect("runtime EAC");
        assert_eq!(eac_found.dir(), eac);
        let be_found = anticheat_runtime(&anti, "battleye").expect("runtime BattlEye");
        assert_eq!(be_found.dir(), battleye);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn les_deux_runtimes_anti_triche_sont_independants() {
        let mut mode = AnticheatMode::None;
        mode = mode.with_battleye(true);
        assert!(mode.battleye() && !mode.eac());
        mode = mode.with_eac(true);
        assert!(mode.battleye() && mode.eac());
        assert_eq!(mode, AnticheatMode::Both);
        mode = mode.with_battleye(false);
        assert!(!mode.battleye() && mode.eac());
        mode = mode.with_eac(false);
        assert_eq!(mode, AnticheatMode::None);
    }

    #[test]
    fn l_ordre_des_variables_est_conserve() {
        let env = launch_env(&jeu(vec![
            EnvVar::new("PROTON_LOG", "1"),
            EnvVar::new("WINEDEBUG", "-all"),
        ]));
        assert_eq!(
            env.iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["PROTON_LOG", "WINEDEBUG"]
        );
    }
    fn runtime_gere(root: &Path, key: &str, name: &str, version: Option<&str>) -> ProtonRuntime {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("proton");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        ProtonRuntime {
            key: key.to_string(),
            name: name.to_string(),
            version: version.map(str::to_string),
            path: script,
            steam_root: root.to_path_buf(),
            kind: RuntimeKind::Proton,
            has_proton_script: true,
        }
    }

    #[test]
    fn les_cles_proton_heritees_retrouvent_le_runtime_gere() {
        let root = std::env::temp_dir().join(format!("quark-cles-proton-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let runtimes = vec![
            runtime_gere(&root, "proton", "Proton", Some("9.0-4")),
            runtime_gere(&root, "experimental", "Proton Experimental", None),
            runtime_gere(&root, "cachyos", "Proton CachyOS", None),
            runtime_gere(&root, "ge", "GE-Proton", Some("9-20")),
        ];
        for (legacy, attendu) in [
            ("Proton - Experimental", "experimental"),
            ("Proton-CachyOS Latest", "cachyos"),
            ("Proton-CachyOS Latest-x86_64_v3", "cachyos"),
            ("cachyos", "cachyos"),
            ("GE-Proton9-20", "ge"),
            ("Proton-GE-10", "ge"),
            ("Proton 9.0-4", "proton"),
            ("9.0-4", "proton"),
        ] {
            assert_eq!(
                resolve_runtime(legacy, &runtimes).map(|runtime| runtime.key.as_str()),
                Some(attendu),
                "{legacy}"
            );
        }
        // Clé exacte prioritaire, clé inconnue laissée telle quelle.
        assert_eq!(
            resolve_runtime("ge", &runtimes).map(|runtime| runtime.key.as_str()),
            Some("ge")
        );
        assert!(resolve_runtime("MonRuntime", &runtimes).is_none());
        assert_eq!(
            normalize_runtime_key("Proton-CachyOS Latest", &runtimes),
            "cachyos"
        );
        assert_eq!(normalize_runtime_key("MonRuntime", &runtimes), "MonRuntime");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_migration_reecrit_les_cles_proton_heritees() {
        let root = std::env::temp_dir().join(format!("quark-migre-proton-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let runtimes = vec![
            runtime_gere(&root, "proton", "Proton", Some("9.0-4")),
            runtime_gere(&root, "experimental", "Proton Experimental", None),
            runtime_gere(&root, "cachyos", "Proton CachyOS", None),
        ];
        let mut settings = Settings {
            default_proton: Some("Proton - Experimental".to_string()),
            ..Default::default()
        };
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.proton = ProtonMode::Runtime("Proton-CachyOS Latest-x86_64_v3".to_string());
        let mut inconnu = Game::new("Inconnu", "/tmp/autre.exe");
        inconnu.proton = ProtonMode::Runtime("MonRuntime".to_string());
        let mut natif = Game::new("Natif", "/tmp/natif");
        natif.proton = ProtonMode::Native;
        let mut profiles = vec![crate::config::LaunchProfile {
            proton: Some("GE-Proton9-20".to_string()),
            ..Default::default()
        }];
        let mut games = vec![game, inconnu, natif];
        let changed = migrate_proton_keys(&mut settings, &mut games, &mut profiles, &runtimes);
        assert!(changed);
        assert_eq!(settings.default_proton.as_deref(), Some("experimental"));
        assert_eq!(games[0].proton, ProtonMode::Runtime("cachyos".to_string()));
        assert_eq!(
            games[1].proton,
            ProtonMode::Runtime("MonRuntime".to_string())
        );
        assert_eq!(games[2].proton, ProtonMode::Native);
        // GE-Proton9-20 n'a pas de runtime « ge » détecté ici : la clé reste.
        assert_eq!(profiles[0].proton.as_deref(), Some("GE-Proton9-20"));
        // Deuxième passage : plus rien à migrer.
        assert!(!migrate_proton_keys(
            &mut settings,
            &mut games,
            &mut profiles,
            &runtimes
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_lancement_avec_cle_proton_heritee_ne_signale_plus_de_manque() {
        let root = std::env::temp_dir().join(format!("quark-lance-herite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let exe = root.join("jeu.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let runtimes = vec![
            runtime_gere(&root, "proton", "Proton", Some("9.0-4")),
            runtime_gere(&root, "experimental", "Proton Experimental", None),
        ];
        let mut game = Game::new("Jeu", exe.display().to_string());
        game.proton = ProtonMode::Runtime("Proton - Experimental".to_string());
        let resolu = resolve_with(
            &game,
            &Settings::default(),
            &runtimes,
            outils(false, false, false),
        )
        .unwrap();
        assert_eq!(
            resolu.runtime.as_ref().map(|runtime| runtime.key.as_str()),
            Some("experimental")
        );
        assert!(resolu.warnings.is_empty(), "{:?}", resolu.warnings);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn l_ordre_des_runtimes_anti_triche_suit_steam_puis_bibliotheques_puis_heroic_lutris() {
        let base = std::env::temp_dir().join(format!("quark-anti-ordre-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let steam = base.join("steam");
        let secondary = base.join("second-library");
        let heroic = base.join("heroic-runtimes");
        let lutris = base.join("lutris-runtime");
        // Noms choisis pour que le tri alphabétique contredise la priorité :
        // « eac_runtime » passerait avant « Proton EasyAntiCheat Runtime ».
        faux_anticheat(&steam.join("steamapps/common/Proton EasyAntiCheat Runtime"));
        faux_anticheat(&secondary.join("steamapps/common/eac_runtime"));
        faux_anticheat(&heroic.join("eac_runtime"));
        faux_anticheat(&lutris.join("BattlEye_Runtime"));

        let mut anti = Vec::new();
        append_anticheat_runtimes(
            &mut anti,
            std::slice::from_ref(&steam),
            &[steam.join("steamapps"), secondary.join("steamapps")],
            &[heroic.clone(), lutris.clone()],
        );
        let dirs: Vec<String> = anti
            .iter()
            .map(|runtime| runtime.dir().display().to_string())
            .collect();
        let expected = vec![
            steam.join("steamapps/common/Proton EasyAntiCheat Runtime"),
            secondary.join("steamapps/common/eac_runtime"),
            heroic.join("eac_runtime"),
            lutris.join("BattlEye_Runtime"),
        ]
        .into_iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
        assert_eq!(dirs, expected);

        // Le classement final garde cet ordre pour les anti-triche, même si
        // les Proton sont triés par nom entre eux.
        let mut all = vec![
            runtime_gere(&base, "z", "Proton Zeta", None),
            runtime_gere(&base, "a", "Proton Alpha", None),
        ];
        all.extend(anti);
        sort_runtimes(&mut all);
        let names: Vec<&str> = all.iter().map(|runtime| runtime.name.as_str()).collect();
        assert_eq!(names[0], "Proton Alpha");
        assert_eq!(names[1], "Proton Zeta");
        let anticheat_dirs: Vec<String> = all
            .iter()
            .filter(|runtime| runtime.kind == RuntimeKind::AntiCheat)
            .map(|runtime| runtime.dir().display().to_string())
            .collect();
        assert_eq!(anticheat_dirs, expected);

        // L'alphabet place le dossier Heroic avant le runtime Steam : la
        // résolution doit quand même choisir Steam.
        faux_anticheat(&heroic.join("z_eac_runtime"));
        let mut alpha = vec![
            ProtonRuntime {
                key: "z_eac_runtime".to_string(),
                name: "aaa_eac_runtime".to_string(),
                version: None,
                path: heroic.join("z_eac_runtime"),
                steam_root: heroic.clone(),
                kind: RuntimeKind::AntiCheat,
                has_proton_script: false,
            },
            ProtonRuntime {
                key: "Proton EasyAntiCheat Runtime".to_string(),
                name: "Proton EasyAntiCheat Runtime".to_string(),
                version: None,
                path: steam.join("steamapps/common/Proton EasyAntiCheat Runtime"),
                steam_root: steam.clone(),
                kind: RuntimeKind::AntiCheat,
                has_proton_script: false,
            },
        ];
        alpha.sort_by_key(|runtime| runtime.name.to_lowercase());
        let chosen = anticheat_runtime(&alpha, "easyanticheat").expect("runtime EAC");
        assert_eq!(
            chosen.dir(),
            steam.join("steamapps/common/Proton EasyAntiCheat Runtime")
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn un_dossier_anti_triche_vide_ou_sans_contenu_reconnu_est_ignore() {
        let base = std::env::temp_dir().join(format!("quark-anti-vide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let steam = base.join("steam");
        let heroic = base.join("heroic-runtimes");
        // Dossiers vides ou ne contenant que des fichiers sans rapport, même
        // avec des sous-dossiers de version vides ou neutres.
        std::fs::create_dir_all(steam.join("steamapps/common/EasyAntiCheat_Runtime/v2/lib64"))
            .unwrap();
        std::fs::write(
            steam.join("steamapps/common/EasyAntiCheat_Runtime/v2/lib64/notes.txt"),
            "x",
        )
        .unwrap();
        std::fs::create_dir_all(steam.join("steamapps/common/BattlEye_Runtime/v1/lib64")).unwrap();
        std::fs::write(
            steam.join("steamapps/common/BattlEye_Runtime/notes.txt"),
            "x",
        )
        .unwrap();
        std::fs::create_dir_all(heroic.join("eac_runtime")).unwrap();
        assert!(detect_in(&steam).is_empty(), "{:?}", detect_in(&steam));
        let mut anti = Vec::new();
        append_anticheat_runtimes(&mut anti, &[], &[], std::slice::from_ref(&heroic));
        assert!(anti.is_empty(), "{anti:?}");

        // Avec un contenu anti-triche reconnaissable, le dossier est retenu.
        std::fs::create_dir_all(steam.join("steamapps/common/EasyAntiCheat_Runtime/EasyAntiCheat"))
            .unwrap();
        std::fs::write(
            steam.join("steamapps/common/EasyAntiCheat_Runtime/EasyAntiCheat/EACLauncher.exe"),
            b"MZ",
        )
        .unwrap();
        std::fs::write(heroic.join("eac_runtime/version"), "1.0\n").unwrap();
        let runtimes = detect_in(&steam);
        assert_eq!(runtimes.len(), 1, "{runtimes:?}");
        assert_eq!(runtimes[0].name, "EasyAntiCheat_Runtime");
        let mut anti = Vec::new();
        append_anticheat_runtimes(&mut anti, &[], &[], std::slice::from_ref(&heroic));
        assert_eq!(anti.len(), 1, "{anti:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn les_chemins_xdg_relatifs_sont_ignores() {
        let home = Path::new("/home/jeu");
        let roots = extra_anticheat_roots_from(home, Some("config-relatif"), Some("donnees/rel"));
        assert!(roots.iter().all(|root| root.is_absolute()), "{roots:?}");
        assert!(!roots.iter().any(|root| root.starts_with("config-relatif")));
        assert_eq!(roots[0], home.join(".config/heroic/tools/runtimes"));
        assert_eq!(roots.len(), 5, "{roots:?}");

        let abs = extra_anticheat_roots_from(home, Some(" /mnt/conf \n"), Some("/mnt/donnees"));
        assert_eq!(abs[0], PathBuf::from("/mnt/conf/heroic/tools/runtimes"));
        assert_eq!(abs[1], PathBuf::from("/mnt/donnees/lutris/runtime"));
        // Les valeurs vides ou blanches sont ignorées.
        let empty = extra_anticheat_roots_from(home, Some("  "), Some(""));
        assert_eq!(empty, roots);
    }

    #[test]
    fn le_fichier_de_version_d_un_runtime_est_borne() {
        let root = std::env::temp_dir().join(format!("quark-version-borne-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("steamapps/common/Proton 9.0");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("proton"), "#!/bin/sh\n").unwrap();
        let mut big = String::from("9.0\n");
        big.push_str(&"x".repeat(8192));
        std::fs::write(dir.join("version"), big).unwrap();
        let runtimes = detect_in(&root);
        let version = runtimes[0].version.clone().expect("version lue");
        assert!(
            version.len() <= MAX_VERSION_FILE_BYTES as usize,
            "{}",
            version.len()
        );
        assert!(version.starts_with("9.0"), "{version}");
        // Un fichier vide ne produit pas de version.
        std::fs::write(dir.join("version"), "  \n").unwrap();
        assert!(detect_in(&root)[0].version.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn un_chemin_non_utf8_reste_intact_sans_wrapper() {
        use std::os::unix::ffi::OsStringExt as _;
        let program = PathBuf::from(OsString::from_vec(b"/tmp/jeu-\xff/bin/game".to_vec()));
        let mut extras = Vec::new();
        let mut warnings = Vec::new();
        let spec = finalize(
            program.clone(),
            Vec::new(),
            Vec::new(),
            &crate::config::LaunchOptions::default(),
            Tools::default(),
            &mut extras,
            &mut warnings,
        );
        assert_eq!(spec.program, program);
        assert!(spec.args.is_empty());
    }
}
