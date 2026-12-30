//! Pont synchrone vers le client Epic natif `epicdl` (dépôt
//! `Matheotaku4/epicdl-quarked`).
//!
//! L'ancien adaptateur lançait le CLI Python Legendary et lisait sa sortie.
//! Ici, tout passe par `epicdl::quark::EpicProvider`, dans le processus de
//! Quark : une seule session Epic, des octets réels pour l'avancement et une
//! annulation coopérative. Le pont garde une API synchrone pour le cœur de
//! Quark ; chaque appel s'exécute sur un petit runtime Tokio dédié, jamais sur
//! le runtime asynchrone de l'application.

use crate::providers::model::{
    CapabilityState, GameCapabilities, InstallState, Provider, ProviderGame, ProviderGameKey,
};
use crate::providers::runner::InstallProgress;
use epicdl::config::{Config, Paths};
use epicdl::install::InstallOptions;
use epicdl::quark::{EpicProvider, QuarkAchievementInfo, QuarkCapability, QuarkProviderGame};
use epicdl::saves::{SaveSyncOptions, SaveSyncReport};
use epicdl::util::{CancelToken, ProgressSink};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Message commun aux délais de synchronisation cloud Epic.
const SYNC_TIMEOUT_ERROR: &str = "délai de synchronisation Epic dépassé";
/// Après l'expiration, laisse la synchro s'arrêter proprement (écritures en
/// cours) sans attendre une requête réseau entière.
const SYNC_CANCEL_GRACE: Duration = Duration::from_secs(1);

struct EpicRuntime {
    runtime: tokio::runtime::Runtime,
    provider: Arc<EpicProvider>,
}

impl EpicRuntime {
    fn open() -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("quark-epicdl")
            .enable_all()
            .build()
            .map_err(|_| "moteur Epic indisponible".to_string())?;
        let provider = runtime
            .block_on(async {
                let config = discover_epic_config()?;
                let provider = EpicProvider::new(config).await?;
                // Migration invisible depuis Quark 2.x/Legendary : la session
                // déjà écrite par Quark sert de source, sans nouvelle connexion.
                if !provider.api().has_session().await {
                    let _ = provider.import_legendary_session().await;
                }
                Ok::<_, epicdl::Error>(Arc::new(provider))
            })
            .map_err(friendly)?;
        Ok(Self { runtime, provider })
    }

    fn provider(&self) -> &EpicProvider {
        &self.provider
    }

    fn block_on<F: std::future::Future>(&self, future: F) -> F::Output {
        self.runtime.block_on(future)
    }
}

/// `epicdl::Config::discover()` écrit `config.json` via un fichier temporaire
/// commun au processus. Deux appels simultanés sur une configuration neuve
/// peuvent se disputer ce fichier : on sérialise la découverte.
fn discover_epic_config() -> Result<Config, epicdl::Error> {
    static DISCOVER: Mutex<()> = Mutex::new(());
    let _guard = DISCOVER.lock().unwrap_or_else(|error| error.into_inner());
    Config::discover()
}

fn engine() -> Result<&'static EpicRuntime, String> {
    static ENGINE: OnceLock<Result<EpicRuntime, String>> = OnceLock::new();
    match ENGINE.get_or_init(EpicRuntime::open) {
        Ok(engine) => Ok(engine),
        Err(error) => Err(error.clone()),
    }
}

/// Message utilisateur pour une erreur `epicdl`. Les jetons et les chemins de
/// session ne sortent jamais d'ici.
fn friendly(error: epicdl::Error) -> String {
    match error {
        epicdl::Error::NotSignedIn(_) => {
            "compte Epic non connecté : connecte-le dans Paramètres → Boutiques & outils"
                .to_string()
        }
        epicdl::Error::Cancelled => "téléchargement annulé".to_string(),
        epicdl::Error::NotInstalled(game) => format!("{game} n'est pas installé par epicdl"),
        epicdl::Error::Unsupported(reason) => reason,
        other => other.to_string(),
    }
}

/// Fichier de session écrit par Quark 2.x et Legendary. `epicdl` le lit à la
/// première utilisation, puis garde sa propre session rafraîchie.
pub fn legacy_session_path() -> PathBuf {
    if let Some(custom) = std::env::var_os("LEGENDARY_CONFIG_PATH").map(PathBuf::from) {
        return custom.join("user.json");
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| crate::config::home_dir().join(".config"))
        .join("legendary")
        .join("user.json")
}

/// Page de connexion officielle Epic : le code d'autorisation se copie depuis
/// la réponse JSON, comme avant, mais sans page tierce.
pub fn login_url() -> String {
    epicdl::EpicApi::login_url()
}

pub fn session_present() -> bool {
    Paths::discover()
        .map(|paths| paths.session().is_file())
        .unwrap_or(false)
        || legacy_session_path().is_file()
}

pub fn is_logged_in() -> bool {
    session_present()
}

/// Importe (ou remplace) la session epicdl depuis `user.json`. Appelé après
/// une connexion Quark, pour que les deux chemins partagent le même compte.
pub fn import_session(force: bool) -> Result<(), String> {
    let engine = engine()?;
    engine
        .block_on(async {
            if force {
                let _ = engine.provider().api().logout().await;
            }
            engine.provider().import_legendary_session().await
        })
        .map_err(friendly)?;
    Ok(())
}

pub fn logout() -> Result<(), String> {
    let engine = engine()?;
    engine
        .block_on(engine.provider().api().logout())
        .map_err(friendly)
}

fn convert_capability(capability: QuarkCapability) -> CapabilityState {
    match capability {
        QuarkCapability::Supported => CapabilityState::Supported,
        QuarkCapability::Unsupported(reason) => CapabilityState::Unsupported(reason),
        QuarkCapability::Unknown => CapabilityState::Unknown,
        QuarkCapability::RequiresSetup(reason) => CapabilityState::RequiresSetup(reason),
    }
}

fn convert(game: QuarkProviderGame) -> ProviderGame {
    ProviderGame {
        key: ProviderGameKey {
            provider: Provider::Epic,
            product_id: game.key.product_id,
        },
        title: game.title,
        owned: game.owned,
        install_path: game.install_path,
        install_root: game.install_root,
        custom_save_paths: game.custom_save_paths,
        // La langue et les DLC ne concernent que GOG. Les champs restent
        // présents pour que la configuration garde une forme commune.
        install_language: None,
        install_dlcs: Vec::new(),
        install_state: match game.install_state {
            epicdl::quark::QuarkInstallState::Unknown => InstallState::Unknown,
            epicdl::quark::QuarkInstallState::NotInstalled => InstallState::NotInstalled,
            epicdl::quark::QuarkInstallState::Queued => InstallState::Queued,
            epicdl::quark::QuarkInstallState::Installing => InstallState::Installing,
            epicdl::quark::QuarkInstallState::Installed => InstallState::Installed,
            epicdl::quark::QuarkInstallState::Updating => InstallState::Updating,
            epicdl::quark::QuarkInstallState::Repairing => InstallState::Repairing,
            epicdl::quark::QuarkInstallState::Failed => InstallState::Failed,
        },
        cover_url: game.cover_url,
        install_exe: game.install_exe,
        quark_game_id: game.quark_game_id,
        capabilities: GameCapabilities {
            achievements: convert_capability(game.capabilities.achievements),
            cloud_saves: convert_capability(game.capabilities.cloud_saves),
        },
        last_synced: game.last_synced,
    }
}

/// Nom compact (minuscules, alphanumérique) pour comparer les noms d'applications
/// Epic sans dépendre de la casse, des espaces ou de la ponctuation.
fn compact_name(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

/// Découpe un nom d'application ou un titre en mots : ponctuation, espaces
/// et changements de casse (`SomeFabPlugin` → `some`, `fab`, `plugin`).
/// Contrairement à [`compact_name`], un mot entier reste distinct de ses
/// voisins : `Fable` ne contient pas le mot `fab`.
fn name_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut previous_lower_or_digit = false;
    for ch in value.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            previous_lower_or_digit = false;
            continue;
        }
        if ch.is_ascii_uppercase() && previous_lower_or_digit && !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
        previous_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn is_unreal_asset_name(name: &str) -> bool {
    let compact = compact_name(name);
    if compact.is_empty() {
        return false;
    }
    // Paquets de contenu, exemples et modèles livrés pour Unreal Engine
    // (MetaHuman, City Sample, Lyra, Content Examples…). Ces entrées ne sont
    // pas des jeux jouables et n'ont pas leur place dans la bibliothèque.
    const MARKERS: &[&str] = &[
        "metahuman",
        "citysample",
        "lyrastartergame",
        "contentexamples",
        "stackobot",
        "gameanimationsample",
        "startercontent",
        "enginecontent",
        "unrealengine",
        "unrealmarketplace",
        "unrealeditor",
        "valleyoftheancient",
        "electricdreams",
        "quixelbridge",
        "megascans",
        "twinmotion",
        "realitycapture",
        "realityscan",
        "fabplugin",
        "fabasset",
        "fabcontent",
        "firstpersontemplate",
        "thirdpersontemplate",
    ];
    if MARKERS.iter().any(|marker| compact.contains(marker)) {
        return true;
    }
    // Le mot entier « Fab » (plateforme d'assets d'Epic) : « Fab », « Fab
    // Plugin », « SomeFabContent ». Un titre comme « Fable » n'est pas touché.
    if name_tokens(name).iter().any(|token| token == "fab") {
        return true;
    }
    // Lyra est publié par versions : Lyra_5.0, Lyra_5.1, Lyra_5.2…
    if compact == "lyra" || compact.starts_with("lyra5") || compact.starts_with("lyra4") {
        return true;
    }
    // Pack de contenu / maquette d'architecture / kit d'assets Fab : ces
    // titres ne sont pas des jeux jouables.
    if compact.starts_with("ue") && compact.as_bytes().get(2).is_some_and(u8::is_ascii_digit) {
        return true;
    }
    matches!(
        compact.as_str(),
        "fab" | "bridge" | "ue4" | "ue5" | "unrealengine" | "unrealeditor"
    ) || [
        "architecture",
        "archviz",
        "brutalist",
        "interior",
        "furniturepack",
        "officefurniture",
        "kitbash",
        "materialpack",
        "texturepack",
        "assetpack",
        "contentpack",
        "environmentpack",
        "modularkit",
        "modularbuilding",
        "propspack",
        "uasset",
        "quixel",
        "megascan",
        "fabpack",
    ]
    .iter()
    .any(|marker| compact.contains(marker))
}

/// Vrai si une fiche Epic désigne un paquet de contenu pour Unreal Engine
/// plutôt qu'un jeu (MetaHuman, City Sample, exemples de moteur…).
pub fn is_unreal_asset_package(product_id: &str, title: &str) -> bool {
    is_unreal_asset_name(product_id) || is_unreal_asset_name(title)
}

/// Vrai si le namespace Epic appartient à Unreal Engine ou à Fab.
fn is_unreal_namespace(namespace: &str) -> bool {
    let lower = namespace.trim().to_ascii_lowercase();
    !lower.is_empty()
        && (lower == "ue"
            || lower.starts_with("ue-")
            || lower == "fab"
            || lower.starts_with("fab-")
            || lower.starts_with("fab_")
            || lower.contains("unreal")
            || lower == "89efe5924d3d467c839449ab6ab52e7f")
}

/// Chemins de catégories d'une fiche Epic. Les catégories sont normalement
/// des objets `{ "path": "…" }`, parfois de simples chaînes.
fn catalog_categories(metadata: &serde_json::Value) -> Vec<&str> {
    let Some(categories) = metadata
        .get("categories")
        .and_then(|value| value.as_array())
    else {
        return Vec::new();
    };
    categories
        .iter()
        .filter_map(|category| {
            category
                .as_str()
                .or_else(|| category.get("path").and_then(|path| path.as_str()))
                .or_else(|| category.get("name").and_then(|name| name.as_str()))
        })
        .collect()
}

/// Vrai si un chemin de catégorie désigne la catégorie `games` (par exemple
/// `games` ou `/games/action`).
fn is_game_category(path: &str) -> bool {
    path.split(['/', '\\'])
        .any(|segment| segment.trim().eq_ignore_ascii_case("games"))
}

/// Filtre les entrées du catalogue Epic : namespace `ue` (Fab/Unreal
/// Marketplace), catégories sans `games` (plugins, assets, logiciels) et noms
/// connus de paquets Unreal.
fn is_unreal_catalog_game(game: &epicdl::Game) -> bool {
    if is_unreal_asset_package(&game.app_name, &game.app_title) {
        return true;
    }
    if game.namespace().is_some_and(is_unreal_namespace) {
        return true;
    }
    let paths = catalog_categories(&game.metadata);
    !paths.is_empty() && !paths.iter().any(|path| is_game_category(path))
}

fn convert_catalog_game(
    game: &epicdl::Game,
    installed: Option<&epicdl::InstalledGame>,
    fetched_at: i64,
) -> ProviderGame {
    let mut record = ProviderGame {
        key: ProviderGameKey {
            provider: Provider::Epic,
            product_id: game.app_name.clone(),
        },
        title: game.app_title.clone(),
        owned: true,
        install_path: None,
        install_root: None,
        custom_save_paths: Vec::new(),
        install_language: None,
        install_dlcs: Vec::new(),
        install_state: InstallState::NotInstalled,
        cover_url: game.cover_url(),
        install_exe: None,
        quark_game_id: None,
        capabilities: GameCapabilities {
            achievements: CapabilityState::Supported,
            cloud_saves: if game.supports_cloud_saves() {
                CapabilityState::Supported
            } else {
                CapabilityState::Unsupported("Epic publishes no cloud-save folder".to_string())
            },
        },
        last_synced: Some(fetched_at),
    };
    if let Some(installed) = installed {
        record.install_state = InstallState::Installed;
        record.install_path = Some(installed.install_path.clone());
        record.install_root = Some(installed.install_root.clone());
        record.install_exe = Some(installed.executable_path());
        if let Some(save_path) = installed.save_path.clone() {
            record.custom_save_paths = vec![save_path];
        }
    }
    record
}

pub fn sync_owned(fetched_at: i64) -> Result<Vec<ProviderGame>, String> {
    let engine = engine()?;
    let (games, installed) = engine.block_on(async {
        let games = engine
            .provider()
            .api()
            .library(true)
            .await
            .map_err(friendly)?;
        let installed = engine.provider().list_installed().unwrap_or_default();
        Ok::<_, String>((games, installed))
    })?;
    Ok(games
        .iter()
        .filter(|game| !is_unreal_catalog_game(game))
        .map(|game| {
            let installed = installed
                .iter()
                .find(|record| record.app_name == game.app_name);
            convert_catalog_game(game, installed, fetched_at)
        })
        .collect())
}

pub fn sync_installed(fetched_at: i64) -> Result<Vec<ProviderGame>, String> {
    let engine = engine()?;
    let games = engine
        .block_on(engine.provider().sync_installed())
        .map_err(friendly)?;
    Ok(games
        .into_iter()
        .map(convert)
        .filter(|game| !is_unreal_asset_package(&game.key.product_id, &game.title))
        .map(|mut game| {
            game.last_synced = Some(fetched_at);
            game
        })
        .collect())
}

pub fn installed_versions() -> Result<std::collections::HashMap<String, String>, String> {
    let engine = engine()?;
    let installed = engine
        .block_on(async { engine.provider().list_installed() })
        .map_err(friendly)?;
    Ok(installed
        .into_iter()
        .filter(|game| !game.version.trim().is_empty())
        .map(|game| (game.app_name, game.version))
        .collect())
}

pub fn latest_version(app_name: &str) -> Result<Option<String>, String> {
    let engine = engine()?;
    let game = engine
        .block_on(async { engine.provider().api().game(app_name).await })
        .map_err(friendly)?;
    Ok(game
        .version("Windows")
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_string))
}

pub fn install_size(app_name: &str) -> Result<Option<u64>, String> {
    let engine = engine()?;
    engine
        .block_on(engine.provider().install_size(app_name))
        .map(Some)
        .map_err(friendly)
}

fn stage_label(stage: &str) -> String {
    match stage {
        "preparing" => "Préparation…",
        "downloading" => "Téléchargement",
        "verifying" => "Vérification",
        "repairing" => "Réparation",
        "finishing" => "Installation terminée",
        _ => stage,
    }
    .to_string()
}

fn format_eta(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn progress_sink(progress: Arc<Mutex<InstallProgress>>) -> ProgressSink {
    Arc::new(move |event| {
        let mut current = progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        current.percent = event.percent();
        current.stage = stage_label(&event.stage);
        current.speed = event.speed_text();
        current.eta = event.eta_seconds().map(format_eta);
        current.written = Some(event.downloaded_bytes);
        current.total = Some(event.total_bytes);
    })
}

/// Relaie l'annulation de Quark vers le jeton coopératif d'epicdl, sans tuer
/// de processus au milieu d'une écriture.
fn cancel_bridge(cancel: Arc<AtomicBool>) -> (CancelToken, Arc<AtomicBool>) {
    let token = CancelToken::new();
    let done = Arc::new(AtomicBool::new(false));
    let watcher = {
        let token = token.clone();
        let done = done.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    token.cancel();
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        })
    };
    // Le thread se termine au plus tard quand `done` passe à vrai ; il n'est
    // pas joint ici pour garder la valeur de retour simple. Il ne touche qu'un
    // AtomicBool et un jeton cloné.
    drop(watcher);
    (token, done)
}

pub fn install(
    app_name: &str,
    base_path: &Path,
    progress: Arc<Mutex<InstallProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let engine = engine()?;
    let options = InstallOptions {
        base_path: base_path.to_path_buf(),
        folder: None,
        workers: engine.provider().api().config().settings.max_workers,
        // Une mise à jour réutilise le dossier existant ; `force` ne sert
        // qu'à réinstaller un jeu déjà à jour, ce que Quark ne demande pas.
        force: false,
        verify_after: false,
    };
    let (token, done) = cancel_bridge(cancel);
    let result = engine
        .block_on(
            engine
                .provider()
                .install(app_name, options, progress_sink(progress), token),
        )
        .map_err(friendly);
    done.store(true, Ordering::Relaxed);
    result.map(|_| ())
}

/// Vérifie les fichiers installés et retélécharge seulement ceux qui manquent
/// ou qui sont corrompus. Le rapport renvoyé est l'état après réparation.
pub fn repair(
    app_name: &str,
    progress: Arc<Mutex<InstallProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<epicdl::install::VerifyReport, String> {
    let engine = engine()?;
    let (token, done) = cancel_bridge(cancel);
    let result = engine
        .block_on(
            engine
                .provider()
                .repair(app_name, progress_sink(progress), token),
        )
        .map(|report| report.after)
        .map_err(friendly);
    done.store(true, Ordering::Relaxed);
    result
}

pub fn achievements(
    app_name: &str,
) -> Result<crate::providers::achievements::AchievementInfo, String> {
    let engine = engine()?;
    let info: QuarkAchievementInfo = engine
        .block_on(engine.provider().achievements(app_name))
        .map_err(friendly)?;
    Ok(crate::providers::achievements::AchievementInfo {
        total: info.total,
        unlocked: info.unlocked,
        rows: info
            .rows
            .into_iter()
            .map(|row| crate::providers::achievements::AchievementRow {
                key: row.key,
                id: row.id,
                name: row.name,
                description: row.description,
                unlocked: row.unlocked,
                progress: row.progress,
                session: row.session,
                rarity: row.rarity,
                icon_url: row.icon_url,
                icon_path: row.icon_path,
            })
            .collect(),
    })
}

pub fn playtime(app_name: &str) -> Result<u64, String> {
    let engine = engine()?;
    engine
        .block_on(engine.provider().playtime(app_name))
        .map_err(friendly)
}

pub fn cover_url(app_name: &str) -> Result<String, String> {
    let engine = engine()?;
    let game = engine
        .block_on(async { engine.provider().api().game(app_name).await })
        .map_err(friendly)?;
    game.cover_url()
        .ok_or_else(|| "fiche Epic sans couverture".to_string())
}

pub fn hero_url(app_name: &str) -> Result<String, String> {
    let engine = engine()?;
    let game = engine
        .block_on(async { engine.provider().api().game(app_name).await })
        .map_err(friendly)?;
    game.hero_url()
        .ok_or_else(|| "fiche Epic sans illustration large".to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EpicLaunchParameters {
    pub game_parameters: Vec<String>,
    pub egl_parameters: Vec<String>,
}

/// Installation écrite par Quark 2.x/Legendary et absente du registre epicdl.
/// Quark la décrit pour qu'epicdl puisse la lancer sans re-télécharger le jeu.
#[derive(Debug, Clone)]
pub struct LegacyInstall {
    pub app_name: String,
    pub title: String,
    pub install_path: PathBuf,
    pub install_root: Option<PathBuf>,
    pub install_exe: Option<PathBuf>,
    pub save_path: Option<PathBuf>,
}

impl LegacyInstall {
    pub fn from_game(record: &ProviderGame) -> Option<Self> {
        let install_path = record.install_path.clone().filter(|path| path.is_dir())?;
        Some(Self {
            app_name: record.key.product_id.clone(),
            title: record.title.clone(),
            install_path,
            install_root: record.install_root.clone(),
            install_exe: record.install_exe.clone(),
            save_path: record.custom_save_paths.first().cloned(),
        })
    }
}

fn registry_value(path: &Path) -> Result<serde_json::Value, String> {
    match std::fs::read(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(json!({ "format_version": 1, "games": {} }))
        }
        Err(_) => Err("registre Epic illisible".to_string()),
        Ok(bytes) => {
            let value: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|_| "registre Epic illisible".to_string())?;
            if value.get("games").is_some_and(|games| games.is_object()) {
                Ok(value)
            } else {
                Err("registre Epic illisible".to_string())
            }
        }
    }
}

static REGISTRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_registry(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    use std::io::Write as _;
    let _guard = REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let parent = path
        .parent()
        .ok_or_else(|| "dossier du registre Epic introuvable".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|_| "dossier du registre Epic inaccessible".to_string())?;
    let temp = parent.join(format!(
        ".installed-{}-{}.tmp",
        std::process::id(),
        crate::config::new_id()
    ));
    let bytes =
        serde_json::to_vec_pretty(value).map_err(|_| "registre Epic illisible".to_string())?;
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let result = (|| -> Result<(), String> {
        let mut file = options
            .open(&temp)
            .map_err(|_| "registre Epic non enregistrable".to_string())?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "registre Epic non enregistrable".to_string())?;
        drop(file);
        std::fs::rename(&temp, path).map_err(|_| "registre Epic non enregistrable".to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn seed_one(engine: &EpicRuntime, legacy: &LegacyInstall) -> Result<(), String> {
    let paths = engine.provider().api().config().paths.clone();
    let registry_path = paths.registry();
    let mut registry = registry_value(&registry_path)?;
    if registry["games"]
        .get(&legacy.app_name)
        .is_some_and(|entry| entry.is_object())
    {
        return Ok(());
    }
    let game = engine
        .block_on(async { engine.provider().api().game(&legacy.app_name).await })
        .map_err(friendly)?;
    let executable = legacy
        .install_exe
        .as_deref()
        .and_then(|path| path.strip_prefix(&legacy.install_path).ok())
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .filter(|path| !path.is_empty())
        .or_else(|| {
            legacy
                .install_exe
                .as_deref()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().to_string())
        })
        .unwrap_or_default();
    let install_root = legacy
        .install_root
        .clone()
        .or_else(|| legacy.install_path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| legacy.install_path.clone());
    let now = crate::config::now_ts();
    let entry = json!({
        "app_name": &legacy.app_name,
        "title": &legacy.title,
        "install_path": &legacy.install_path,
        "install_root": install_root,
        "version": game.version("Windows").unwrap_or_default(),
        "platform": "Windows",
        "executable": executable,
        "install_size": 0,
        "can_run_offline": game.can_run_offline(),
        "requires_ot": game.requires_ownership_token(),
        "save_path": &legacy.save_path,
        "manifest_path": legacy.install_path.join(".epicdl/manifest.bin"),
        "base_urls": &game.base_urls,
        "launch_parameters": "",
        "namespace": game.namespace().unwrap_or_default(),
        "catalog_item_id": game.catalog_item_id().unwrap_or_default(),
        "deployment_id": &game.deployment_id,
        "installed_at": now,
        "updated_at": now,
    });
    registry["games"][&legacy.app_name] = entry;
    write_registry(&registry_path, &registry)
}

/// Enregistre les installations faites par Legendary avant la migration. Sans
/// cela, epicdl refuserait de lancer un jeu pourtant présent sur le disque.
pub fn seed_installed(legacy: &[LegacyInstall]) {
    let Ok(engine) = engine() else {
        return;
    };
    for install in legacy {
        let _ = seed_one(engine, install);
    }
}

pub fn launch_parameters(
    app_name: &str,
    legacy: Option<&LegacyInstall>,
) -> Result<EpicLaunchParameters, String> {
    let engine = engine()?;
    if let Some(legacy) = legacy {
        let _ = seed_one(engine, legacy);
    }
    let parameters = engine
        .block_on(
            engine
                .provider()
                .launch_parameters(app_name, false, Vec::new()),
        )
        .map_err(friendly)?;
    Ok(EpicLaunchParameters {
        game_parameters: parameters.game_parameters,
        egl_parameters: parameters.egl_parameters,
    })
}

/// Résultat lisible d'une synchronisation cloud Epic.
#[derive(Debug, Clone, Default)]
pub struct CloudOutcome {
    pub action: String,
    pub local_path: PathBuf,
    pub local_timestamp: Option<i64>,
    pub cloud_timestamp: Option<i64>,
    pub cloud_manifest: Option<String>,
    pub backup_path: Option<PathBuf>,
    pub files_uploaded: usize,
    pub files_downloaded: usize,
    pub bytes: u64,
}

impl CloudOutcome {
    fn from_report(report: SaveSyncReport) -> Self {
        Self {
            action: report.action,
            local_path: report.local_path,
            local_timestamp: report.local_timestamp,
            cloud_timestamp: report.cloud_timestamp,
            cloud_manifest: report.cloud_manifest,
            backup_path: report.backup_path,
            files_uploaded: report.files_uploaded,
            files_downloaded: report.files_downloaded,
            bytes: report.bytes,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudDirection {
    Both,
    DownloadOnly,
    UploadOnly,
    ForceDownload,
}

fn save_options(
    app_name: &str,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
    direction: CloudDirection,
    dry_run: bool,
) -> SaveSyncOptions {
    SaveSyncOptions {
        app_name: app_name.to_string(),
        wine_prefix: wine_prefix.map(Path::to_path_buf),
        save_path: save_path.map(Path::to_path_buf),
        force_upload: direction == CloudDirection::UploadOnly,
        force_download: direction == CloudDirection::ForceDownload,
        backup: true,
        dry_run,
    }
}

/// Échéance unique d'une synchro cloud Epic, partagée entre l'aperçu de
/// conflit et la copie.
#[derive(Clone, Copy)]
pub struct SyncDeadline(Instant);

impl SyncDeadline {
    pub fn after(timeout: Duration) -> Self {
        Self(Instant::now() + timeout)
    }

    pub fn remaining(self) -> Result<Duration, String> {
        let left = self.0.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(SYNC_TIMEOUT_ERROR.to_string())
        } else {
            Ok(left)
        }
    }
}

/// `epicdl` a des délais par requête, mais aucun plafond global : une grosse
/// sauvegarde pourrait retarder le lancement de plusieurs minutes. Le délai
/// couvre l'appel entier ; à l'échéance, le jeton d'annulation est activé et
/// la synchro dispose d'une courte grâce pour finir proprement.
async fn run_bounded<F, T>(future: F, cancel: CancelToken, timeout: Duration) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    if timeout.is_zero() {
        return Err(SYNC_TIMEOUT_ERROR.to_string());
    }
    let mut future = std::pin::pin!(future);
    match tokio::time::timeout(timeout, future.as_mut()).await {
        Ok(result) => result,
        Err(_) => {
            cancel.cancel();
            let _ = tokio::time::timeout(SYNC_CANCEL_GRACE, future.as_mut()).await;
            Err(SYNC_TIMEOUT_ERROR.to_string())
        }
    }
}

fn run_sync(
    engine: &EpicRuntime,
    options: SaveSyncOptions,
    timeout: Duration,
) -> Result<CloudOutcome, String> {
    if timeout.is_zero() {
        return Err(SYNC_TIMEOUT_ERROR.to_string());
    }
    let cancel = CancelToken::new();
    let future_cancel = cancel.clone();
    let result = engine.block_on(run_bounded(
        async move {
            engine
                .provider()
                .sync_saves(options, Arc::new(|_| {}), future_cancel)
                .await
                .map_err(friendly)
        },
        cancel,
        timeout,
    ));
    result.map(CloudOutcome::from_report)
}

/// Dossier de sauvegarde local résolu par epicdl (dossier publié par Epic,
/// jetons Wine remplacés dans le préfixe fourni). Utile quand l'utilisateur
/// n'a pas choisi de dossier personnalisé.
pub fn save_target_path(app_name: &str, wine_prefix: Option<&Path>) -> Result<PathBuf, String> {
    let engine = engine()?;
    let target = engine
        .block_on(engine.provider().save_target(app_name, wine_prefix))
        .map_err(friendly)?;
    Ok(target.path)
}

/// Synchronisation cloud. `DownloadOnly` ne remonte jamais la copie locale :
/// un essai à blanc décide d'abord si le cloud est réellement plus récent.
/// Le délai est une échéance globale, partagée entre l'aperçu et la copie.
pub fn sync_saves(
    app_name: &str,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
    direction: CloudDirection,
    timeout: Duration,
) -> Result<CloudOutcome, String> {
    let deadline = SyncDeadline::after(timeout);
    let engine = engine()?;
    match direction {
        CloudDirection::UploadOnly | CloudDirection::ForceDownload => run_sync(
            engine,
            save_options(app_name, save_path, wine_prefix, direction, false),
            deadline.remaining()?,
        ),
        CloudDirection::DownloadOnly => {
            let preview = run_sync(
                engine,
                save_options(app_name, save_path, wine_prefix, direction, true),
                deadline.remaining()?,
            )?;
            if preview.action == "download" {
                run_sync(
                    engine,
                    save_options(
                        app_name,
                        save_path,
                        wine_prefix,
                        CloudDirection::ForceDownload,
                        false,
                    ),
                    deadline.remaining()?,
                )
            } else {
                Ok(preview)
            }
        }
        CloudDirection::Both => run_sync(
            engine,
            save_options(app_name, save_path, wine_prefix, direction, false),
            deadline.remaining()?,
        ),
    }
}

/// Nom du manifeste cloud le plus récent (ou `None` s'il n'y a aucune
/// sauvegarde cloud). L'essai à blanc d'epicdl ne renvoie pas ce nom : cette
/// interrogation permet de comparer le cloud au marqueur de la dernière synchro.
pub fn latest_cloud_manifest(app_name: &str, timeout: Duration) -> Result<Option<String>, String> {
    let engine = engine()?;
    let listing = engine.block_on(async {
        let result =
            tokio::time::timeout(timeout, engine.provider().api().cloud_saves(app_name, true))
                .await;
        match result {
            Ok(Ok(listing)) => Ok(listing),
            Ok(Err(error)) => Err(friendly(error)),
            Err(_) => Err(SYNC_TIMEOUT_ERROR.to_string()),
        }
    })?;
    Ok(listing
        .files
        .keys()
        .filter(|key| {
            key.contains("/manifests/") && key.to_ascii_lowercase().ends_with(".manifest")
        })
        .max()
        .cloned())
}

/// Essai à blanc utilisé pour détecter un vrai conflit avant toute écriture.
pub fn preview_saves(
    app_name: &str,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
    timeout: Duration,
) -> Result<CloudOutcome, String> {
    let deadline = SyncDeadline::after(timeout);
    let engine = engine()?;
    run_sync(
        engine,
        save_options(app_name, save_path, wine_prefix, CloudDirection::Both, true),
        deadline.remaining()?,
    )
}

pub fn overlay_status(prefix: Option<&Path>) -> Result<epicdl::overlay::OverlayStatus, String> {
    let config = discover_epic_config().map_err(friendly)?;
    Ok(epicdl::overlay::status(&config, prefix))
}

pub fn install_overlay(
    progress: Arc<Mutex<InstallProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<PathBuf, String> {
    let engine = engine()?;
    let (token, done) = cancel_bridge(cancel);
    let result = engine
        .block_on(
            engine
                .provider()
                .install_overlay(None, progress_sink(progress), token),
        )
        .map_err(friendly);
    done.store(true, Ordering::Relaxed);
    result
}

pub fn enable_overlay(prefix: &Path) -> Result<PathBuf, String> {
    let engine = engine()?;
    engine
        .block_on(async { engine.provider().enable_overlay(prefix) })
        .map_err(friendly)
}

/// Fusionne la bibliothèque Epic rafraîchie avec l'état local. Une
/// installation présente sur le disque reste installée même si epicdl ne la
/// connaît pas encore (migration depuis Legendary).
pub fn merge_epic_with_verified_installs(
    existing: &[ProviderGame],
    refreshed_owned: &[ProviderGame],
    verified_installed: &[ProviderGame],
) -> Vec<ProviderGame> {
    // Purge aussi les fiches Epic Unreal déjà enregistrées dans la config.
    let existing: Vec<ProviderGame> = existing
        .iter()
        .filter(|game| {
            game.key.provider != Provider::Epic
                || !is_unreal_asset_package(&game.key.product_id, &game.title)
        })
        .cloned()
        .collect();
    let existing = existing.as_slice();
    let refreshed = refreshed_owned
        .iter()
        .filter(|game| !is_unreal_asset_package(&game.key.product_id, &game.title))
        .map(|incoming| {
            let mut game = incoming.clone();
            if let Some(previous) = existing
                .iter()
                .find(|previous| previous.key == incoming.key)
            {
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
                    game.install_state = previous.install_state;
                    game.install_path = previous.install_path.clone();
                } else if game.install_path.is_none() {
                    game.install_path = previous.install_path.clone();
                }
                let mut custom_paths = previous.custom_save_paths.clone();
                for path in &game.custom_save_paths {
                    if !custom_paths.contains(path) {
                        custom_paths.push(path.clone());
                    }
                }
                game.custom_save_paths = custom_paths;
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
                game.install_language = previous.install_language.clone();
                game.install_dlcs = previous.install_dlcs.clone();
                if game.capabilities.achievements == CapabilityState::Unknown {
                    game.capabilities.achievements = previous.capabilities.achievements.clone();
                }
                if game.capabilities.cloud_saves == CapabilityState::Unknown {
                    game.capabilities.cloud_saves = previous.capabilities.cloud_saves.clone();
                }
            }
            game
        });
    let mut merged: Vec<ProviderGame> = existing
        .iter()
        .filter(|game| game.key.provider != Provider::Epic)
        .cloned()
        .collect();
    for game in refreshed {
        if let Some(previous) = merged.iter_mut().find(|previous| previous.key == game.key) {
            *previous = game;
        } else {
            merged.push(game);
        }
    }
    for installed in verified_installed {
        if is_unreal_asset_package(&installed.key.product_id, &installed.title) {
            continue;
        }
        if let Some(previous) = merged
            .iter_mut()
            .find(|previous| previous.key == installed.key)
        {
            let mut custom_paths = previous.custom_save_paths.clone();
            for path in &installed.custom_save_paths {
                if !custom_paths.contains(path) {
                    custom_paths.push(path.clone());
                }
            }
            let quark_game_id = previous.quark_game_id.clone();
            let install_language = previous.install_language.clone();
            let install_dlcs = previous.install_dlcs.clone();
            *previous = installed.clone();
            previous.custom_save_paths = custom_paths;
            previous.install_language = install_language;
            previous.install_dlcs = install_dlcs;
            if previous.quark_game_id.is_none() {
                previous.quark_game_id = quark_game_id;
            }
        } else {
            merged.push(installed.clone());
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_reponse_epicdl_se_projette_sur_le_modele_quark() {
        let raw = json!({
            "key": {"provider": "epic", "product_id": "App"},
            "title": "Un jeu",
            "owned": true,
            "install_path": "/games/App",
            "install_root": "/games",
            "custom_save_paths": [],
            "install_state": "installed",
            "cover_url": "https://cdn/cover.jpg",
            "install_exe": "/games/App/Game.exe",
            "capabilities": {
                "achievements": {"state": "supported"},
                "cloud_saves": {"state": "unsupported", "reason": "none"}
            }
        });
        let game: QuarkProviderGame = serde_json::from_value(raw).unwrap();
        let converted = convert(game);
        assert_eq!(converted.key.provider, Provider::Epic);
        assert_eq!(converted.install_state, InstallState::Installed);
        assert_eq!(
            converted.capabilities.achievements,
            CapabilityState::Supported
        );
        assert_eq!(
            converted.capabilities.cloud_saves,
            CapabilityState::Unsupported("none".to_string())
        );
    }

    #[test]
    fn les_paquets_unreal_ne_sont_pas_des_jeux() {
        for (app, title) in [
            ("CitySample", "City Sample"),
            ("CitySample_5.4", "City Sample 5.4"),
            ("MetaHuman", "MetaHuman"),
            ("MetaHuman_5.5", "MetaHuman Creator"),
            ("Lyra_5.2", "Lyra Starter Game"),
            ("ContentExamples", "Content Examples"),
            ("StackOBot", "Stack O Bot"),
            ("GameAnimationSample", "Game Animation Sample"),
            (
                "BrutalistArchitectureOffice",
                "Brutalist Architecture Office",
            ),
            ("ModernArchitecturePack", "Modern Architecture Vol. 2"),
            ("QuixelMegascansOffice", "Quixel Megascans Office Furniture"),
            ("UE_5.4", "Unreal Engine 5.4"),
            ("Fab", "Fab"),
            ("FabPlugin", "Fab Plugin"),
            ("SomeFabContent", "Some Fab Content"),
            ("FabAsset_123", "Fab Asset 123"),
            ("RealityScan", "RealityScan"),
            ("UE5", "UE5 Editor"),
        ] {
            assert!(
                is_unreal_asset_package(app, title),
                "{app} / {title} devrait être exclu"
            );
        }
        for (app, title) in [
            ("HollowKnight", "Hollow Knight"),
            ("Fortnite", "Fortnite"),
            ("Satisfactory", "Satisfactory"),
            ("AlanWake2", "Alan Wake 2"),
            ("Fable", "Fable"),
            ("Fabulous", "Fabulous"),
            // « Unreal » seul est un vrai jeu d'Epic, pas un paquet du moteur.
            ("Unreal", "Unreal"),
            ("UnrealTournament", "Unreal Tournament"),
        ] {
            assert!(
                !is_unreal_asset_package(app, title),
                "{app} / {title} ne doit pas être exclu"
            );
        }
    }

    #[test]
    fn le_catalogue_epic_filtre_les_categories_unreal() {
        let mut plugin = epicdl::Game {
            app_name: "SomeFabPlugin".to_string(),
            app_title: "Some Fab Plugin".to_string(),
            metadata: json!({
                "namespace": "some-fab-ns",
                "categories": [{"path": "plugins"}, {"path": "applications"}]
            }),
            ..Default::default()
        };
        assert!(is_unreal_catalog_game(&plugin));
        plugin.metadata = json!({
            "namespace": "ue",
            "categories": [{"path": "games"}]
        });
        assert!(is_unreal_catalog_game(&plugin));
        let mut fab_asset = epicdl::Game {
            app_name: "BrutalistArchitectureOffice".to_string(),
            app_title: "Brutalist Architecture Office".to_string(),
            metadata: json!({"namespace": "fab-assets"}),
            ..Default::default()
        };
        assert!(is_unreal_catalog_game(&fab_asset));
        fab_asset.metadata = json!({"namespace": "89efe5924d3d467c839449ab6ab52e7f"});
        fab_asset.app_name = "SomeTool".to_string();
        fab_asset.app_title = "Some Tool".to_string();
        assert!(is_unreal_catalog_game(&fab_asset));
        // Namespaces Fab avec suffixe : ils désignent aussi des assets.
        let mut fab_prefixed = epicdl::Game {
            app_name: "GenericPack".to_string(),
            app_title: "Generic Pack".to_string(),
            metadata: json!({"namespace": "fab-production"}),
            ..Default::default()
        };
        assert!(is_unreal_catalog_game(&fab_prefixed));
        // Catégorie d'asset sans `games` : exclue.
        fab_prefixed.metadata = json!({"namespace": "other-ns", "categories": ["plugins"]});
        assert!(is_unreal_catalog_game(&fab_prefixed));
        let game = epicdl::Game {
            app_name: "RealGame".to_string(),
            app_title: "Real Game".to_string(),
            metadata: json!({
                "namespace": "real-ns",
                "categories": [{"path": "public"}, {"path": "games"}, {"path": "applications"}]
            }),
            ..Default::default()
        };
        assert!(!is_unreal_catalog_game(&game));
        // Chemin de catégorie imbriqué : reste un jeu.
        let nested = epicdl::Game {
            app_name: "NestedGame".to_string(),
            app_title: "Nested Game".to_string(),
            metadata: json!({"namespace": "real-ns", "categories": [{"path": "/games/action"}]}),
            ..Default::default()
        };
        assert!(!is_unreal_catalog_game(&nested));
        // Un éditeur dont le nom commence par « fab » n'est pas Fab.
        let fabraz = epicdl::Game {
            app_name: "FabrazGame".to_string(),
            app_title: "Fabraz Game".to_string(),
            metadata: json!({
                "namespace": "fabraz",
                "categories": [{"path": "games"}]
            }),
            ..Default::default()
        };
        assert!(!is_unreal_catalog_game(&fabraz));
    }

    #[test]
    fn le_budget_de_synchro_expire_a_l_echeance() {
        assert!(
            SyncDeadline::after(Duration::from_secs(5))
                .remaining()
                .is_ok()
        );
        assert_eq!(
            SyncDeadline::after(Duration::ZERO).remaining().unwrap_err(),
            SYNC_TIMEOUT_ERROR
        );
    }

    #[test]
    fn le_delai_borne_une_synchro_bloquee_et_renvoie_le_message() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let start = Instant::now();
        let result: Result<(), String> = runtime.block_on(run_bounded(
            std::future::pending::<Result<(), String>>(),
            CancelToken::new(),
            Duration::from_millis(25),
        ));
        assert_eq!(result.unwrap_err(), SYNC_TIMEOUT_ERROR);
        let elapsed = start.elapsed();
        assert!(elapsed >= Duration::from_millis(25));
        assert!(
            elapsed < Duration::from_secs(2),
            "arrêt borné : {elapsed:?}"
        );
    }

    #[test]
    fn un_registre_epic_corrompu_est_refuse_et_conserve() {
        let dir = std::env::temp_dir().join(format!(
            "quark-epic-registry-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("absent.json");
        assert!(registry_value(&missing).unwrap()["games"].is_object());
        let path = dir.join("installed.json");
        std::fs::write(&path, "{\"games\":[]}").unwrap();
        assert!(registry_value(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"games\":[]}");
        assert!(write_registry(&path, &json!({"format_version": 1, "games": {}})).is_ok());
        assert!(registry_value(&path).unwrap()["games"].is_object());
        let entries = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(entries, 1, "un fichier temporaire est resté");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_chemin_de_session_legacy_reste_lu_sans_runtime() {
        let path = legacy_session_path();
        assert!(path.ends_with("legendary/user.json") || path.ends_with("user.json"));
    }

    #[test]
    fn une_installation_legendary_reste_installee_apres_la_migration() {
        let root = std::env::temp_dir().join(format!(
            "quark-epic-merge-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let key = ProviderGameKey {
            provider: Provider::Epic,
            product_id: "App".to_string(),
        };
        let previous = ProviderGame {
            key: key.clone(),
            title: "Un jeu".to_string(),
            owned: true,
            install_path: Some(root.clone()),
            install_state: InstallState::Installed,
            install_exe: Some(root.join("Game.exe")),
            quark_game_id: Some("q1".to_string()),
            ..ProviderGame::default()
        };
        let refreshed = ProviderGame {
            key,
            title: "Un jeu".to_string(),
            owned: true,
            install_state: InstallState::NotInstalled,
            ..ProviderGame::default()
        };
        let merged = merge_epic_with_verified_installs(&[previous], &[refreshed], &[]);
        assert_eq!(merged[0].install_state, InstallState::Installed);
        assert_eq!(merged[0].quark_game_id.as_deref(), Some("q1"));
        let _ = std::fs::remove_dir_all(root);
    }
}
