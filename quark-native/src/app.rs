//! État de l'application et actions (hors rendu des vues).

use crate::backend::{self, BackendEvent, Jobs, ModAction, SessionHandle};
use crate::extra_catalog;
use crate::extra_cloud;
use crate::extra_maintenance;
use crate::extra_metadata;
use crate::extra_providers;
use crate::fixtures;
use crate::gamepad::{DeckStatus, PadAction};
use crate::i18n::{self, tf, tr};
use crate::keys;
use crate::shots::Shot;
use crate::theme::Theme;
use crate::tray::{TrayAction, TrayService};
use quark::config::{
    self, AssetKind, DetailTab, Game, GameStatus, HomeSort, Library, ProtonMode, UiLanguage,
};
use quark::diagnostics::DoctorReport;
use quark::disk::DiskReport;
use quark::download_queue::DownloadQueue;
use quark::ludusavi::BackupEntry;
use quark::maintenance::Check;
use quark::news::NewsItem;
use quark::profile::ImportCategories;
use quark::proton;
use quark::proton_manager::{ChannelStatus, InstallProgress};
use quark::providers::{
    self, covers, credentials, epic_bridge, gog,
    model::{InstallState, Provider, ProviderGameKey},
    tools as provider_tools,
};
use quark::steam_store::{StoreItem, StoreSnapshot};
use quark::{recomp, session, steamlib, sysdeps, update, winetricks};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Navigation et filtres
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    Store,
    MyGames,
    Library,
    Downloads,
    Settings,
    /// Accueil console (Big Picture) : hors barre d'onglets.
    BigPicture,
}

impl View {
    pub const ALL: [View; 6] = [
        View::Home,
        View::Store,
        View::MyGames,
        View::Library,
        View::Downloads,
        View::Settings,
    ];

    pub fn label(self) -> &'static str {
        tr(match self {
            View::Home => "nav.home",
            View::Store => "nav.store",
            View::MyGames => "nav.mygames",
            View::Library => "nav.library",
            View::Downloads => "nav.downloads",
            View::Settings => "nav.settings",
            View::BigPicture => "bp.consoleHome",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Defaults,
    InGame,
    Artwork,
    Saves,
    Stores,
    Extensions,
    Stats,
    Disk,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 10] = [
        SettingsTab::General,
        SettingsTab::Defaults,
        SettingsTab::InGame,
        SettingsTab::Artwork,
        SettingsTab::Saves,
        SettingsTab::Stores,
        SettingsTab::Extensions,
        SettingsTab::Stats,
        SettingsTab::Disk,
        SettingsTab::About,
    ];

    pub fn label(self) -> &'static str {
        tr(match self {
            SettingsTab::General => "settings.tab.general",
            SettingsTab::Defaults => "settings.tab.defaults",
            SettingsTab::InGame => "settings.tab.ingame",
            SettingsTab::Artwork => "settings.tab.artwork",
            SettingsTab::Saves => "settings.tab.saves",
            SettingsTab::Stores => "settings.tab.stores",
            SettingsTab::Extensions => "settings.tab.extensions",
            SettingsTab::Stats => "settings.tab.stats",
            SettingsTab::Disk => "settings.tab.disk",
            SettingsTab::About => "settings.tab.about",
        })
    }
}

/// Délais des tâches de démarrage, comme l'ancienne interface Tauri.
pub const STARTUP_IDS_DELAY: Duration = Duration::from_millis(2500);
/// Nombre de jeux de boutique affichés avant « Charger plus » (PV_PAGE Tauri).
pub const MYGAMES_PAGE: usize = 24;
pub const STARTUP_ARTWORK_DELAY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameTab {
    Overview,
    Media,
    Activity,
    Notes,
    Launch,
    Log,
    News,
    Saves,
    Achievements,
    Shots,
    Mods,
}

impl GameTab {
    /// Mêmes onglets et même ordre que la fiche Tauri. L'onglet Sauvegardes
    /// interne reste rendu par le mode capture, mais le panneau est intégré
    /// à l'onglet Lancement comme dans Tauri.
    pub const ALL: [GameTab; 10] = [
        GameTab::Overview,
        GameTab::Media,
        GameTab::Shots,
        GameTab::Achievements,
        GameTab::News,
        GameTab::Activity,
        GameTab::Notes,
        GameTab::Launch,
        GameTab::Log,
        GameTab::Mods,
    ];

    pub fn label(self) -> &'static str {
        tr(match self {
            GameTab::Overview => "x.overview",
            GameTab::Media => "x.media",
            GameTab::Activity => "x.hist",
            GameTab::Notes => "tab.notes",
            GameTab::Launch => "tab.launch",
            GameTab::Log => "tab.log",
            GameTab::News => "x.news",
            GameTab::Saves => "gs.savesTab",
            GameTab::Achievements => "x.ach",
            GameTab::Shots => "x.shots",
            GameTab::Mods => "x.mods",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LibraryFilter {
    #[default]
    All,
    Favorites,
    Playing,
    Backlog,
    Finished,
}

impl LibraryFilter {
    pub const ALL: [LibraryFilter; 5] = [
        LibraryFilter::All,
        LibraryFilter::Favorites,
        LibraryFilter::Playing,
        LibraryFilter::Backlog,
        LibraryFilter::Finished,
    ];

    pub fn label(self) -> &'static str {
        tr(match self {
            LibraryFilter::All => "filter.all",
            LibraryFilter::Favorites => "filter.favorites",
            LibraryFilter::Playing => "filter.playing",
            LibraryFilter::Backlog => "filter.backlog",
            LibraryFilter::Finished => "filter.finished",
        })
    }

    pub fn matches(self, game: &Game) -> bool {
        match self {
            LibraryFilter::All => true,
            LibraryFilter::Favorites => game.favorite,
            LibraryFilter::Playing => game.status == GameStatus::Playing,
            LibraryFilter::Backlog => game.status == GameStatus::Backlog,
            LibraryFilter::Finished => game.status == GameStatus::Finished,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LibrarySort {
    #[default]
    Name,
    Playtime,
    Recent,
    Added,
    Favorite,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 5] = [
        LibrarySort::Name,
        LibrarySort::Playtime,
        LibrarySort::Recent,
        LibrarySort::Added,
        LibrarySort::Favorite,
    ];

    pub fn label(self) -> &'static str {
        tr(match self {
            LibrarySort::Name => "sort.name",
            LibrarySort::Playtime => "sort.playtime",
            LibrarySort::Recent => "sort.recent",
            LibrarySort::Added => "sort.added",
            LibrarySort::Favorite => "sort.favorite",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MyGamesFilter {
    #[default]
    All,
    Installed,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MyGamesSort {
    #[default]
    Title,
    Installed,
    Synced,
}

/// Onglets de fiche visibles pour un jeu, dans l'ordre de l'application.
pub fn visible_game_tabs(game: &Game) -> Vec<GameTab> {
    if game.tabs.is_empty() {
        return GameTab::ALL.to_vec();
    }
    let tabs: Vec<GameTab> = GameTab::ALL
        .into_iter()
        .filter(|tab| match detail_tab_for_game_tab(*tab) {
            Some(detail) => game.tabs.contains(&detail),
            // L'onglet Sauvegardes n'a pas d'équivalent dans les onglets par défaut.
            None => true,
        })
        .collect();
    if tabs.is_empty() {
        GameTab::ALL.to_vec()
    } else {
        tabs
    }
}

/// Onglet de fiche natif correspondant à un onglet par défaut de configuration.
pub fn game_tab_from_detail(tab: DetailTab) -> GameTab {
    match tab {
        DetailTab::Media => GameTab::Media,
        DetailTab::Notes => GameTab::Notes,
        DetailTab::Launch => GameTab::Launch,
        DetailTab::Log => GameTab::Log,
        DetailTab::News => GameTab::News,
        DetailTab::History => GameTab::Activity,
        DetailTab::Screenshots => GameTab::Shots,
        DetailTab::Achievements => GameTab::Achievements,
        DetailTab::Mods => GameTab::Mods,
        _ => GameTab::Overview,
    }
}

/// Onglet par défaut correspondant à un onglet de fiche natif.
pub fn detail_tab_for_game_tab(tab: GameTab) -> Option<DetailTab> {
    match tab {
        GameTab::Overview => Some(DetailTab::Overview),
        GameTab::Media => Some(DetailTab::Media),
        GameTab::Activity => Some(DetailTab::History),
        GameTab::Notes => Some(DetailTab::Notes),
        GameTab::Launch => Some(DetailTab::Launch),
        GameTab::Log => Some(DetailTab::Log),
        GameTab::News => Some(DetailTab::News),
        GameTab::Saves => None,
        GameTab::Achievements => Some(DetailTab::Achievements),
        GameTab::Shots => Some(DetailTab::Screenshots),
        GameTab::Mods => Some(DetailTab::Mods),
    }
}

/// Clé de traduction du libellé d'un onglet par défaut.
pub fn detail_tab_label_key(tab: DetailTab) -> &'static str {
    match tab {
        DetailTab::Overview => "tab.overview",
        DetailTab::Media => "x.media",
        DetailTab::Screenshots => "x.shots",
        DetailTab::Achievements => "x.ach",
        DetailTab::News => "news.title",
        DetailTab::History => "x.hist",
        DetailTab::Notes => "tab.notes",
        DetailTab::Launch => "tab.launch",
        DetailTab::Log => "tab.log",
        DetailTab::Mods => "x.mods",
    }
}

// ---------------------------------------------------------------------------
// Modales et formulaires
// ---------------------------------------------------------------------------

pub struct AddGameForm {
    pub name: String,
    pub exe: String,
    pub args: String,
    pub error: Option<String>,
    pub steam_hits: Option<Result<Vec<extra_metadata::SteamHitItem>, String>>,
    pub steam_loading: bool,
    pub selected_app: Option<u32>,
    pub steam_preview: Option<Result<extra_metadata::SteamPreviewData, String>>,
    pub preview_loading: bool,
}

/// Interrupteurs MangoHud, dans l'ordre de `MangoHudOptions` et de l'ancienne
/// interface Tauri (`MANGO_TOGGLES`).
pub const MANGO_TOGGLE_COUNT: usize = 20;

/// Champs texte du formulaire MangoHud de la modale d'édition. Les nombres
/// restent des chaînes pour laisser l'utilisateur taper librement ; ils sont
/// bornés à l'enregistrement, comme dans le cœur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MangoHudForm {
    pub position: String,
    pub font_size: String,
    pub background_alpha: String,
    pub toggle_key: String,
    pub fps_limit: String,
    pub fps_color: String,
    pub flags: [bool; MANGO_TOGGLE_COUNT],
}

/// Préréglages MangoHud de l'ancienne interface Tauri.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MangoPreset {
    Minimal,
    Detailed,
    Performance,
}

impl MangoHudForm {
    pub fn from_options(options: &quark::config::MangoHudOptions) -> Self {
        Self {
            position: options.position.clone(),
            font_size: options.font_size.to_string(),
            background_alpha: options.background_alpha.to_string(),
            toggle_key: options.toggle_key.clone(),
            fps_limit: options.fps_limit.to_string(),
            fps_color: options.fps_color.clone(),
            flags: [
                options.fps,
                options.frame_time,
                options.gpu_stats,
                options.cpu_stats,
                options.gpu_temp,
                options.cpu_temp,
                options.gpu_load,
                options.cpu_load,
                options.ram,
                options.vram,
                options.battery,
                options.network,
                options.fan,
                options.resolution,
                options.engine,
                options.api,
                options.refresh_rate,
                options.gpu_name,
                options.vulkan_driver,
                options.wine,
            ],
        }
    }

    pub fn to_options(&self) -> quark::config::MangoHudOptions {
        let defaults = quark::config::MangoHudOptions::default();
        let position = self.position.trim();
        let font_size = self
            .font_size
            .trim()
            .parse::<u32>()
            .unwrap_or(defaults.font_size)
            .clamp(8, 72);
        let background_alpha = self
            .background_alpha
            .trim()
            .parse::<u32>()
            .unwrap_or(defaults.background_alpha)
            .min(100);
        let fps_limit = self.fps_limit.trim().parse::<u32>().unwrap_or(0).min(1000);
        let mut options = quark::config::MangoHudOptions {
            position: if position.is_empty() {
                defaults.position
            } else {
                position.to_string()
            },
            font_size,
            background_alpha,
            toggle_key: self.toggle_key.trim().to_string(),
            fps_limit,
            fps_color: self.fps_color.trim().to_string(),
            ..defaults
        };
        let f = &self.flags;
        options.fps = f[0];
        options.frame_time = f[1];
        options.gpu_stats = f[2];
        options.cpu_stats = f[3];
        options.gpu_temp = f[4];
        options.cpu_temp = f[5];
        options.gpu_load = f[6];
        options.cpu_load = f[7];
        options.ram = f[8];
        options.vram = f[9];
        options.battery = f[10];
        options.network = f[11];
        options.fan = f[12];
        options.resolution = f[13];
        options.engine = f[14];
        options.api = f[15];
        options.refresh_rate = f[16];
        options.gpu_name = f[17];
        options.vulkan_driver = f[18];
        options.wine = f[19];
        options
    }

    /// Aperçu de `MANGOHUD_CONFIG`, ou `None` pour les valeurs par défaut.
    pub fn config_preview(&self) -> Option<String> {
        self.to_options().config()
    }

    pub fn apply_preset(&mut self, preset: MangoPreset) {
        let mut flags = [false; MANGO_TOGGLE_COUNT];
        match preset {
            MangoPreset::Minimal => {
                for index in [0, 2, 3, 4, 5] {
                    flags[index] = true;
                }
            }
            MangoPreset::Detailed => {
                for index in [
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
                ] {
                    flags[index] = true;
                }
            }
            MangoPreset::Performance => {
                for index in [0, 1, 2, 3, 6, 7, 8, 9, 14, 16] {
                    flags[index] = true;
                }
            }
        }
        self.flags = flags;
    }
}

/// État passager de la recherche de métadonnées dans la modale d'édition
/// (résultats Steam/RAWG en ligne et résolution IGDB), comme dans Tauri.
#[derive(Clone, Debug, Default)]
pub struct EditMetaState {
    pub kind: Option<MetadataSearchKind>,
    pub query: String,
    pub loading: bool,
    pub steam: Option<Result<Vec<extra_metadata::SteamHitItem>, String>>,
    pub rawg: Option<Result<Vec<extra_metadata::RawgHitItem>, String>>,
    pub igdb_busy: bool,
}

pub struct EditGameForm {
    pub game_id: String,
    pub name: String,
    pub exe: String,
    pub args: String,
    pub developer: String,
    pub genres: String,
    pub released: String,
    pub description: String,
    pub tags: String,
    pub status: GameStatus,
    pub favorite: bool,
    pub proton: ProtonEdit,
    pub prefix: String,
    pub umu: bool,
    pub proton_log: bool,
    pub anticheat: quark::config::AnticheatMode,
    pub gamemode: bool,
    pub mangohud: bool,
    pub mangohud_options: MangoHudForm,
    pub gamescope: bool,
    pub gamescope_width: String,
    pub gamescope_height: String,
    pub prime: bool,
    pub wrapper: String,
    pub pre_launch: String,
    pub thunderstore: String,
    pub gamebanana: String,
    pub nexus: String,
    pub umu_game_id: String,
    pub gamescope_fsr: bool,
    pub gamescope_hdr: bool,
    pub gamescope_vrr: bool,
    pub gamescope_fps: String,
    pub wine_sync: String,
    pub env: Vec<quark::config::EnvVar>,
    pub dll_source: String,
    pub dll_overrides: Vec<quark::config::DllOverride>,
    pub dll_input: String,
    pub dlls: Option<Result<Vec<extra_maintenance::DllCandidate>, String>>,
    pub dlls_loading: bool,
    pub meta: EditMetaState,
    pub steam_app_id: String,
    pub rawg_id: String,
    pub igdb_id: String,
    pub sgdb_id: String,
    pub tabs: Vec<DetailTab>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtonEdit {
    Default,
    Native,
    Runtime(String),
}

impl ProtonEdit {
    pub fn options(runtimes: &[proton::ProtonRuntime]) -> Vec<(String, String)> {
        let mut options = vec![
            ("default".to_string(), tr("launch.automatic").to_string()),
            ("native".to_string(), tr("launch.native").to_string()),
        ];
        for runtime in runtimes {
            options.push((format!("rt:{}", runtime.key), runtime.label()));
        }
        options
    }

    pub fn to_value(&self) -> String {
        match self {
            ProtonEdit::Default => "default".to_string(),
            ProtonEdit::Native => "native".to_string(),
            ProtonEdit::Runtime(key) => format!("rt:{key}"),
        }
    }

    pub fn from_value(value: &str) -> Self {
        match value {
            "native" => ProtonEdit::Native,
            other => other
                .strip_prefix("rt:")
                .map(|key| ProtonEdit::Runtime(key.to_string()))
                .unwrap_or(ProtonEdit::Default),
        }
    }
}

/// Valeur de formulaire de la synchronisation Wine d'un jeu.
fn wine_sync_value(sync: quark::config::WineSync) -> String {
    if sync.esync {
        "esync".to_string()
    } else if sync.fsync {
        "fsync".to_string()
    } else if sync.ntsync {
        "ntsync".to_string()
    } else {
        "auto".to_string()
    }
}

/// Synchronisation Wine choisie dans le formulaire d'édition.
fn parse_wine_sync(value: &str) -> quark::config::WineSync {
    match value {
        "esync" => quark::config::WineSync::esync(),
        "fsync" => quark::config::WineSync::fsync(),
        "ntsync" => quark::config::WineSync::ntsync(),
        _ => quark::config::WineSync::none(),
    }
}

/// Identifiant numérique facultatif du formulaire d'édition.
fn parse_optional_id<T: std::str::FromStr>(value: &str) -> Result<Option<T>, ()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed.parse::<T>().map(Some).map_err(|_| ())
}

#[derive(Clone)]
pub enum PickTarget {
    AddExe,
    EditExe,
    EditPrefix,
    EditDllSource,
    SettingsSaveRoot,
    SettingsAutoBackupDir,
    ProfileImport,
    ScanFolder,
    Installer,
    ProfileExport,
    MigrationExport,
    MigrationImport,
    ExtensionFile,
    InstallerExe(String),
    LudusaviExportDir,
}

pub enum PickPurpose {
    Artwork { game_id: String, kind: AssetKind },
    Exe(PickTarget),
    Folder(PickTarget),
}

#[derive(Clone)]
pub struct PickEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

pub struct FilePicker {
    pub purpose: PickPurpose,
    pub dir: PathBuf,
    pub entries: Vec<PickEntry>,
    pub selected: Option<PathBuf>,
    pub error: Option<String>,
    pub show_hidden: bool,
}

pub struct ConfirmState {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

#[allow(dead_code)]
pub enum ConfirmAction {
    RemoveGame(String),
    RemoveGameFolder(String),
    RemoveMissingGames(Vec<String>),
    StopGame(String),
    RemoveProvider(ProviderGameKey),
    UninstallProvider(ProviderGameKey),
    UninstallProviders(Vec<ProviderGameKey>),
    MergeDuplicates {
        keep: String,
        remove: String,
    },
    ProtonRemove {
        channel: String,
        label: String,
    },
    RestoreBackup {
        game_id: String,
        backup_id: String,
    },
    RestoreCloudSnapshot {
        game_id: String,
        snapshot_id: String,
    },
    DisconnectProvider(Provider),
    UninstallMod {
        game_id: String,
        mod_id: String,
    },
    ImportMigrationBundle,
    RemoveOrphanPrefix(String),
    ClearGameCache(String),
    DeleteShot {
        game_id: String,
        path: PathBuf,
    },
    Quit,
}

/// Décision prise quand l'utilisateur ferme la fenêtre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseRequest {
    /// L'icône de notification est active : la fenêtre disparaît, Quark reste.
    HideToTray,
    /// Une partie ou un installateur tourne : demander confirmation.
    ConfirmQuit,
    /// Rien ne bloque : quitter.
    Quit,
}

/// Formulaire de connexion à une boutique (code d'autorisation ou clé API).
pub struct ProviderLoginForm {
    pub provider: Provider,
    pub value: String,
    pub error: Option<String>,
    pub busy: bool,
}

pub struct WrappedState {
    pub year: Option<i64>,
    pub step: usize,
}

pub struct LaunchHelpState {
    pub game_id: String,
    pub name: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreTab {
    Steam,
    Recomp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Profile,
    Migration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataSearchKind {
    Steam,
    Rawg,
}

pub struct ProviderInstallState {
    pub key: ProviderGameKey,
    pub title: String,
    pub update: bool,
    pub destination: String,
    pub language: String,
    pub info: Option<Result<extra_providers::ProviderInstallInfo, String>>,
    pub info_loading: bool,
    /// `None` = sélection par défaut (tous les DLC d'un nouveau jeu).
    pub dlcs: Option<HashSet<String>>,
}

pub struct CloudConflictState {
    pub game_id: String,
    pub job: extra_cloud::CloudJob,
    pub message: String,
}

pub struct ArtworkCandidatesState {
    pub game_id: String,
    pub request_id: u64,
    pub query: String,
    pub loading: bool,
    pub result: Option<Result<extra_metadata::ArtworkCandidates, String>>,
    pub kind: Option<AssetKind>,
}

pub struct ScanState {
    pub folder: String,
    pub loading: bool,
    pub result: Option<Result<extra_catalog::ScanOutcome, String>>,
    pub chosen: HashSet<String>,
}

pub struct SiteSearchState {
    pub query: String,
    pub loading: bool,
    pub result: Option<extra_catalog::SiteSearchOutcome>,
    pub filter: Option<String>,
}

pub struct ProfileImportState {
    pub path: PathBuf,
    pub preview: Result<quark::profile::ProfilePreview, String>,
    pub categories: ImportCategories,
    pub replace: bool,
    pub busy: bool,
}

pub struct ExportPathState {
    pub kind: ExportKind,
    pub value: String,
    pub error: Option<String>,
}

pub struct MetadataSearchState {
    pub game_id: String,
    pub kind: MetadataSearchKind,
    pub query: String,
    pub loading: bool,
    pub steam: Option<Result<Vec<extra_metadata::SteamHitItem>, String>>,
    pub rawg: Option<Result<Vec<extra_metadata::RawgHitItem>, String>>,
}

pub struct InstallerState {
    pub game_id: String,
    pub title: String,
    pub path: String,
    pub running: bool,
    pub result: Option<Result<extra_catalog::InstallerResult, String>>,
}

pub struct TextLogState {
    pub title: String,
    pub text: String,
}

pub struct OnboardingState {
    pub language: UiLanguage,
    pub theme: String,
    pub start_page: quark::config::StartPage,
    pub install_dir: String,
    pub save_root: String,
    pub auto_update: bool,
}

pub struct SavePathState {
    pub game_id: String,
    pub name: String,
    pub current: Option<String>,
    pub candidates: Vec<(String, String)>,
    pub input: String,
    pub message: Option<String>,
    pub prefix_missing: bool,
}

#[allow(dead_code, clippy::large_enum_variant)]
pub enum Modal {
    Add(AddGameForm),
    Edit(Box<EditGameForm>),
    Confirm(ConfirmState),
    PickFile(FilePicker),
    Wrapped(WrappedState),
    LaunchHelp(LaunchHelpState),
    ProviderLogin(ProviderLoginForm),
    ProviderMenu(ProviderGameKey),
    ProviderInstall(Box<ProviderInstallState>),
    CloudConflict(CloudConflictState),
    ArtworkCandidates(Box<ArtworkCandidatesState>),
    Scan(ScanState),
    SiteSearch(SiteSearchState),
    ProfileImport(ProfileImportState),
    ExportPath(ExportPathState),
    MetadataSearch(Box<MetadataSearchState>),
    Installer(InstallerState),
    TextLog(TextLogState),
    Onboarding(OnboardingState),
    BackupPicker(PickTarget),
    SavePath(SavePathState),
    WebSearch(SiteSearchState),
    ShotLightbox(String),
    Updates(UpdatesModalState),
    Proton(Box<ProtonModalState>),
}

// ---------------------------------------------------------------------------
// Détail, sessions, boutique
// ---------------------------------------------------------------------------

pub struct DetailState {
    pub game_id: String,
    pub tab: GameTab,
    pub from: View,
    pub news: Option<Result<Vec<NewsItem>, String>>,
    pub news_loading: bool,
    pub checks: Option<Vec<Check>>,
    pub verifying: bool,
    pub backups: Option<Result<Vec<BackupEntry>, String>>,
    pub backups_loading: bool,
    pub log: Option<Result<(Vec<String>, bool), String>>,
    pub pending_focus_notes: bool,
    pub achievements: Option<Result<quark::providers::achievements::AchievementInfo, String>>,
    pub achievements_loading: bool,
    pub mods: Option<Result<quark::mods::Report, String>>,
    pub mods_loading: bool,
    pub mods_busy: Option<String>,
    pub mods_query: String,
    pub mods_page: usize,
    pub nexus_key_input: String,
    pub shots: Option<Vec<Shot>>,
    pub shots_loading: bool,
    pub shots_capturing: bool,
    pub shot_page: usize,
    pub mod_updates: Option<Result<quark::mods::ModUpdateReport, String>>,
    pub mod_updates_loading: bool,
    pub media: Option<Result<extra_metadata::MediaData, String>>,
    pub media_loading: bool,
    pub hltb: Option<extra_metadata::HltbData>,
    pub hltb_done: bool,
    pub protondb: Option<extra_metadata::ProtonDbData>,
    pub protondb_done: bool,
    pub store_playtime: Option<u64>,
    pub store_playtime_done: bool,
    pub reco: Option<Vec<extra_metadata::RecoItem>>,
    pub reco_done: bool,
    pub extmeta: Option<Vec<extra_metadata::ProviderResult>>,
    pub extmeta_done: bool,
    pub extmeta_loading: bool,
    pub cloud_journal: Option<Vec<quark::providers::cloud_saves::JournalEntry>>,
    pub cloud_snapshots: Option<Vec<quark::providers::cloud_saves::SaveSnapshot>>,
    pub cloud_busy: bool,
    pub meta_refreshing: bool,
}

impl DetailState {
    pub fn new(game_id: String, from: View) -> Self {
        Self {
            game_id,
            tab: GameTab::Overview,
            from,
            news: None,
            news_loading: false,
            checks: None,
            verifying: false,
            backups: None,
            backups_loading: false,
            log: None,
            pending_focus_notes: false,
            achievements: None,
            achievements_loading: false,
            mods: None,
            mods_loading: false,
            mods_busy: None,
            mods_query: String::new(),
            mods_page: 0,
            nexus_key_input: String::new(),
            shots: None,
            shots_loading: false,
            shots_capturing: false,
            shot_page: 0,
            mod_updates: None,
            mod_updates_loading: false,
            media: None,
            media_loading: false,
            hltb: None,
            hltb_done: false,
            protondb: None,
            protondb_done: false,
            store_playtime: None,
            store_playtime_done: false,
            reco: None,
            reco_done: false,
            extmeta: None,
            extmeta_done: false,
            extmeta_loading: false,
            cloud_journal: None,
            cloud_snapshots: None,
            cloud_busy: false,
            meta_refreshing: false,
        }
    }
}

pub struct RunningInfo {
    pub started_ts: i64,
    pub secs: u64,
    pub stopping: bool,
    pub handle: Option<SessionHandle>,
    pub steam_app_id: Option<u32>,
    pub name: String,
}

pub struct Toast {
    pub id: u64,
    pub message: String,
    pub error: bool,
    pub at: Instant,
}

pub struct PaletteState {
    pub query: String,
    pub selected: usize,
    pub focus_pending: bool,
}

#[derive(Clone)]
pub enum PaletteAction {
    Navigate(View),
    OpenSettings(SettingsTab),
    OpenGame(String),
    PlayGame(String),
    AddGame,
    RefreshStore,
    CheckUpdates,
    CycleTheme,
    OpenWrapped,
}

pub struct PaletteItem {
    pub label: String,
    pub hint: String,
    pub action: PaletteAction,
}

#[derive(Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    Latest(update::Release),
    Error(String),
}

/// Verbes Winetricks proposés dans le gestionnaire Proton, dans l'ordre Tauri.
pub const WINETRICKS_VERBS: [&str; 8] = [
    "corefonts",
    "vcrun2022",
    "dotnet48",
    "d3dx9",
    "xact",
    "faudio",
    "dxvk",
    "vkd3d",
];

/// État de la modale « Mises à jour » (défilement des notes de version).
#[derive(Default)]
pub struct UpdatesModalState {
    pub scroll_notes: f32,
}

/// État de la modale « Gestionnaire Proton » et de sa section Winetricks.
#[derive(Default)]
pub struct ProtonModalState {
    pub game_id: String,
    pub custom_verbs: String,
    pub verbs: [bool; WINETRICKS_VERBS.len()],
    pub scroll: f32,
    pub winetricks_busy: bool,
    pub winetricks_out: Option<Result<String, String>>,
    pub log_scroll: f32,
}

pub struct App {
    pub demo: bool,
    pub library: Library,
    pub jobs: Jobs,
    pub view: View,
    pub previous_view: View,
    pub hero_last: Instant,
    pub detail: Option<DetailState>,
    pub modal: Option<Modal>,
    pub return_modal: Option<Box<Modal>>,
    pub palette: Option<PaletteState>,
    pub toasts: Vec<Toast>,
    next_toast_id: u64,
    pub dirty: bool,
    dirty_since: Option<Instant>,
    save_failed: bool,

    // Accueil
    pub hero_index: usize,
    pub scroll_home: f32,

    // Bibliothèque
    pub lib_query: String,
    pub lib_filter: LibraryFilter,
    pub lib_sort: LibrarySort,
    pub lib_focus_pending: bool,
    pub scroll_library: f32,
    pub scroll_detail: f32,
    /// Défilement propre à la carte APERÇU de la fiche.
    pub scroll_detail_aside: f32,
    pub scroll_edit_modal: f32,
    /// Hauteur mesurée du contenu de la modale d'édition (dernière image).
    pub scroll_edit_content: f32,

    // Boutique
    pub store: Option<StoreSnapshot>,
    pub store_loading: bool,
    pub store_refreshing: bool,
    pub store_error: Option<String>,
    pub store_query: String,
    pub store_query_sent: String,
    pub store_search_due: Option<Instant>,
    pub store_searching: bool,
    pub store_focus_pending: bool,
    pub store_results: Option<(String, Result<Vec<StoreItem>, String>)>,
    pub scroll_store: f32,
    /// Défilement de l'accueil console (Big Picture).
    pub scroll_bigpicture: f32,

    // Mes jeux
    pub mygames_filter: MyGamesFilter,
    pub mygames_query: String,
    /// Bits 0..=2 : Epic, GOG, itch.io (0 = tous les fournisseurs).
    pub mygames_providers: u8,
    pub mygames_sort: MyGamesSort,
    pub mygames_shown: usize,
    pub scroll_mygames: f32,
    pub sync_pending: usize,
    pub sync_errors: Vec<String>,
    pub syncing: bool,

    // Téléchargements / Proton
    pub scroll_downloads: f32,
    pub proton_channels: Vec<ChannelStatus>,
    pub proton_loaded: bool,
    pub proton_progress: HashMap<String, InstallProgress>,
    pub proton_busy: HashSet<String>,
    pub tool_busy: HashSet<provider_tools::ManagedToolId>,

    // Paramètres
    pub settings_tab: SettingsTab,
    pub scroll_settings: f32,
    pub doctor: Option<DoctorReport>,
    pub doctor_loading: bool,
    pub update_state: UpdateState,
    /// Dernière erreur du gestionnaire Proton, affichée dans la modale.
    pub proton_error: Option<String>,
    /// Réparation Proton en cours : canal et nombre de liens réparés, pour le
    /// message affiché une fois le statut rechargé.
    pub proton_repair_pending: Option<(String, u32)>,
    pub disk: Option<DiskReport>,
    pub disk_error: Option<String>,
    pub disk_loading: bool,

    // Sessions
    pub running: HashMap<String, RunningInfo>,
    pub launching: HashSet<String>,

    // Réglages temporaires
    pub lib_runtimes: Vec<proton::ProtonRuntime>,

    // Mode Deck, manette, plein écran, raccourci de capture
    pub deck_active: bool,
    pub deck_console: bool,
    pub deck_flag: bool,
    pub deck_status: DeckStatus,
    pub deck_focus: Option<String>,
    pub deck_osk: Option<crate::app_deck::OskState>,
    pub deck_menu: bool,
    pub deck_fullscreen: bool,
    pub deck_prev_fullscreen: bool,
    /// La fenêtre a le focus clavier (les appuis manette sont ignorés sinon).
    pub window_focused: bool,
    /// Le raccourci de capture ou le plein écran doivent être réappliqués.
    pub shortcut_dirty: bool,
    /// Actions manette en attente de traitement pendant le rendu.
    pub deck_pad_pending: Vec<PadAction>,
    /// Le champ focalisé doit être relâché au prochain rendu.
    pub deck_blur: bool,
    /// Mode Deck quitté à la main : ne se réactive pas sans changement.
    pub deck_exited: bool,

    // Mises à jour, extensions, illustrations
    pub settings_search: String,
    pub update_installing: bool,
    pub extension_cache: quark::extensions::ExtensionCache,
    pub extension_url: String,
    pub extension_busy: bool,

    // Fournisseurs : installation, mises à jour, files, couvertures, overlay
    pub provider_progress: HashMap<String, extra_providers::ProviderInstallProgress>,
    pub provider_updates: HashMap<String, extra_providers::ProviderUpdate>,
    pub provider_active: String,
    /// File persistante des installations de boutiques.
    pub provider_queue: DownloadQueue,
    /// Démarrage différé de la file (reprise après redémarrage).
    pub provider_pump_at: Option<Instant>,
    pub queue_save_failed: bool,
    pub provider_covers_asked: HashSet<String>,
    pub provider_covers_busy: bool,
    pub provider_updates_checked: bool,
    pub overlay_status: Option<extra_providers::EpicOverlayStatus>,
    pub overlay_loading: bool,
    pub overlay_busy: bool,
    pub provider_creds_testing: bool,
    pub provider_test_result: Option<Result<String, String>>,

    // Cloud des sauvegardes
    pub cloud_jobs: HashMap<String, extra_cloud::CloudJob>,
    pub conflict_job: Option<extra_cloud::CloudJob>,
    pub conflict_game: Option<String>,
    pub conflict_message: String,

    // Métadonnées, médias, illustrations
    pub artwork_seq: u64,

    // Entretien, sauvegardes planifiées, santé, profil
    pub health: Option<extra_maintenance::HealthReport>,
    pub health_loading: bool,
    /// Signature des problèmes masqués dans le bandeau de santé (session).
    pub health_dismissed: Option<String>,
    /// Tâches de démarrage : résolution des identifiants et illustrations.
    pub startup_ids_at: Option<Instant>,
    pub startup_artwork_at: Option<Instant>,
    /// Fermeture : confirmation en cours ou sortie autorisée.
    pub pending_quit: bool,
    pub quitting: bool,
    /// La boucle principale doit afficher ou basculer la fenêtre.
    pub window_show_requested: bool,
    pub window_toggle_requested: bool,
    /// Icône de notification et démarrage en mode icône seule (`--tray`).
    pub tray: Option<TrayService>,
    pub tray_only: bool,
    pub tray_visible: bool,
    pub tray_failures: u32,
    pub sysdeps: Option<Result<sysdeps::SystemDepsReport, String>>,
    pub sysdeps_loading: bool,
    pub maintenance: Option<Result<extra_maintenance::MaintenanceReportVm, String>>,
    pub maintenance_loading: bool,
    pub duplicates: Option<Vec<extra_maintenance::DuplicateGroupVm>>,
    pub duplicate_choice: HashMap<usize, String>,
    pub backup_busy: bool,
    pub backup_last_check: Option<Instant>,
    pub restore_game_id: String,
    pub restore_export_id: Option<String>,
    pub restore_backups: Option<Result<Vec<BackupEntry>, String>>,
    pub restore_preview: Option<Result<String, String>>,
    pub restore_busy: bool,
    pub winetricks_status: Option<winetricks::Status>,
    pub winetricks_status_loading: bool,
    pub profile_preview_pending: bool,

    // Catalogue : analyse, sites, Recomp, installateur
    pub store_tab: StoreTab,
    pub recomp: Option<Result<recomp::Snapshot, String>>,
    pub recomp_loading: bool,
    pub recomp_loaded: bool,
    pub recomp_query: String,
    pub recomp_linux: bool,
    pub recomp_installing: Option<String>,
    pub recomp_install_status: Option<(String, u64, u64)>,
    pub recomp_error: Option<String>,
    pub installer_result: Option<Result<extra_catalog::InstallerResult, String>>,

    // Capture, mode console, onboarding, journal de débogage
    pub onboarding_pending: bool,
    pub whats_new_pending: bool,
    pub console_mode: bool,
    pub debug_errors: Vec<String>,
}

/// Remet d'aplomb la bibliothèque au démarrage : temps de jeu Steam locaux
/// recopiés et installations interrompues par un arrêt brutal (un état
/// « Installation… » sans dossier complet redevient installé ou disponible).
/// Renvoie vrai si la bibliothèque a changé.
fn recover_startup_state(library: &mut Library) -> bool {
    let mut changed = steamlib::sync_playtime(library);
    if providers::operations::recover_interrupted_installs(&mut library.provider_library.games) > 0
    {
        changed = true;
    }
    changed
}

/// Travaux de démarrage d'une bibliothèque réelle (hors démo), comme la
/// version Tauri : restes de mise à jour nettoyés, sessions et installations
/// interrompues réparées, temps de jeu Steam recopiés et captures rangées sous
/// l'ancien nom du jeu déplacées vers son identifiant stable. Renvoie vrai si
/// la bibliothèque a changé et doit être enregistrée.
fn startup_repair(library: &mut Library, data_dir: &Path) -> bool {
    update::cleanup_stale();
    update::cleanup_archives(&data_dir.join("updates"));
    let mut changed = session::recover_stale_sessions_in(&data_dir.join("logs"), library) > 0;
    if library.load_error.is_none() && recover_startup_state(library) {
        changed = true;
    }
    let screenshots = data_dir.join("screenshots");
    for game in &library.games {
        crate::shots::migrate_legacy_in(&screenshots, &game.id, &game.name);
    }
    changed
}

impl App {
    pub fn new(demo: bool, empty_demo: bool, jobs: Jobs) -> Self {
        let now = config::now_ts();
        let library = if demo {
            fixtures::demo_library(!empty_demo, now)
        } else {
            Library::load()
        };
        let mut library = library;
        if !demo && library.load_error.is_none() {
            library.migrate_installations();
        }
        i18n::set_language(library.settings.ui_language);
        let view = match library.settings.start_page {
            quark::config::StartPage::Library => View::Library,
            quark::config::StartPage::Store => View::Store,
            quark::config::StartPage::MyGames => View::MyGames,
            quark::config::StartPage::Home => View::Home,
        };
        let scroll_home = 0.0;
        let extension_cache = if demo {
            quark::extensions::ExtensionCache::default()
        } else {
            quark::extensions::load_cache(&library.settings.extension_sources)
        };
        let mut app = Self {
            demo,
            library,
            jobs,
            view,
            previous_view: view,
            detail: None,
            modal: None,
            return_modal: None,
            palette: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            dirty: false,
            dirty_since: None,
            save_failed: false,
            hero_index: 0,
            hero_last: Instant::now(),
            scroll_home,
            lib_query: String::new(),
            lib_filter: LibraryFilter::All,
            lib_sort: LibrarySort::Name,
            lib_focus_pending: false,
            scroll_library: 0.0,
            scroll_detail: 0.0,
            scroll_detail_aside: 0.0,
            scroll_edit_modal: 0.0,
            scroll_edit_content: 1240.0,
            store: None,
            store_loading: false,
            store_refreshing: false,
            store_error: None,
            store_query: String::new(),
            store_query_sent: String::new(),
            store_search_due: None,
            store_searching: false,
            store_focus_pending: false,
            store_results: None,
            scroll_store: 0.0,
            scroll_bigpicture: 0.0,
            mygames_filter: MyGamesFilter::All,
            mygames_query: String::new(),
            mygames_providers: 0,
            mygames_sort: MyGamesSort::Title,
            mygames_shown: MYGAMES_PAGE,
            scroll_mygames: 0.0,
            sync_pending: 0,
            sync_errors: Vec::new(),
            syncing: false,
            scroll_downloads: 0.0,
            proton_channels: Vec::new(),
            proton_loaded: false,
            proton_progress: HashMap::new(),
            proton_busy: HashSet::new(),
            tool_busy: HashSet::new(),
            settings_tab: SettingsTab::General,
            scroll_settings: 0.0,
            doctor: None,
            doctor_loading: false,
            update_state: UpdateState::Idle,
            proton_error: None,
            proton_repair_pending: None,
            disk: None,
            disk_error: None,
            disk_loading: false,
            running: HashMap::new(),
            launching: HashSet::new(),
            lib_runtimes: Vec::new(),
            deck_active: false,
            deck_console: false,
            deck_flag: false,
            deck_status: DeckStatus::default(),
            deck_focus: None,
            deck_osk: None,
            deck_menu: false,
            deck_fullscreen: false,
            deck_prev_fullscreen: false,
            window_focused: true,
            shortcut_dirty: false,
            deck_pad_pending: Vec::new(),
            deck_blur: false,
            deck_exited: false,
            settings_search: String::new(),
            update_installing: false,
            extension_cache,
            extension_url: String::new(),
            extension_busy: false,
            provider_progress: HashMap::new(),
            provider_updates: HashMap::new(),
            provider_active: String::new(),
            provider_queue: DownloadQueue::new(),
            provider_pump_at: None,
            queue_save_failed: false,
            provider_covers_asked: HashSet::new(),
            provider_covers_busy: false,
            provider_updates_checked: false,
            overlay_status: None,
            overlay_loading: false,
            overlay_busy: false,
            provider_creds_testing: false,
            provider_test_result: None,
            cloud_jobs: HashMap::new(),
            conflict_job: None,
            conflict_game: None,
            conflict_message: String::new(),
            artwork_seq: 0,
            health: None,
            health_loading: false,
            health_dismissed: None,
            startup_ids_at: None,
            startup_artwork_at: None,
            pending_quit: false,
            quitting: false,
            window_show_requested: false,
            window_toggle_requested: false,
            tray: None,
            tray_only: false,
            tray_visible: false,
            tray_failures: 0,
            sysdeps: None,
            sysdeps_loading: false,
            maintenance: None,
            maintenance_loading: false,
            duplicates: None,
            duplicate_choice: HashMap::new(),
            backup_busy: false,
            backup_last_check: None,
            restore_game_id: String::new(),
            restore_export_id: None,
            restore_backups: None,
            restore_preview: None,
            restore_busy: false,
            winetricks_status: None,
            winetricks_status_loading: false,
            profile_preview_pending: false,
            store_tab: StoreTab::Steam,
            recomp: None,
            recomp_loading: false,
            recomp_loaded: false,
            recomp_query: String::new(),
            recomp_linux: false,
            recomp_installing: None,
            recomp_install_status: None,
            recomp_error: None,
            installer_result: None,
            onboarding_pending: false,
            whats_new_pending: false,
            console_mode: false,
            debug_errors: Vec::new(),
        };
        if demo && app.library.load_error.is_none() {
            // La démo n'écrit rien : rien à sauvegarder.
        }
        // Travaux de démarrage : sessions et installations interrompues,
        // temps de jeu Steam, captures héritées, restes de mise à jour.
        if !demo && startup_repair(&mut app.library, &config::data_dir()) {
            let _ = app.save_now();
        }
        if !demo {
            let version = env!("CARGO_PKG_VERSION");
            if !app.library.settings.onboarding_done && app.library.load_error.is_none() {
                app.onboarding_pending = true;
            } else if !app.library.settings.last_seen_version.is_empty()
                && app.library.settings.last_seen_version != version
            {
                app.whats_new_pending = true;
            }
        }
        app.startup_dialogs();
        if !demo {
            app.load_download_queue();
            app.schedule_startup_tasks(Instant::now());
        }
        app
    }

    pub fn theme(&self) -> Theme {
        let base = Theme::from_id(&self.library.settings.theme);
        let css = &self.library.settings.custom_css;
        if css.trim().is_empty() {
            base
        } else {
            base.with_css(css)
        }
    }

    pub fn mark_dirty(&mut self) {
        if self.demo || self.library.load_error.is_some() {
            return;
        }
        self.dirty = true;
        self.dirty_since = Some(Instant::now());
        self.save_failed = false;
    }

    pub fn save_now(&mut self) -> Result<(), String> {
        if self.demo || self.library.load_error.is_some() {
            return Ok(());
        }
        let result = self.library.save();
        if result.is_ok() {
            self.dirty = false;
            self.dirty_since = None;
        }
        result
    }

    pub fn flush_if_due(&mut self) {
        if !self.dirty {
            return;
        }
        if self
            .dirty_since
            .is_some_and(|since| since.elapsed() >= Duration::from_millis(600))
            && let Err(error) = self.save_now()
            && !self.save_failed
        {
            self.save_failed = true;
            self.toast(format!("{} : {error}", tr("toast.error")), true);
        }
    }

    pub fn flush_all(&mut self) {
        if let Err(error) = self.save_now() {
            eprintln!("[quark] sauvegarde impossible : {error}");
        }
    }

    /// Prochaine échéance de l'application : sauvegarde différée, expiration des
    /// toasts, carrousel de l'accueil, recherche boutique différée.
    pub fn next_deadline(&self) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut consider = |deadline: Instant| {
            next = Some(next.map_or(deadline, |current: Instant| current.min(deadline)));
        };
        if self.dirty
            && let Some(since) = self.dirty_since
        {
            consider(since + Duration::from_millis(600));
        }
        for toast in &self.toasts {
            consider(toast.at + Duration::from_secs(6));
        }
        let settings = &self.library.settings;
        if self.view == View::Home
            && self.detail.is_none()
            && settings.carousel_auto
            && self.hero_games().len() > 1
        {
            let delay = Duration::from_secs(settings.carousel_secs.clamp(3.0, 60.0) as u64);
            consider(self.hero_last + delay);
        }
        if let Some(due) = self.store_search_due {
            consider(due);
        }
        if let Some(due) = self.provider_pump_at {
            consider(due);
        }
        if let Some(due) = self.startup_ids_at {
            consider(due);
        }
        if let Some(due) = self.startup_artwork_at {
            consider(due);
        }
        next
    }

    pub fn toast(&mut self, message: impl Into<String>, error: bool) {
        let message = message.into();
        if error {
            if self.debug_errors.len() >= 200 {
                let excess = self.debug_errors.len() - 199;
                self.debug_errors.drain(0..excess);
            }
            self.debug_errors
                .push(format!("[{}] {}", date_label(config::now_ts()), message));
        }
        self.toast_inner(message, error);
    }

    fn toast_inner(&mut self, message: String, error: bool) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast {
            id,
            message,
            error,
            at: Instant::now(),
        });
        if self.toasts.len() > 5 {
            let remove = self.toasts.len() - 5;
            self.toasts.drain(0..remove);
        }
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|toast| toast.id != id);
    }

    // -----------------------------------------------------------------------
    // Navigation
    // -----------------------------------------------------------------------

    pub fn navigate(&mut self, view: View) {
        if self.view == view && self.detail.is_none() {
            return;
        }
        if self.detail.is_some() && view == View::Library {
            self.detail = None;
        }
        if self.view == view && self.detail.is_some() {
            self.detail = None;
            return;
        }
        self.previous_view = self.view;
        self.view = view;
        self.detail = None;
        self.scroll_reset();
        match view {
            View::Store => self.ensure_store(),
            View::Downloads => self.ensure_proton(),
            View::Settings => self.ensure_settings_tab(),
            _ => {}
        }
    }

    fn scroll_reset(&mut self) {
        match self.view {
            View::Home => self.scroll_home = 0.0,
            View::Library => self.scroll_library = 0.0,
            View::Store => self.scroll_store = 0.0,
            View::MyGames => self.scroll_mygames = 0.0,
            View::Downloads => self.scroll_downloads = 0.0,
            View::Settings => self.scroll_settings = 0.0,
            View::BigPicture => self.scroll_bigpicture = 0.0,
        }
    }

    /// Bascule la bibliothèque entre la liste et la grille (icône de la barre
    /// du haut), comme la version Tauri.
    pub fn toggle_library_view(&mut self) {
        let grid = self.library.settings.view == quark::config::ViewMode::Grid;
        self.library.settings.view = if grid {
            quark::config::ViewMode::List
        } else {
            quark::config::ViewMode::Grid
        };
        self.mark_dirty();
        if !grid {
            self.detail = None;
        }
        if self.view != View::Library {
            self.navigate(View::Library);
        }
    }

    pub fn open_settings_tab(&mut self, tab: SettingsTab) {
        self.previous_view = self.view;
        self.view = View::Settings;
        self.detail = None;
        self.settings_tab = tab;
        self.scroll_settings = 0.0;
        self.ensure_settings_tab();
    }

    /// Ouvre un lien hors de l'application ; en démo, affiche seulement un message.
    pub fn open_link(&mut self, url: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        open_external(url);
    }

    /// Ouvre un dossier dans le gestionnaire de fichiers ; bloqué en démo.
    pub fn open_folder(&mut self, path: &Path) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        open_folder_path(path);
    }

    pub fn set_settings_tab(&mut self, tab: SettingsTab) {
        if self.settings_tab != tab {
            self.settings_tab = tab;
            self.scroll_settings = 0.0;
        }
        self.ensure_settings_tab();
    }

    fn ensure_settings_tab(&mut self) {
        match self.settings_tab {
            SettingsTab::Disk => self.ensure_disk(),
            SettingsTab::About => self.ensure_about(),
            SettingsTab::Stores => self.ensure_proton(),
            SettingsTab::Extensions => {
                if !self.demo {
                    self.extension_cache =
                        quark::extensions::load_cache(&self.library.settings.extension_sources);
                }
            }
            SettingsTab::Stats | SettingsTab::Artwork => {}
            _ => {}
        }
    }

    pub fn ensure_store(&mut self) {
        if self.store.is_none() && !self.store_loading && !self.store_refreshing {
            self.store_loading = true;
            let language = self.library.settings.language.clone();
            let country = self.library.settings.country.clone();
            self.jobs.store_load(language, country);
        }
    }

    pub fn refresh_store(&mut self) {
        if self.store_refreshing {
            return;
        }
        self.store_refreshing = true;
        let language = self.library.settings.language.clone();
        let country = self.library.settings.country.clone();
        self.jobs.store_refresh(language, country);
    }

    pub fn ensure_proton(&mut self) {
        if !self.proton_loaded {
            self.proton_loaded = true;
            self.jobs.proton_status();
        }
    }

    fn ensure_disk(&mut self) {
        if self.disk.is_none() && !self.disk_loading {
            let library = self.library.clone();
            self.disk_loading = true;
            self.disk_error = None;
            self.jobs.scan_disk(library);
        }
    }

    pub fn rescan_disk(&mut self) {
        let library = self.library.clone();
        self.disk_loading = true;
        self.disk_error = None;
        self.jobs.scan_disk(library);
    }

    fn ensure_about(&mut self) {
        if self.demo {
            return;
        }
        if self.doctor.is_none() && !self.doctor_loading {
            self.doctor_loading = true;
            self.jobs.doctor(self.library.clone());
        }
    }

    pub fn refresh_doctor(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.doctor = None;
        self.doctor_loading = true;
        self.jobs.doctor(self.library.clone());
    }

    pub fn check_updates(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if matches!(self.update_state, UpdateState::Checking) {
            return;
        }
        self.update_state = UpdateState::Checking;
        self.jobs.check_update();
    }

    /// Vrai si la dernière vérification a trouvé une version plus récente.
    pub fn update_newer(&self) -> bool {
        match &self.update_state {
            UpdateState::Latest(release) => {
                update::is_newer(&release.tag_name, update::current_version())
            }
            _ => false,
        }
    }

    /// Vrai pour un Flatpak ou un paquet système : la mise à jour intégrée est
    /// désactivée, comme dans la version Tauri.
    pub fn update_managed(&self) -> bool {
        update::running_flatpak() || update::running_system_package()
    }

    /// Ouvre la modale « Mises à jour » et relance une vérification fraîche,
    /// comme le bouton de la barre du haut Tauri.
    pub fn open_updates_modal(&mut self) {
        self.modal = Some(Modal::Updates(UpdatesModalState::default()));
        if self.demo {
            self.update_state = UpdateState::Error(tr("toast.demoDisabled").to_string());
            return;
        }
        self.update_state = UpdateState::Idle;
        self.check_updates();
    }

    // -----------------------------------------------------------------------
    // Fiche de jeu
    // -----------------------------------------------------------------------

    pub fn open_detail(&mut self, game_id: &str) {
        if self.library.get(game_id).is_none() {
            return;
        }
        let from = self.view;
        self.detail = Some(DetailState::new(game_id.to_string(), from));
        self.scroll_detail = 0.0;
        self.scroll_detail_aside = 0.0;
        let wanted = game_tab_from_detail(self.library.settings.detail_tab);
        let visible = self
            .library
            .get(game_id)
            .map(visible_game_tabs)
            .unwrap_or_else(|| GameTab::ALL.to_vec());
        let detail = self.detail.as_mut().expect("détail");
        detail.tab = if visible.contains(&wanted) {
            wanted
        } else {
            visible.first().copied().unwrap_or(GameTab::Overview)
        };
        self.load_detail_for_tab();
        self.load_detail_metadata(game_id);
        self.load_cloud_panels_if_available(game_id);
    }

    pub fn close_detail(&mut self) {
        if let Some(detail) = self.detail.take() {
            self.view = detail.from;
            self.scroll_reset();
            self.scroll_detail_aside = 0.0;
        }
    }

    pub fn set_detail_tab(&mut self, tab: GameTab) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.tab == tab {
            return;
        }
        detail.tab = tab;
        self.scroll_detail = 0.0;
        self.scroll_detail_aside = 0.0;
        self.load_detail_for_tab();
    }

    /// Bascule le jeu vers une autre édition installée (carte APERÇU).
    pub fn activate_installation(&mut self, game_id: &str, install_id: &str) {
        let changed = self
            .library
            .get_mut(game_id)
            .is_some_and(|game| game.activate_installation(install_id));
        if changed {
            self.mark_dirty();
            let _ = self.save_now();
        }
    }

    fn load_detail_for_tab(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let game_id = detail.game_id.clone();
        let tab = detail.tab;
        match tab {
            GameTab::Media => {
                self.ensure_media(&game_id);
            }
            GameTab::News => {
                if let Some(game) = self.library.get(&game_id).cloned()
                    && let Some(app_id) = game.steam_app_id
                {
                    let already = self
                        .detail
                        .as_ref()
                        .is_some_and(|detail| detail.news.is_some() || detail.news_loading);
                    if !already {
                        if let Some(detail) = self.detail.as_mut() {
                            detail.news_loading = true;
                        }
                        self.jobs.news(game_id, app_id);
                    }
                }
            }
            GameTab::Launch | GameTab::Saves => {
                let already = self
                    .detail
                    .as_ref()
                    .is_some_and(|detail| detail.backups.is_some() || detail.backups_loading);
                if !already && let Some(game) = self.library.get(&game_id).cloned() {
                    if let Some(detail) = self.detail.as_mut() {
                        detail.backups_loading = true;
                    }
                    let settings = self.library.settings.clone();
                    self.jobs.list_backups(game_id, game, settings);
                }
            }
            GameTab::Log => {
                let path = config::session_log(&game_id);
                let result = session::read_log_tail(&path, 400);
                if let Some(detail) = self.detail.as_mut() {
                    detail.log = Some(result);
                }
            }
            GameTab::Notes => {
                if let Some(detail) = self.detail.as_mut() {
                    detail.pending_focus_notes = true;
                }
            }
            GameTab::Achievements => {
                let already = self.detail.as_ref().is_some_and(|detail| {
                    detail.achievements.is_some() || detail.achievements_loading
                });
                if !already && let Some(game) = self.library.get(&game_id).cloned() {
                    if let Some(detail) = self.detail.as_mut() {
                        detail.achievements_loading = true;
                    }
                    let provider = self.provider_record_for(&game_id);
                    self.jobs.achievements(game_id, game, provider);
                }
            }
            GameTab::Shots => {
                let already = self
                    .detail
                    .as_ref()
                    .is_some_and(|detail| detail.shots.is_some() || detail.shots_loading);
                let legacy_name = self.library.get(&game_id).map(|game| game.name.clone());
                if !already && let Some(detail) = self.detail.as_mut() {
                    detail.shots_loading = true;
                    self.jobs.list_shots(game_id, legacy_name);
                }
            }
            GameTab::Mods => {
                let already = self
                    .detail
                    .as_ref()
                    .is_some_and(|detail| detail.mods.is_some() || detail.mods_loading);
                if !already && let Some(game) = self.library.get(&game_id).cloned() {
                    if let Some(detail) = self.detail.as_mut() {
                        detail.mods_loading = true;
                    }
                    let nexus_key = self.library.settings.nexus_api_key.clone();
                    self.jobs.mods_load(game_id, game, nexus_key, false);
                }
            }
            _ => {}
        }
    }

    fn provider_record_for(&self, game_id: &str) -> Option<(Provider, String)> {
        self.library
            .provider_library
            .games
            .iter()
            .find(|record| record.quark_game_id.as_deref() == Some(game_id))
            .map(|record| (record.key.provider, record.key.product_id.clone()))
    }

    pub fn verify_current(&mut self) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.verifying {
            return;
        }
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        detail.verifying = true;
        detail.checks = None;
        let settings = self.library.settings.clone();
        self.jobs.verify(detail.game_id.clone(), game, settings);
    }

    pub fn backup_current(&mut self) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        detail.backups_loading = true;
        let settings = self.library.settings.clone();
        self.jobs.backup_now(detail.game_id.clone(), game, settings);
    }

    pub fn reload_log(&mut self) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        let path = config::session_log(&detail.game_id);
        detail.log = Some(session::read_log_tail(&path, 400));
    }

    pub fn refresh_mods(&mut self, refresh: bool) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.mods_loading {
            return;
        }
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        detail.mods_loading = true;
        let game_id = detail.game_id.clone();
        let nexus_key = self.library.settings.nexus_api_key.clone();
        self.jobs.mods_load(game_id, game, nexus_key, refresh);
    }

    pub fn mod_install(&mut self, item: &quark::mods::ModItem) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.mods_busy.is_some() {
            return;
        }
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        let nexus_key = self.library.settings.nexus_api_key.trim().to_string();
        if item.source == "nexus" && nexus_key.is_empty() {
            self.toast(tr("mods.nexusMissing"), true);
            open_external("https://www.nexusmods.com/users/myaccount?tab=api");
            return;
        }
        detail.mods_busy = Some(item.name.clone());
        let game_id = detail.game_id.clone();
        self.jobs.mod_action(
            game_id,
            game,
            nexus_key,
            ModAction::Install(Box::new(item.clone())),
        );
    }

    pub fn mod_toggle(&mut self, id: &str, enabled: bool) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.mods_busy.is_some() {
            return;
        }
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        detail.mods_busy = Some(if enabled {
            tr("mods.enable").to_string()
        } else {
            tr("mods.disable").to_string()
        });
        let game_id = detail.game_id.clone();
        let nexus_key = self.library.settings.nexus_api_key.clone();
        self.jobs.mod_action(
            game_id,
            game,
            nexus_key,
            ModAction::SetEnabled {
                id: id.to_string(),
                enabled,
            },
        );
    }

    pub fn request_mod_uninstall(&mut self, id: &str, name: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        self.request_confirm(ConfirmState {
            title: format!("{} · {}", tr("mods.uninstall"), name),
            body: tr("mods.uninstallConfirm").to_string(),
            confirm_label: tr("mods.uninstall").to_string(),
            danger: true,
            action: ConfirmAction::UninstallMod {
                game_id: detail.game_id.clone(),
                mod_id: id.to_string(),
            },
        });
    }

    pub fn save_nexus_key(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        let key = detail.nexus_key_input.trim().to_string();
        if key.is_empty() {
            self.toast(tr("mods.nexusRequired"), true);
            return;
        }
        self.library.settings.nexus_api_key = key;
        detail.nexus_key_input.clear();
        self.mark_dirty();
        self.toast(tr("mods.nexusSaved"), false);
        self.refresh_mods(true);
    }

    // -----------------------------------------------------------------------
    // Mises à jour, extensions, profils, mods
    // -----------------------------------------------------------------------

    pub fn install_update(&mut self) {
        if self.update_installing {
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.update_installing = true;
        self.jobs.install_update();
    }

    /// Applique le réglage « lancer à l'ouverture de session » au fichier XDG.
    pub fn sync_autostart(&mut self) {
        if self.demo {
            return;
        }
        let enabled = self.library.settings.start_at_login;
        let result = std::env::current_exe()
            .map_err(|error| error.to_string())
            .and_then(|executable| crate::autostart::sync(enabled, &executable));
        if let Err(error) = result {
            self.toast(format!("{} : {error}", tr("toast.error")), true);
        }
    }

    pub fn extension_add(&mut self) {
        if self.extension_busy {
            return;
        }
        let url = self.extension_url.trim().to_string();
        if url.is_empty() || !url.starts_with("https://") {
            self.toast(tr("ext.urlRequired"), true);
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.extension_busy = true;
        self.jobs
            .extension_add(url, self.library.settings.extension_sources.clone());
    }

    pub fn extensions_refresh(&mut self) {
        if self.extension_busy {
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.extension_busy = true;
        self.jobs
            .extensions_refresh(self.library.settings.extension_sources.clone());
    }

    /// Rafraîchissement silencieux des extensions au démarrage (sources dont
    /// le cache a expiré), sans témoin ni message.
    pub fn extensions_refresh_startup(&mut self) {
        if self.demo {
            return;
        }
        self.jobs
            .extensions_refresh_missing(self.library.settings.extension_sources.clone());
    }

    pub fn extension_remove(&mut self, url: &str) {
        self.remove_extension(url);
    }

    pub fn extension_toggle_site(&mut self, uid: &str, enabled: bool) {
        self.toggle_extension_site(uid, enabled);
    }

    pub fn check_mod_updates(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        if detail.mod_updates_loading {
            return;
        }
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let game_id = detail.game_id.clone();
        if let Some(detail) = self.detail.as_mut() {
            detail.mod_updates_loading = true;
            detail.mod_updates = None;
        }
        let nexus_key = self.library.settings.nexus_api_key.clone();
        self.jobs.check_mod_updates(game_id, game, nexus_key);
    }

    pub fn update_mod(&mut self, mod_id: &str) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let Some(game) = self.library.get(&detail.game_id).cloned() else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let game_id = detail.game_id.clone();
        if let Some(detail) = self.detail.as_mut() {
            detail.mods_busy = Some(tr("mods.updating").to_string());
        }
        let nexus_key = self.library.settings.nexus_api_key.clone();
        self.jobs
            .update_mod(game_id, game, nexus_key, mod_id.to_string());
    }

    pub fn open_shot(&self, shot: &Shot) {
        open_external(&shot.path.display().to_string());
    }

    pub fn open_shot_lightbox(&mut self, source: String) {
        if source.trim().is_empty() {
            return;
        }
        self.modal = Some(Modal::ShotLightbox(source));
    }

    pub fn open_provider_login(&mut self, provider: Provider) {
        if provider == Provider::Steam {
            self.toast(tr("pv.steamManaged"), false);
            return;
        }
        self.modal = Some(Modal::ProviderLogin(ProviderLoginForm {
            provider,
            value: String::new(),
            error: None,
            busy: false,
        }));
    }

    pub fn submit_provider_login(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(Modal::ProviderLogin(form)) = self.modal.as_mut() else {
            return;
        };
        if form.busy {
            return;
        }
        let value = form.value.trim().to_string();
        if value.is_empty() || (form.provider == Provider::Itch && value.len() > 512) {
            form.error = Some(tr("pv.codeRequired").to_string());
            return;
        }
        form.busy = true;
        form.error = None;
        let provider = form.provider;
        self.jobs.provider_login(provider, value);
    }

    pub fn request_provider_disconnect(&mut self, provider: Provider) {
        if provider == Provider::Steam {
            return;
        }
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.request_confirm(ConfirmState {
            title: format!(
                "{} · {}",
                tr("pv.disconnect"),
                backend::provider_label(provider)
            ),
            body: tr("pv.disconnectBody").to_string(),
            confirm_label: tr("pv.disconnect").to_string(),
            danger: true,
            action: ConfirmAction::DisconnectProvider(provider),
        });
    }

    pub fn install_tool(&mut self, tool: provider_tools::ManagedToolId) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        if !self.tool_busy.insert(tool) {
            return;
        }
        self.toast(tr("pv.toolInstalling"), false);
        self.jobs.install_tool(tool);
    }

    // -----------------------------------------------------------------------
    // Lancement / arrêt
    // -----------------------------------------------------------------------

    pub fn play_game(&mut self, game_id: &str) {
        if self.demo {
            self.toast(tr("toast.demoLaunch"), false);
            return;
        }
        if self.running.contains_key(game_id) {
            self.open_detail(game_id);
            return;
        }
        if self.launching.contains(game_id) {
            return;
        }
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if game.exe_missing() && !game.launches_via_steam() {
            let name = game.name.clone();
            self.modal = Some(Modal::LaunchHelp(LaunchHelpState {
                game_id: game_id.to_string(),
                name,
                message: format!(
                    "{} : {}",
                    tr("detail.exeMissing"),
                    if game.exe.trim().is_empty() {
                        "aucun chemin défini".to_string()
                    } else {
                        game.exe.clone()
                    }
                ),
            }));
            return;
        }
        if let Some(app_id) = game.steam_launch_app_id() {
            if steamlib::manifest_path(app_id).is_none() {
                let name = game.name.clone();
                self.modal = Some(Modal::LaunchHelp(LaunchHelpState {
                    game_id: game_id.to_string(),
                    name: name.clone(),
                    message: tf("steam.missing", &[("name", &name)]),
                }));
                return;
            }
            self.launching.insert(game_id.to_string());
            self.jobs.launch_steam(game_id.to_string(), app_id);
            return;
        }
        if session::active_session_running(game_id) {
            self.toast(tr("detail.playingNow"), false);
            return;
        }
        self.launching.insert(game_id.to_string());
        let settings = self.library.settings.clone();
        let library = self.library.clone();
        self.jobs
            .launch(game_id.to_string(), game, settings, library);
    }

    pub fn stop_game(&mut self, game_id: &str) {
        let Some(running) = self.running.get_mut(game_id) else {
            return;
        };
        if running.stopping {
            return;
        }
        if let Some(app_id) = running.steam_app_id {
            if let Err(error) = steamlib::stop_app(app_id) {
                self.toast(error, true);
                return;
            }
            running.stopping = true;
        } else if let Some(handle) = &running.handle {
            backend::stop_session(handle);
            running.stopping = true;
        }
    }

    // -----------------------------------------------------------------------
    // Modales
    // -----------------------------------------------------------------------

    pub fn open_add_modal(&mut self) {
        self.modal = Some(Modal::Add(AddGameForm {
            name: String::new(),
            exe: String::new(),
            args: self.library.settings.default_args.clone(),
            error: None,
            steam_hits: None,
            steam_loading: false,
            selected_app: None,
            steam_preview: None,
            preview_loading: false,
        }));
    }

    pub fn open_edit_modal(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id) else {
            return;
        };
        let proton = match &game.proton {
            ProtonMode::Default => ProtonEdit::Default,
            ProtonMode::Native => ProtonEdit::Native,
            ProtonMode::Runtime(key) => ProtonEdit::Runtime(key.clone()),
        };
        self.scroll_edit_modal = 0.0;
        self.scroll_edit_content = 1240.0;
        let form = EditGameForm {
            game_id: game.id.clone(),
            name: game.name.clone(),
            exe: game.exe.clone(),
            args: game.args.clone(),
            developer: game.developer.clone(),
            genres: game.genres.join(", "),
            released: game.released.clone(),
            description: game.description.clone(),
            tags: game.tags.join(", "),
            status: game.status,
            favorite: game.favorite,
            proton,
            prefix: game.prefix.clone().unwrap_or_default(),
            umu: game.umu,
            proton_log: game.proton_log,
            anticheat: game.anticheat,
            gamemode: game.launch.gamemode,
            mangohud: game.launch.mangohud,
            mangohud_options: MangoHudForm::from_options(&game.launch.mangohud_options),
            gamescope: game.launch.gamescope,
            gamescope_width: game.launch.gamescope_width.to_string(),
            gamescope_height: game.launch.gamescope_height.to_string(),
            prime: game.launch.prime,
            wrapper: game.launch.wrapper.clone(),
            pre_launch: game.launch.pre_launch_script.clone(),
            thunderstore: game.mod_sources.thunderstore.clone(),
            gamebanana: game.mod_sources.gamebanana.clone(),
            nexus: game.mod_sources.nexus.clone(),
            umu_game_id: game.umu_game_id.clone(),
            gamescope_fsr: game.launch.gamescope_fsr,
            gamescope_hdr: game.launch.gamescope_hdr,
            gamescope_vrr: game.launch.gamescope_vrr,
            gamescope_fps: game.launch.gamescope_fps.to_string(),
            wine_sync: wine_sync_value(game.launch.wine_sync),
            env: game
                .env
                .iter()
                .filter(|variable| {
                    !variable
                        .name
                        .eq_ignore_ascii_case(config::DLL_OVERRIDES_VAR)
                })
                .cloned()
                .collect(),
            dll_source: game.dll_source.clone().unwrap_or_default(),
            dll_overrides: config::dll_overrides_from_env(&game.env),
            dll_input: String::new(),
            dlls: None,
            dlls_loading: false,
            meta: EditMetaState::default(),
            steam_app_id: game
                .steam_app_id
                .map(|value| value.to_string())
                .unwrap_or_default(),
            rawg_id: game
                .rawg_id
                .map(|value| value.to_string())
                .unwrap_or_default(),
            igdb_id: game
                .igdb_id
                .map(|value| value.to_string())
                .unwrap_or_default(),
            sgdb_id: game
                .sgdb_id
                .map(|value| value.to_string())
                .unwrap_or_default(),
            tabs: if game.tabs.is_empty() {
                DetailTab::ALL.to_vec()
            } else {
                game.tabs.clone()
            },
            error: None,
        };
        self.modal = Some(Modal::Edit(Box::new(form)));
        // Comme Tauri à l'ouverture de l'onglet DLL : analyse automatique du
        // dossier source (hors démo, où les chemins sont fictifs).
        if !self.demo {
            self.edit_scan_dlls();
        }
    }

    pub fn submit_add(&mut self) {
        let Some(Modal::Add(form)) = self.modal.as_ref() else {
            return;
        };
        let name = form.name.trim().to_string();
        let exe = form.exe.trim().to_string();
        let args = form.args.clone();
        if name.is_empty() {
            if let Some(Modal::Add(form)) = self.modal.as_mut() {
                form.error = Some(tr("add.nameRequired").to_string());
            }
            return;
        }
        if exe.is_empty() {
            if let Some(Modal::Add(form)) = self.modal.as_mut() {
                form.error = Some(tr("add.exeRequired").to_string());
            }
            return;
        }
        let settings = self.library.settings.clone();
        let selected = form.selected_app;
        let preview = form.steam_preview.clone();
        let mut game = self.build_default_game(&name, &exe, &settings);
        game.args = args;
        if let Some(app_id) = selected {
            game.steam_app_id = Some(app_id);
            if let Some(Ok(data)) = preview {
                if game.developer.trim().is_empty() {
                    game.developer = data.developer;
                }
                if game.released.trim().is_empty() {
                    game.released = data.released;
                }
                if game.genres.is_empty() {
                    game.genres = data.genres;
                }
                if game.description.trim().is_empty() {
                    game.description = data.description;
                }
            }
        }
        let id = game.id.clone();
        self.library.games.push(game.clone());
        self.modal = None;
        self.mark_dirty();
        let _ = self.save_now();
        self.toast(tr("toast.added"), false);
        self.open_detail(&id);
        if let Some(app_id) = selected {
            self.jobs
                .game_link_steam(id.clone(), game.clone(), app_id, settings.clone());
        } else {
            self.jobs
                .artwork_fetch(id.clone(), game.clone(), settings.clone(), None);
        }
        self.jobs.resolve_game_ids(id, game, settings);
    }

    pub fn submit_edit(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        let form_data = EditGameForm {
            game_id: form.game_id.clone(),
            name: form.name.clone(),
            exe: form.exe.clone(),
            args: form.args.clone(),
            developer: form.developer.clone(),
            genres: form.genres.clone(),
            released: form.released.clone(),
            description: form.description.clone(),
            tags: form.tags.clone(),
            status: form.status,
            favorite: form.favorite,
            proton: form.proton.clone(),
            prefix: form.prefix.clone(),
            umu: form.umu,
            proton_log: form.proton_log,
            anticheat: form.anticheat,
            gamemode: form.gamemode,
            mangohud: form.mangohud,
            mangohud_options: form.mangohud_options.clone(),
            gamescope: form.gamescope,
            gamescope_width: form.gamescope_width.clone(),
            gamescope_height: form.gamescope_height.clone(),
            prime: form.prime,
            wrapper: form.wrapper.clone(),
            pre_launch: form.pre_launch.clone(),
            thunderstore: form.thunderstore.clone(),
            gamebanana: form.gamebanana.clone(),
            nexus: form.nexus.clone(),
            umu_game_id: form.umu_game_id.clone(),
            gamescope_fsr: form.gamescope_fsr,
            gamescope_hdr: form.gamescope_hdr,
            gamescope_vrr: form.gamescope_vrr,
            gamescope_fps: form.gamescope_fps.clone(),
            wine_sync: form.wine_sync.clone(),
            env: form.env.clone(),
            dll_source: form.dll_source.clone(),
            dll_overrides: form.dll_overrides.clone(),
            dll_input: String::new(),
            dlls: None,
            dlls_loading: false,
            meta: EditMetaState::default(),
            steam_app_id: form.steam_app_id.clone(),
            rawg_id: form.rawg_id.clone(),
            igdb_id: form.igdb_id.clone(),
            sgdb_id: form.sgdb_id.clone(),
            tabs: form.tabs.clone(),
            error: form.error.clone(),
        };
        if form_data.name.trim().is_empty() {
            if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                form.error = Some(tr("add.nameRequired").to_string());
            }
            return;
        }
        let steam_app_id = match parse_optional_id::<u32>(&form_data.steam_app_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.error = Some(tr("edit.invalidId").to_string());
                }
                return;
            }
        };
        let rawg_id = match parse_optional_id::<u64>(&form_data.rawg_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.error = Some(tr("edit.invalidId").to_string());
                }
                return;
            }
        };
        let igdb_id = match parse_optional_id::<u64>(&form_data.igdb_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.error = Some(tr("edit.invalidId").to_string());
                }
                return;
            }
        };
        let sgdb_id = match parse_optional_id::<u64>(&form_data.sgdb_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.error = Some(tr("edit.invalidId").to_string());
                }
                return;
            }
        };
        let settings = self.library.settings.clone();
        let Some(game) = self.library.get_mut(&form_data.game_id) else {
            self.modal = None;
            return;
        };
        let before = game.clone();
        let old_exe = game.exe.clone();
        game.name = form_data.name.trim().to_string();
        game.exe = form_data.exe.trim().to_string();
        if old_exe != game.exe {
            for installation in &mut game.installations {
                if installation.exe == old_exe {
                    installation.exe = game.exe.clone();
                }
            }
        }
        game.args = form_data.args.trim().to_string();
        game.developer = form_data.developer.trim().to_string();
        game.genres = split_list(&form_data.genres);
        game.released = form_data.released.trim().to_string();
        game.description = form_data.description.trim().to_string();
        game.tags = split_list(&form_data.tags);
        game.status = form_data.status;
        game.favorite = form_data.favorite;
        if game.steam_launch_app_id().is_none() {
            game.proton = match form_data.proton {
                ProtonEdit::Default => ProtonMode::Default,
                ProtonEdit::Native => ProtonMode::Native,
                ProtonEdit::Runtime(key) => ProtonMode::Runtime(key),
            };
        }
        game.prefix = if form_data.prefix.trim().is_empty() {
            None
        } else {
            Some(form_data.prefix.trim().to_string())
        };
        game.umu = form_data.umu;
        game.proton_log = form_data.proton_log;
        game.anticheat = form_data.anticheat;
        game.launch.gamemode = form_data.gamemode;
        game.launch.mangohud = form_data.mangohud;
        game.launch.mangohud_options = form_data.mangohud_options.to_options();
        game.launch.gamescope = form_data.gamescope;
        game.launch.gamescope_width = form_data
            .gamescope_width
            .trim()
            .parse::<u32>()
            .unwrap_or(game.launch.gamescope_width)
            .clamp(320, 7680);
        game.launch.gamescope_height = form_data
            .gamescope_height
            .trim()
            .parse::<u32>()
            .unwrap_or(game.launch.gamescope_height)
            .clamp(200, 4320);
        game.launch.prime = form_data.prime;
        game.launch.wrapper = form_data.wrapper.trim().to_string();
        game.launch.pre_launch_script = form_data.pre_launch.trim().to_string();
        game.mod_sources = quark::config::ModSources {
            thunderstore: form_data.thunderstore.trim().to_string(),
            gamebanana: form_data.gamebanana.trim().to_string(),
            nexus: form_data.nexus.trim().to_string(),
        };
        game.umu_game_id = form_data.umu_game_id.trim().to_string();
        game.launch.gamescope_fsr = form_data.gamescope_fsr;
        game.launch.gamescope_hdr = form_data.gamescope_hdr;
        game.launch.gamescope_vrr = form_data.gamescope_vrr;
        game.launch.gamescope_fps = form_data
            .gamescope_fps
            .trim()
            .parse::<u32>()
            .unwrap_or(game.launch.gamescope_fps)
            .min(1000);
        game.launch.wine_sync = parse_wine_sync(&form_data.wine_sync);
        // Les overrides DLL (WINEDLLOVERRIDES) restent gérés par leur propre
        // éditeur : on les conserve tels quels pendant l'édition des variables.
        let mut env: Vec<quark::config::EnvVar> = before
            .env
            .iter()
            .filter(|variable| {
                variable
                    .name
                    .eq_ignore_ascii_case(config::DLL_OVERRIDES_VAR)
            })
            .cloned()
            .collect();
        for variable in &form_data.env {
            let name = variable.name.trim();
            if name.is_empty() || name.eq_ignore_ascii_case(config::DLL_OVERRIDES_VAR) {
                continue;
            }
            let value = variable.value.trim().to_string();
            if let Some(existing) = env
                .iter_mut()
                .find(|current| current.name.eq_ignore_ascii_case(name))
            {
                existing.value = value;
            } else {
                env.push(quark::config::EnvVar::new(name, value));
            }
        }
        // Les overrides DLL édités dans la modale remplacent WINEDLLOVERRIDES.
        config::set_dll_overrides(&mut env, &form_data.dll_overrides);
        game.env = env;
        game.dll_source = if form_data.dll_source.trim().is_empty() {
            None
        } else {
            Some(form_data.dll_source.trim().to_string())
        };
        game.steam_app_id = steam_app_id;
        game.rawg_id = rawg_id;
        game.igdb_id = igdb_id;
        game.sgdb_id = sgdb_id;
        game.tabs = DetailTab::ALL
            .iter()
            .copied()
            .filter(|tab| form_data.tabs.contains(tab))
            .collect();
        let touched: Vec<String> = [
            ("args", before.args.trim() != game.args.trim()),
            ("proton", before.proton != game.proton),
            ("prefix", before.prefix != game.prefix),
            ("anticheat", before.anticheat != game.anticheat),
            ("umu", before.umu != game.umu),
            ("proton_log", before.proton_log != game.proton_log),
            (
                "launch.gamemode",
                before.launch.gamemode != game.launch.gamemode,
            ),
            (
                "launch.mangohud",
                before.launch.mangohud != game.launch.mangohud,
            ),
            (
                "launch.mangohud_options",
                before.launch.mangohud_options != game.launch.mangohud_options,
            ),
            (
                "launch.gamescope",
                before.launch.gamescope != game.launch.gamescope,
            ),
            (
                "launch.gamescope_width",
                before.launch.gamescope_width != game.launch.gamescope_width,
            ),
            (
                "launch.gamescope_height",
                before.launch.gamescope_height != game.launch.gamescope_height,
            ),
            (
                "launch.gamescope_fsr",
                before.launch.gamescope_fsr != game.launch.gamescope_fsr,
            ),
            (
                "launch.gamescope_hdr",
                before.launch.gamescope_hdr != game.launch.gamescope_hdr,
            ),
            (
                "launch.gamescope_vrr",
                before.launch.gamescope_vrr != game.launch.gamescope_vrr,
            ),
            (
                "launch.gamescope_fps",
                before.launch.gamescope_fps != game.launch.gamescope_fps,
            ),
            ("launch.prime", before.launch.prime != game.launch.prime),
            (
                "launch.wrapper",
                before.launch.wrapper != game.launch.wrapper,
            ),
            (
                "launch.pre_launch_script",
                before.launch.pre_launch_script != game.launch.pre_launch_script,
            ),
            (
                "launch.wine_sync",
                before.launch.wine_sync != game.launch.wine_sync,
            ),
            ("env", before.env != game.env),
            ("tabs", before.tabs != game.tabs),
        ]
        .into_iter()
        .filter(|(_, changed)| *changed)
        .map(|(key, _)| key.to_string())
        .collect();
        game.refresh_inherited_touched(&settings, &touched);
        self.modal = None;
        self.mark_dirty();
        self.toast(tr("toast.saved"), false);
    }

    pub fn request_confirm(&mut self, confirm: ConfirmState) {
        self.modal = Some(Modal::Confirm(confirm));
    }

    /// Ferme la modale courante et restaure celle qui était empilée (par
    /// exemple l'installateur derrière la confirmation de sortie).
    pub fn dismiss_modal(&mut self) {
        self.modal = self.return_modal.take().map(|previous| *previous);
        if self.pending_quit && !matches!(self.modal, Some(Modal::Confirm(_))) {
            self.pending_quit = false;
        }
    }

    // -----------------------------------------------------------------------
    // Fermeture : confirmation de sortie
    // -----------------------------------------------------------------------

    /// Parties et installateurs qui seraient interrompus par une sortie.
    pub fn quit_blockers(&self) -> (usize, usize) {
        let sessions = self.running.len();
        let installers = usize::from(
            matches!(&self.modal, Some(Modal::Installer(state)) if state.running)
                || matches!(
                    &self.return_modal.as_deref(),
                    Some(Modal::Installer(state)) if state.running
                ),
        );
        (sessions, installers)
    }

    /// Demande de sortie (Ctrl+Q, menu de l'icône, mode sans icône). Renvoie
    /// `true` quand une confirmation est affichée.
    pub fn request_quit(&mut self) -> bool {
        let (sessions, installers) = self.quit_blockers();
        if sessions == 0 && installers == 0 {
            self.quitting = true;
            return false;
        }
        self.show_quit_confirm(sessions, installers);
        true
    }

    /// Affiche la confirmation de sortie sans perdre la modale en cours.
    pub fn show_quit_confirm(&mut self, sessions: usize, installers: usize) {
        self.pending_quit = true;
        self.window_show_requested = true;
        if matches!(self.modal, Some(Modal::Confirm(_))) {
            return;
        }
        if !matches!(self.modal, Some(Modal::PickFile(_)))
            && let Some(previous) = self.modal.take()
        {
            self.return_modal = Some(Box::new(previous));
        }
        self.modal = Some(Modal::Confirm(ConfirmState {
            title: tr("quit.title").to_string(),
            body: tf(
                "quit.body",
                &[
                    ("sessions", &sessions.to_string()),
                    ("installers", &installers.to_string()),
                ],
            ),
            confirm_label: tr("quit.confirm").to_string(),
            danger: true,
            action: ConfirmAction::Quit,
        }));
    }

    /// Croix de la fenêtre : masquer dans la zone de notification, demander
    /// confirmation, ou quitter, comme l'ancienne version Tauri.
    pub fn on_window_close_request(&mut self) -> CloseRequest {
        let tray_on = (self.library.settings.tray_icon || self.tray_only) && self.tray_ready();
        self.close_request(tray_on)
    }

    fn close_request(&mut self, tray_on: bool) -> CloseRequest {
        if tray_on {
            return CloseRequest::HideToTray;
        }
        let (sessions, installers) = self.quit_blockers();
        if sessions > 0 || installers > 0 {
            self.show_quit_confirm(sessions, installers);
            return CloseRequest::ConfirmQuit;
        }
        self.quitting = true;
        CloseRequest::Quit
    }

    // -----------------------------------------------------------------------
    // Bilan de santé : bandeau
    // -----------------------------------------------------------------------

    /// Problèmes importants du dernier bilan de santé : nombre total, nombre
    /// de critiques et signature (pour ne pas réafficher un bandeau masqué
    /// tant que la liste n'a pas changé).
    pub fn health_banner(&self) -> Option<(usize, usize, String)> {
        let report = self.health.as_ref()?;
        let important: Vec<&extra_maintenance::HealthIssue> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == "critical" || issue.severity == "warning")
            .collect();
        if important.is_empty() {
            return None;
        }
        let mut ids: Vec<&str> = important
            .iter()
            .map(|issue| {
                if issue.id.trim().is_empty() {
                    issue.code.as_str()
                } else {
                    issue.id.as_str()
                }
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let signature = ids.join(",");
        if self.health_dismissed.as_deref() == Some(signature.as_str()) {
            return None;
        }
        let critical = important
            .iter()
            .filter(|issue| issue.severity == "critical")
            .count();
        Some((important.len(), critical, signature))
    }

    pub fn dismiss_health_banner(&mut self) {
        if let Some((_, _, signature)) = self.health_banner() {
            self.health_dismissed = Some(signature);
        }
    }

    pub fn open_health_issues(&mut self) {
        self.settings_search.clear();
        self.navigate(View::Settings);
        self.set_settings_tab(SettingsTab::About);
    }

    // -----------------------------------------------------------------------
    // Tâches de démarrage (identifiants, illustrations, santé)
    // -----------------------------------------------------------------------

    /// Planifie les tâches de démarrage comme l'ancienne interface :
    /// identifiants à 2,5 s, illustrations à 5 s, bilan de santé tout de suite.
    pub fn schedule_startup_tasks(&mut self, now: Instant) {
        self.startup_ids_at = Some(now + STARTUP_IDS_DELAY);
        self.startup_artwork_at = Some(now + STARTUP_ARTWORK_DELAY);
        self.health_loading = true;
        self.jobs.health_check(self.library.clone());
    }

    fn startup_tick(&mut self) {
        self.run_startup_tasks(Instant::now(), !self.demo);
    }

    /// Exécute les tâches de démarrage échues. `run_jobs` est faux en démo
    /// (aucune écriture, aucun accès réseau) mais vrai dans les tests qui
    /// vérifient l'envoi des tâches.
    fn run_startup_tasks(&mut self, now: Instant, run_jobs: bool) {
        if self.startup_ids_at.is_some_and(|due| now >= due) {
            self.startup_ids_at = None;
            if run_jobs {
                self.jobs
                    .resolve_missing_ids(self.library.games.clone(), self.library.settings.clone());
            }
        }
        if self.startup_artwork_at.is_some_and(|due| now >= due) {
            self.startup_artwork_at = None;
            if run_jobs {
                self.jobs
                    .backfill_artwork(self.library.games.clone(), self.library.settings.clone());
            }
        }
    }

    // -----------------------------------------------------------------------
    // Icône de notification (zone de notification)
    // -----------------------------------------------------------------------

    /// L'icône est enregistrée auprès du bureau et répond encore.
    pub fn tray_ready(&self) -> bool {
        self.tray.as_ref().is_some_and(TrayService::is_ready)
    }

    /// Icône demandée : réglage actif, démarrage à la connexion (comme Tauri)
    /// ou mode `--tray`.
    pub fn tray_desired(&self) -> bool {
        !self.demo
            && (self.library.settings.tray_icon
                || self.library.settings.start_at_login
                || self.tray_only)
    }

    fn tray_recent(&self) -> Vec<(String, String)> {
        self.library
            .recent_games(5)
            .into_iter()
            .map(|game| (game.id.clone(), game.name.clone()))
            .collect()
    }

    /// Démarre en mode icône seule (`--tray`) et crée l'icône si demandée.
    pub fn start_tray(&mut self, tray_only: bool) {
        self.tray_only = tray_only;
        let _ = self.sync_tray();
    }

    /// Applique les réglages à l'icône : création, statut actif/passif, langue
    /// et jeux récents. Renvoie une erreur seulement si la création échoue.
    pub fn sync_tray(&mut self) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let visible = self.tray_desired();
        self.tray_visible = visible;
        if self.tray.is_none() {
            if !(visible && crate::tray::available()) {
                return Ok(());
            }
            let state = crate::tray::TrayState {
                language: self.library.settings.ui_language,
                visible,
                recent: self.tray_recent(),
            };
            match TrayService::spawn(self.jobs.clone(), state) {
                Ok(service) => {
                    self.tray = Some(service);
                    self.tray_failures = 0;
                }
                Err(error) => {
                    self.tray_failures = self.tray_failures.saturating_add(1);
                    eprintln!("{error}");
                    return Err(error);
                }
            }
        }
        if let Some(tray) = &self.tray {
            tray.update(
                self.library.settings.ui_language,
                visible,
                self.tray_recent(),
            );
        }
        Ok(())
    }

    /// Met à jour le menu de l'icône (langue, jeux récents) sans la créer.
    pub fn refresh_tray(&mut self) {
        if let Some(tray) = &self.tray {
            tray.update(
                self.library.settings.ui_language,
                self.tray_visible,
                self.tray_recent(),
            );
        }
    }

    fn tray_tick(&mut self) {
        if self.tray.is_some() {
            self.refresh_tray();
        } else if self.tray_desired()
            && crate::tray::available()
            && self.tray_failures == 0
            && !self.library.settings.tray_icon
            && !self.tray_only
        {
            // Démarrage à la connexion activé après coup : une seule tentative.
            let _ = self.sync_tray();
        }
    }

    pub fn shutdown_tray(&mut self) {
        if let Some(tray) = self.tray.take() {
            tray.shutdown();
        }
    }

    pub fn handle_tray_action(&mut self, action: TrayAction) {
        match action {
            TrayAction::ToggleWindow => self.toggle_window_from_tray(self.tray_ready()),
            TrayAction::OpenWindow => self.window_show_requested = true,
            TrayAction::LaunchRecent(id) => {
                self.window_show_requested = true;
                self.play_game(&id);
            }
            TrayAction::QuitRequest => {
                self.request_quit();
            }
        }
    }

    fn toggle_window_from_tray(&mut self, tray_ready: bool) {
        if self.tray_visible && tray_ready {
            self.window_toggle_requested = true;
        } else {
            self.window_show_requested = true;
        }
    }

    pub fn confirm_action(&mut self) {
        let Some(Modal::Confirm(confirm)) = self.modal.take() else {
            return;
        };
        match confirm.action {
            ConfirmAction::Quit => {
                self.pending_quit = false;
                self.quitting = true;
            }
            ConfirmAction::RemoveGame(id) => {
                if self.running.contains_key(&id) || self.launching.contains(&id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                let before = self.library.games.len();
                let removed: Vec<Game> = self
                    .library
                    .games
                    .iter()
                    .filter(|game| game.id == id)
                    .cloned()
                    .collect();
                self.library.games.retain(|game| game.id != id);
                if self.library.games.len() != before {
                    for record in &mut self.library.provider_library.games {
                        if record.quark_game_id.as_deref() == Some(id.as_str()) {
                            record.quark_game_id = None;
                        }
                    }
                    if self
                        .detail
                        .as_ref()
                        .is_some_and(|detail| detail.game_id == id)
                    {
                        self.detail = None;
                    }
                    remember_ignored_steam_apps(&mut self.library, &removed);
                    self.mark_dirty();
                    let _ = self.save_now();
                    self.toast(tr("toast.removed"), false);
                }
            }
            ConfirmAction::RemoveGameFolder(id) => {
                if self.running.contains_key(&id) || self.launching.contains(&id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                if self.demo {
                    self.toast(tr("toast.demoDisabled"), true);
                    return;
                }
                let Some(game) = self.library.get(&id).cloned() else {
                    return;
                };
                if game.launches_via_steam() {
                    self.toast(tr("remove.steamManaged"), true);
                    return;
                }
                if let Some(folder) = extra_catalog::game_folder_target(&game, None) {
                    let root = self
                        .library
                        .provider_library
                        .games
                        .iter()
                        .find(|record| record.quark_game_id.as_deref() == Some(id.as_str()))
                        .and_then(|record| record.install_root.clone());
                    let mut other_games: Vec<PathBuf> = Vec::new();
                    for other in self.library.games.iter().filter(|other| other.id != id) {
                        let exe = other.exe_path();
                        if exe.is_absolute() {
                            other_games.push(exe);
                        }
                        other_games.extend(
                            other
                                .installations
                                .iter()
                                .filter_map(|installation| installation.path.as_deref())
                                .map(PathBuf::from)
                                .filter(|path| path.is_absolute()),
                        );
                    }
                    let settings = self.library.settings.clone();
                    if let Err(error) = extra_catalog::remove_game_folder(
                        &folder,
                        root.as_ref().and_then(|path| path.to_str()),
                        &settings,
                        &other_games,
                    ) {
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                        return;
                    }
                }
                let removed: Vec<Game> = self
                    .library
                    .games
                    .iter()
                    .filter(|game| game.id == id)
                    .cloned()
                    .collect();
                self.library.games.retain(|game| game.id != id);
                for record in &mut self.library.provider_library.games {
                    if record.quark_game_id.as_deref() == Some(id.as_str()) {
                        record.quark_game_id = None;
                    }
                }
                if self
                    .detail
                    .as_ref()
                    .is_some_and(|detail| detail.game_id == id)
                {
                    self.detail = None;
                }
                remember_ignored_steam_apps(&mut self.library, &removed);
                self.mark_dirty();
                let _ = self.save_now();
                self.toast(tr("toast.removed"), false);
            }
            ConfirmAction::RemoveMissingGames(ids) => {
                let targets: HashSet<String> = ids.into_iter().collect();
                let mut removed: Vec<Game> = Vec::new();
                self.library.games.retain(|game| {
                    let keep = !targets.contains(&game.id)
                        || self.running.contains_key(&game.id)
                        || self.launching.contains(&game.id);
                    if !keep {
                        removed.push(game.clone());
                    }
                    keep
                });
                let count = removed.len();
                if count > 0 {
                    let gone: HashSet<String> =
                        removed.iter().map(|game| game.id.clone()).collect();
                    for record in &mut self.library.provider_library.games {
                        if record
                            .quark_game_id
                            .as_deref()
                            .is_some_and(|id| gone.contains(id))
                        {
                            record.quark_game_id = None;
                        }
                    }
                    if self
                        .detail
                        .as_ref()
                        .is_some_and(|detail| gone.contains(&detail.game_id))
                    {
                        self.detail = None;
                    }
                    remember_ignored_steam_apps(&mut self.library, &removed);
                    self.mark_dirty();
                    let _ = self.save_now();
                    let message = format!("{} · {}", tr("toast.removed"), count);
                    self.toast(message, false);
                }
            }
            ConfirmAction::UninstallProvider(key) => {
                self.uninstall_provider(&key);
            }
            ConfirmAction::UninstallProviders(keys) => {
                for key in keys {
                    self.uninstall_provider(&key);
                }
            }
            ConfirmAction::MergeDuplicates { keep, remove } => {
                if self.running.contains_key(&keep)
                    || self.running.contains_key(&remove)
                    || self.launching.contains(&keep)
                    || self.launching.contains(&remove)
                {
                    self.toast(tr("maint.mergeRunning"), true);
                    return;
                }
                self.merge_duplicates(&keep, &remove);
            }
            ConfirmAction::RestoreCloudSnapshot {
                game_id,
                snapshot_id,
            } => {
                self.restore_cloud_snapshot(&game_id, &snapshot_id);
            }
            ConfirmAction::ImportMigrationBundle => {}
            ConfirmAction::RemoveOrphanPrefix(path) => self.remove_orphan_prefix(&path),
            ConfirmAction::ClearGameCache(game_id) => self.clear_game_cache(&game_id),
            ConfirmAction::DeleteShot { game_id, path } => match std::fs::remove_file(&path) {
                Ok(()) => {
                    if let Some(detail) = self.detail.as_mut()
                        && detail.game_id == game_id
                        && let Some(list) = detail.shots.as_mut()
                    {
                        list.retain(|shot| shot.path != path);
                    }
                    self.toast(tr("shots.deleted"), false);
                }
                Err(error) => {
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
                }
            },
            ConfirmAction::StopGame(id) => self.stop_game(&id),
            ConfirmAction::RemoveProvider(key) => {
                let record = self
                    .library
                    .provider_library
                    .games
                    .iter()
                    .find(|game| game.key == key)
                    .cloned();
                if let Some(record) = record {
                    self.remove_provider_game(&record);
                }
            }
            ConfirmAction::ProtonRemove { channel, label } => {
                if self.demo {
                    self.toast(tr("toast.demoDisabled"), false);
                } else if !self.proton_busy.contains(&channel) {
                    self.proton_error = None;
                    self.proton_busy.insert(channel.clone());
                    let message = tf("proton.removing", &[("name", &label)]);
                    self.toast(message, false);
                    self.jobs.proton_remove(channel);
                }
                // La confirmation de suppression est ouverte depuis la modale
                // Proton : on la retrouve une fois la suppression lancée.
                self.modal = self.return_modal.take().map(|previous| *previous);
            }
            ConfirmAction::RestoreBackup { game_id, backup_id } => {
                let Some(game) = self.library.get(&game_id).cloned() else {
                    return;
                };
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.backups_loading = true;
                }
                self.toast(tr("saves.restoring"), false);
                let settings = self.library.settings.clone();
                self.jobs.restore_backup(game_id, game, settings, backup_id);
            }
            ConfirmAction::DisconnectProvider(provider) => {
                self.jobs.provider_disconnect(provider);
            }
            ConfirmAction::UninstallMod { game_id, mod_id } => {
                if self.demo {
                    self.toast(tr("toast.demoDisabled"), false);
                    return;
                }
                let Some(detail) = self.detail.as_mut() else {
                    return;
                };
                if detail.game_id != game_id || detail.mods_busy.is_some() {
                    return;
                }
                let Some(game) = self.library.get(&game_id).cloned() else {
                    return;
                };
                detail.mods_busy = Some(tr("mods.uninstall").to_string());
                let nexus_key = self.library.settings.nexus_api_key.clone();
                self.jobs.mod_action(
                    game_id,
                    game,
                    nexus_key,
                    ModAction::Uninstall { id: mod_id },
                );
            }
        }
    }

    fn remove_provider_game(&mut self, record: &providers::model::ProviderGame) {
        // La confirmation annonce que le dossier d'installation est conservé :
        // on retire seulement l'entrée de la bibliothèque, sans toucher au disque.
        self.library
            .provider_library
            .games
            .retain(|game| game.key != record.key);
        self.mark_dirty();
        self.toast(tr("toast.removed"), false);
    }

    // -----------------------------------------------------------------------
    // Fichiers (sélecteur intégré)
    // -----------------------------------------------------------------------

    pub fn open_pick_file(&mut self, purpose: PickPurpose, start: Option<PathBuf>) {
        // Un sélecteur ouvert depuis un formulaire (ajout, édition) le met de
        // côté pour le restaurer tel quel à la validation ou à l'annulation.
        if self.modal.is_some()
            && !matches!(self.modal, Some(Modal::PickFile(_)))
            && let Some(previous) = self.modal.take()
        {
            self.return_modal = Some(Box::new(previous));
        }
        let default_dir = start
            .as_ref()
            .filter(|path| path.is_dir())
            .cloned()
            .or_else(|| {
                start
                    .as_ref()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
                    .filter(|path| path.is_dir())
            })
            .or_else(|| config::home_dir().is_dir().then(config::home_dir))
            .unwrap_or_else(|| PathBuf::from("/"));
        let mut picker = FilePicker {
            purpose,
            dir: default_dir,
            entries: Vec::new(),
            selected: None,
            error: None,
            show_hidden: false,
        };
        refresh_picker_entries(&mut picker);
        self.modal = Some(Modal::PickFile(picker));
    }

    pub fn cancel_picker(&mut self) {
        if let Some(previous) = self.return_modal.take() {
            self.modal = Some(*previous);
        } else {
            self.modal = None;
        }
    }

    pub fn picker_confirm(&mut self) {
        let Some(Modal::PickFile(picker)) = self.modal.as_ref() else {
            return;
        };
        let chosen = picker.selected.clone();
        let is_folder = matches!(picker.purpose, PickPurpose::Folder(_));
        let path = if is_folder {
            chosen.unwrap_or_else(|| picker.dir.clone())
        } else {
            match chosen {
                Some(path) => path,
                None => return,
            }
        };
        let purpose = match &picker.purpose {
            PickPurpose::Artwork { game_id, kind } => PickPurpose::Artwork {
                game_id: game_id.clone(),
                kind: *kind,
            },
            PickPurpose::Exe(target) => PickPurpose::Exe(target.clone()),
            PickPurpose::Folder(target) => PickPurpose::Folder(target.clone()),
        };
        // Restaure le formulaire d'origine s'il y en avait un.
        self.modal = self.return_modal.take().map(|previous| *previous);
        match purpose {
            PickPurpose::Artwork { game_id, kind } => {
                self.modal = None;
                self.apply_artwork_path(&game_id, kind, path);
            }
            other => {
                let target = match other {
                    PickPurpose::Exe(target) | PickPurpose::Folder(target) => target,
                    _ => return,
                };
                let value = path.display().to_string();
                self.apply_picked_path(target, value);
            }
        }
    }

    fn apply_picked_path(&mut self, target: PickTarget, value: String) {
        match target {
            PickTarget::AddExe => {
                if let Some(Modal::Add(form)) = self.modal.as_mut() {
                    if form.name.trim().is_empty()
                        && let Some(stem) = Path::new(&value).file_stem()
                    {
                        form.name = stem.to_string_lossy().to_string();
                    }
                    form.exe = value;
                    form.error = None;
                }
            }
            PickTarget::EditExe => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.exe = value;
                }
            }
            PickTarget::EditPrefix => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.prefix = value;
                }
            }
            PickTarget::EditDllSource => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.dll_source = value;
                }
            }
            PickTarget::SettingsSaveRoot => {
                self.library.settings.save_root = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
                self.mark_dirty();
            }
            PickTarget::ProfileImport => {
                self.import_profile(Path::new(&value));
            }
            PickTarget::SettingsAutoBackupDir => {
                self.library.settings.auto_backup_dir = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
                self.mark_dirty();
            }
            PickTarget::ScanFolder => {
                self.start_scan(value);
            }
            PickTarget::Installer => {
                self.start_installer(&value);
            }
            PickTarget::ProfileExport => {
                if let Some(Modal::ExportPath(state)) = self.modal.as_mut() {
                    state.value = Path::new(&value)
                        .join("quark-profile.quarkprofile")
                        .display()
                        .to_string();
                    state.error = None;
                }
            }
            PickTarget::MigrationExport => {
                if let Some(Modal::ExportPath(state)) = self.modal.as_mut() {
                    state.value = Path::new(&value)
                        .join("quark-migration.quarkbundle")
                        .display()
                        .to_string();
                    state.error = None;
                }
            }
            PickTarget::MigrationImport => {
                self.import_migration(Path::new(&value));
            }
            PickTarget::LudusaviExportDir => {
                if let Some(backup_id) = self.restore_export_id.take()
                    && let Some(game) = self.library.get(&self.restore_game_id).cloned()
                {
                    self.restore_busy = true;
                    self.jobs.export_backup(
                        backup_id,
                        game,
                        self.library.settings.clone(),
                        PathBuf::from(&value),
                    );
                }
            }
            PickTarget::ExtensionFile => {
                self.extension_busy = true;
                self.jobs.extensions_import_file(
                    PathBuf::from(&value),
                    self.library.settings.extension_sources.clone(),
                    self.library.settings.disabled_sites.clone(),
                );
            }
            PickTarget::InstallerExe(game_id) => {
                if let Some(game) = self.library.get_mut(&game_id) {
                    game.exe = value;
                    game.normalize_installations();
                }
                self.mark_dirty();
            }
        }
    }

    fn apply_artwork_path(&mut self, game_id: &str, kind: AssetKind, source: PathBuf) {
        if !source.is_file() {
            self.toast(
                format!("{} : fichier introuvable.", tr("toast.error")),
                true,
            );
            return;
        }
        let destination = if self.demo {
            source.clone()
        } else {
            let dir = config::artwork_root().join(game_id);
            if let Err(error) = std::fs::create_dir_all(&dir) {
                self.toast(format!("{} : {error}", tr("toast.error")), true);
                return;
            }
            let ext = source
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.to_ascii_lowercase())
                .filter(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
                .unwrap_or_else(|| "png".to_string());
            let target = dir.join(format!("{}.{}", kind.stem(), ext));
            if let Err(error) = std::fs::copy(&source, &target) {
                self.toast(format!("{} : {error}", tr("toast.error")), true);
                return;
            }
            target
        };
        if let Some(game) = self.library.get_mut(game_id) {
            game.artwork.set(kind, destination);
        }
        self.mark_dirty();
        self.toast(tr("detail.artworkUpdated"), false);
    }

    pub fn clear_artwork(&mut self, game_id: &str, kind: AssetKind) {
        if let Some(game) = self.library.get_mut(game_id) {
            game.artwork.clear(kind);
        }
        self.mark_dirty();
    }

    pub fn open_artwork_picker(&mut self, game_id: &str, kind: AssetKind) {
        let start = self
            .library
            .get(game_id)
            .and_then(|game| game.artwork.get(kind).cloned());
        self.open_pick_file(
            PickPurpose::Artwork {
                game_id: game_id.to_string(),
                kind,
            },
            start,
        );
    }

    // -----------------------------------------------------------------------
    // Mes jeux / boutique
    // -----------------------------------------------------------------------

    pub fn import_steam_now(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        match backend::import_steam_installed(&mut self.library) {
            Ok(report) => {
                if report.found == 0 {
                    self.toast(tr("pv.noSteam"), false);
                    return;
                }
                if report.changed() {
                    self.mark_dirty();
                }
                let count = report.added + report.updated;
                if count == 0 {
                    self.toast(tr("pv.already"), false);
                } else {
                    self.toast(tf("pv.imported", &[("n", &count.to_string())]), false);
                }
            }
            Err(error) => self.toast(error, true),
        }
    }

    pub fn sync_all_providers(&mut self) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        self.sync_errors.clear();
        let mut errors = Vec::new();
        if !self.demo {
            match backend::import_steam_installed(&mut self.library) {
                Ok(report) => {
                    if report.changed() {
                        self.mark_dirty();
                    }
                }
                Err(error) => errors.push(format!("Steam : {error}")),
            }
        }
        let creds = credentials::load(&config::credentials_path()).unwrap_or_default();
        let providers_to_sync = [Provider::Epic, Provider::Gog, Provider::Itch];
        let mut jobs = Vec::new();
        for provider in providers_to_sync {
            let configured = match provider {
                Provider::Epic => epic_bridge::is_logged_in(),
                Provider::Gog => gog::GogAdapter::is_logged_in(),
                Provider::Itch => creds
                    .itch_api_key
                    .as_deref()
                    .is_some_and(|key| !key.trim().is_empty()),
                Provider::Steam => false,
            };
            if configured {
                jobs.push(provider);
            }
        }
        if jobs.is_empty() {
            self.syncing = false;
            if errors.is_empty() {
                self.toast(tr("mygames.synced"), false);
            } else {
                self.toast(
                    tf("mygames.syncPartial", &[("detail", &errors.join(" · "))]),
                    true,
                );
            }
            return;
        }
        self.sync_pending = jobs.len();
        self.sync_errors = errors;
        let existing = self.library.provider_library.games.clone();
        for provider in jobs {
            self.jobs
                .provider_sync_with(provider, existing.clone(), creds.clone());
        }
    }

    pub fn adopt_provider_game(&mut self, key: &ProviderGameKey) {
        let Some(record) = self
            .library
            .provider_library
            .games
            .iter()
            .find(|game| &game.key == key)
            .cloned()
        else {
            self.toast(tr("toast.error"), true);
            return;
        };
        if record.install_state != InstallState::Installed {
            self.toast(tr("mygames.installUnavailable"), false);
            return;
        }
        let settings = self.library.settings.clone();
        let existing = record
            .quark_game_id
            .as_deref()
            .filter(|id| self.library.get(id).is_some())
            .map(str::to_string)
            .or_else(|| {
                let normalized = record.title.trim().to_lowercase();
                self.library
                    .games
                    .iter()
                    .find(|game| {
                        game.name.trim().to_lowercase() == normalized
                            && (game.exe.trim().is_empty()
                                || record
                                    .install_path
                                    .as_ref()
                                    .is_some_and(|path| game.exe_path().starts_with(path)))
                    })
                    .map(|game| game.id.clone())
            });
        let cover = covers::cached(key);
        let id = if let Some(id) = existing {
            if let Some(game) = self.library.get_mut(&id) {
                if game.exe.trim().is_empty()
                    && let Some(exe) = &record.install_exe
                {
                    game.exe = exe.display().to_string();
                }
                if let Some(cover) = cover {
                    let missing = game
                        .artwork
                        .get(AssetKind::Cover)
                        .is_none_or(|path| !path.exists());
                    if missing {
                        game.artwork.set(AssetKind::Cover, cover);
                    }
                }
            }
            id
        } else {
            let mut game = Game::new(
                record.title.clone(),
                record
                    .install_exe
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default(),
            );
            game.args = settings.default_args.clone();
            game.proton = settings
                .default_proton
                .clone()
                .map(ProtonMode::Runtime)
                .unwrap_or_default();
            game.prefix = settings.default_prefix.clone();
            game.anticheat = settings.default_anticheat;
            game.launch = settings.default_launch.clone();
            game.proton_log = settings.default_proton_log;
            game.umu = settings.default_umu;
            game.env = settings
                .default_env
                .iter()
                .filter(|variable| variable.name != config::DLL_OVERRIDES_VAR)
                .cloned()
                .collect();
            game.tabs = settings.default_tabs.clone();
            game.refresh_inherited(&settings);
            game.normalize_installations();
            if let Some(cover) = cover {
                game.artwork.set(AssetKind::Cover, cover);
            }
            if let Some(exe) = &record.install_exe {
                game.upsert_installation(quark::config::Installation {
                    id: format!(
                        "{}:{}",
                        backend::provider_slug(key.provider),
                        key.product_id
                    ),
                    provider: Some(key.provider),
                    product_id: Some(key.product_id.clone()),
                    label: backend::provider_label(key.provider).to_string(),
                    path: record
                        .install_path
                        .as_ref()
                        .map(|path| path.display().to_string()),
                    exe: exe.display().to_string(),
                    installed: true,
                    ..Default::default()
                });
                game.normalize_installations();
            }
            let id = game.id.clone();
            self.library.games.push(game);
            id
        };
        if let Some(record) = self
            .library
            .provider_library
            .games
            .iter_mut()
            .find(|game| &game.key == key)
        {
            record.quark_game_id = Some(id.clone());
        }
        self.library.migrate_installations();
        self.library.activate_provider_installation(&id, key);
        self.mark_dirty();
        let name = record.title.clone();
        self.toast(tf("mygames.added", &[("name", &name)]), false);
    }

    pub fn open_provider_game(&mut self, record: &providers::model::ProviderGame) {
        if let Some(id) = record
            .quark_game_id
            .as_deref()
            .filter(|id| self.library.get(id).is_some())
        {
            let id = id.to_string();
            self.open_detail(&id);
        } else {
            self.adopt_provider_game(&record.key);
            if let Some(id) = self
                .library
                .provider_library
                .games
                .iter()
                .find(|game| game.key == record.key)
                .and_then(|game| game.quark_game_id.clone())
            {
                self.open_detail(&id);
            }
        }
    }

    pub fn store_search_now(&mut self) {
        let query = self.store_query.trim().to_string();
        if query.chars().count() < 2 {
            self.store_results = None;
            self.store_query_sent.clear();
            self.store_searching = false;
            return;
        }
        self.store_query_sent = query.clone();
        self.store_searching = true;
        self.jobs.store_search(query);
    }

    // -----------------------------------------------------------------------
    // Événements de fond
    // -----------------------------------------------------------------------

    pub fn handle_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::StoreLoaded {
                snapshot,
                refresh_error,
            } => {
                self.store_loading = false;
                self.store_refreshing = false;
                if snapshot.sections.is_empty() && refresh_error.is_some() {
                    self.store_error = refresh_error.clone();
                } else {
                    self.store = Some(snapshot);
                    if let Some(error) = refresh_error {
                        self.store_error =
                            Some(format!("{} : {}", tr("store.popularUnavailable"), error));
                    } else {
                        self.store_error = None;
                    }
                }
            }
            BackendEvent::StoreSearch { query, result } => {
                if query == self.store_query.trim() {
                    self.store_searching = false;
                    self.store_results = Some((query, result));
                }
            }
            BackendEvent::ProtonStatus(channels) => {
                self.proton_channels = channels;
                self.proton_loaded = true;
                if let Some((channel, repaired)) = self.proton_repair_pending.take() {
                    let row = self.proton_channels.iter().find(|row| row.id == channel);
                    let message = match row {
                        Some(row) if row.broken => {
                            (tr("proton.repairIncomplete").to_string(), true)
                        }
                        Some(row) if row.needs_update => {
                            (tr("proton.repairPartial").to_string(), true)
                        }
                        _ if repaired > 0 => (
                            tf("proton.repaired", &[("n", &repaired.to_string())]),
                            false,
                        ),
                        _ => (tr("proton.repairNone").to_string(), false),
                    };
                    self.toast(message.0, message.1);
                }
            }
            BackendEvent::ProtonProgress(progress) => {
                if progress.done {
                    self.proton_busy.remove(&progress.channel);
                } else {
                    self.proton_busy.insert(progress.channel.clone());
                }
                self.proton_progress
                    .insert(progress.channel.clone(), progress);
            }
            BackendEvent::ProtonDone { channel, result } => {
                self.proton_busy.remove(&channel);
                self.proton_loaded = false;
                self.jobs.proton_status();
                match result {
                    Ok(()) => self.toast(tr("proton.done"), false),
                    Err(error) => {
                        self.proton_error = Some(error.clone());
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            BackendEvent::ProtonRemoved { channel, result } => {
                self.proton_busy.remove(&channel);
                self.proton_progress.remove(&channel);
                self.proton_loaded = false;
                self.jobs.proton_status();
                match result {
                    Ok(()) => self.toast(tr("proton.removed"), false),
                    Err(error) => {
                        self.proton_error = Some(error.clone());
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            BackendEvent::ProtonRepaired { channel, result } => {
                self.proton_busy.remove(&channel);
                self.proton_progress.remove(&channel);
                self.proton_loaded = false;
                self.jobs.proton_status();
                match result {
                    Ok(repaired) => {
                        self.proton_repair_pending = Some((channel, repaired as u32));
                    }
                    Err(error) => {
                        self.proton_error = Some(error.clone());
                        self.toast(format!("{} : {error}", tr("toast.error")), true);
                    }
                }
            }
            BackendEvent::ProviderSynced { provider, result } => {
                let label = backend::provider_label(provider);
                match result {
                    Ok(synced) => {
                        let current = self.library.provider_library.games.clone();
                        self.library.provider_library.games =
                            backend::merge_provider_sync(provider, &current, synced);
                        self.mark_dirty();
                    }
                    Err(error) => {
                        self.sync_errors.push(format!("{label} : {error}"));
                    }
                }
                self.sync_pending = self.sync_pending.saturating_sub(1);
                if self.sync_pending == 0 {
                    self.syncing = false;
                    if self.sync_errors.is_empty() {
                        self.toast(tr("mygames.synced"), false);
                    } else {
                        let detail = self.sync_errors.join(" · ");
                        let key = if self.sync_errors.len() >= 3 {
                            "mygames.syncFailed"
                        } else {
                            "mygames.syncPartial"
                        };
                        self.toast(tf(key, &[("detail", &detail)]), true);
                    }
                }
            }
            BackendEvent::News { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.news_loading = false;
                    detail.news = Some(result);
                }
            }
            BackendEvent::Verified { game_id, checks } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.verifying = false;
                    detail.checks = Some(checks);
                }
            }
            BackendEvent::DiskScan(report) => {
                self.disk_loading = false;
                self.disk = Some(report);
            }
            BackendEvent::Doctor(report) => {
                self.doctor_loading = false;
                self.doctor = Some(report);
            }
            BackendEvent::UpdateChecked(result) => match result {
                Ok(release) => self.update_state = UpdateState::Latest(release),
                Err(error) => self.update_state = UpdateState::Error(error),
            },
            BackendEvent::Backups { game_id, result } => {
                if self.restore_game_id == game_id {
                    self.on_restore_backups_listed(result.clone());
                }
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.backups_loading = false;
                    detail.backups = Some(result);
                }
            }
            BackendEvent::RestorePreview {
                game_id,
                backup_id: _,
                result,
            } => {
                if self.restore_game_id == game_id {
                    self.restore_busy = false;
                    self.restore_preview = Some(result);
                }
            }
            BackendEvent::BackupExported {
                backup_id: _,
                result,
            } => {
                self.restore_busy = false;
                match result {
                    Ok(path) => self.toast(tf("saves.exported", &[("path", &path)]), false),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            BackendEvent::BackupDone {
                game_id,
                message,
                error,
                backups,
                created,
            } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.backups_loading = false;
                    if let Some(list) = backups {
                        detail.backups = Some(Ok(list));
                    }
                }
                if self.restore_game_id == game_id && !created {
                    if error {
                        self.on_restore_backup_finished(Err(message.clone()));
                    } else {
                        self.on_restore_backup_finished(Ok(message.clone()));
                    }
                }
                if created && !error && !self.demo && self.library.settings.notify_save_done {
                    let _ = crate::notify::notify("Quark", &message);
                }
                self.toast(message, error);
            }
            BackendEvent::SteamLaunched {
                game_id,
                started_ts,
                app_id,
            } => {
                self.launching.remove(&game_id);
                let name = self
                    .library
                    .get(&game_id)
                    .map(|game| game.name.clone())
                    .unwrap_or_default();
                self.running.insert(
                    game_id.clone(),
                    RunningInfo {
                        started_ts,
                        secs: 0,
                        stopping: false,
                        handle: None,
                        steam_app_id: Some(app_id),
                        name: name.clone(),
                    },
                );
                self.toast(tf("toast.launched", &[("name", &name)]), false);
            }
            BackendEvent::SessionLaunched {
                game_id,
                started_ts,
                handle,
            } => {
                self.launching.remove(&game_id);
                let name = self
                    .library
                    .get(&game_id)
                    .map(|game| game.name.clone())
                    .unwrap_or_default();
                self.running.insert(
                    game_id.clone(),
                    RunningInfo {
                        started_ts,
                        secs: 0,
                        stopping: false,
                        handle: Some(handle),
                        steam_app_id: None,
                        name: name.clone(),
                    },
                );
                self.toast(tf("toast.launched", &[("name", &name)]), false);
            }
            BackendEvent::LaunchFailed { game_id, message } => {
                self.launching.remove(&game_id);
                let name = self
                    .library
                    .get(&game_id)
                    .map(|game| game.name.clone())
                    .unwrap_or_default();
                self.toast(format!("{} : {}", tr("toast.error"), message), true);
                self.modal = Some(Modal::LaunchHelp(LaunchHelpState {
                    game_id,
                    name,
                    message,
                }));
            }
            BackendEvent::SessionTick {
                game_id,
                secs,
                stopping,
            } => {
                if let Some(running) = self.running.get_mut(&game_id) {
                    running.secs = secs;
                    running.stopping = running.stopping || stopping;
                }
            }
            BackendEvent::SessionEnded {
                game_id,
                secs,
                fps_avg,
                code,
                needs_backup,
            } => {
                self.launching.remove(&game_id);
                let running = self.running.remove(&game_id);
                let name = running
                    .as_ref()
                    .map(|run| run.name.clone())
                    .or_else(|| self.library.get(&game_id).map(|game| game.name.clone()))
                    .unwrap_or_default();
                if let Some(game) = self.library.get_mut(&game_id) {
                    game.record_session_with_fps(
                        running
                            .as_ref()
                            .map(|run| run.started_ts)
                            .unwrap_or_else(|| config::now_ts() - secs as i64),
                        secs,
                        fps_avg,
                    );
                }
                self.mark_dirty();
                let _ = self.save_now();
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                    && detail.tab == GameTab::Log
                {
                    let path = config::session_log(&game_id);
                    detail.log = Some(session::read_log_tail(&path, 400));
                }
                if code == Some(-1) {
                    self.toast(tr("toast.steamLaunchTimeout"), true);
                } else {
                    self.toast(tf("toast.stopped", &[("name", &name)]), false);
                }
                crate::extra_cloud::after_session(
                    &self.jobs,
                    &self.library,
                    &game_id,
                    needs_backup,
                );
                if !self.demo && self.library.settings.notify_session_done {
                    let body = tf(
                        "notify.sessionDone",
                        &[("name", &name), ("time", &human_secs(secs))],
                    );
                    let _ = crate::notify::notify("Quark", &body);
                }
            }
            BackendEvent::Achievements { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.achievements_loading = false;
                    detail.achievements = Some(result);
                }
            }
            BackendEvent::ModsLoaded {
                game_id,
                result,
                sources,
            } => {
                let mut changed = false;
                if let Some(game) = self.library.get_mut(&game_id)
                    && game.mod_sources != sources
                {
                    game.mod_sources = sources;
                    changed = true;
                }
                if changed {
                    self.mark_dirty();
                }
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.mods_loading = false;
                    detail.mods = Some(result);
                }
            }
            BackendEvent::ModDone {
                game_id,
                message,
                error,
                report,
            } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.mods_busy = None;
                    detail.mod_updates = None;
                    if let Some(report) = report {
                        detail.mods = Some(Ok(report));
                    }
                }
                self.toast(message, error);
            }
            BackendEvent::ShotsListed { game_id, shots } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.shots_loading = false;
                    detail.shots = Some(shots);
                }
            }
            BackendEvent::ShotDone { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.shots_capturing = false;
                }
                match result {
                    Ok(shot) => {
                        if let Some(detail) = self.detail.as_mut()
                            && detail.game_id == game_id
                        {
                            let list = detail.shots.get_or_insert_with(Vec::new);
                            list.retain(|existing| existing.path != shot.path);
                            list.insert(0, shot.clone());
                        }
                        self.toast(
                            tf(
                                "toast.screenshot",
                                &[("path", &shot.path.display().to_string())],
                            ),
                            false,
                        );
                    }
                    Err(error) => {
                        self.toast(format!("{} : {}", tr("toast.error"), error), true);
                    }
                }
            }
            BackendEvent::ProviderLogin { provider, result } => {
                let is_current = matches!(
                    &self.modal,
                    Some(Modal::ProviderLogin(form)) if form.provider == provider
                );
                match result {
                    Ok(message) => {
                        if is_current {
                            self.modal = None;
                        }
                        self.toast(message, false);
                        self.sync_all_providers();
                    }
                    Err(error) => {
                        let mut shown = false;
                        if let Some(Modal::ProviderLogin(form)) = self.modal.as_mut()
                            && form.provider == provider
                        {
                            form.busy = false;
                            form.error = Some(error.clone());
                            shown = true;
                        }
                        if !shown {
                            self.toast(format!("{} : {}", tr("toast.error"), error), true);
                        }
                    }
                }
            }
            BackendEvent::ProviderDisconnected { provider, result } => match result {
                Ok(()) => {
                    if provider == Provider::Itch {
                        let before = self.library.provider_library.games.len();
                        self.library
                            .provider_library
                            .games
                            .retain(|game| game.key.provider != Provider::Itch);
                        if self.library.provider_library.games.len() != before {
                            self.mark_dirty();
                        }
                    }
                    self.toast(tr("pv.disconnected"), false);
                }
                Err(error) => {
                    self.toast(format!("{} : {}", tr("toast.error"), error), true);
                }
            },
            BackendEvent::ToolInstalled { tool, result } => {
                self.tool_busy.remove(&tool);
                match result {
                    Ok(()) => self.toast(tr("pv.toolDone"), false),
                    Err(error) => {
                        self.toast(format!("{} : {}", tr("toast.error"), error), true);
                    }
                }
            }
            BackendEvent::UpdateInstalling => {
                self.update_installing = true;
            }
            BackendEvent::UpdateInstalled(result) => {
                self.update_installing = false;
                match result {
                    Ok(()) => self.toast(tr("settings.updateInstalled"), false),
                    Err(error) => {
                        self.toast(format!("{} : {}", tr("toast.error"), error), true);
                    }
                }
            }
            BackendEvent::ExtensionsUpdated {
                sources,
                cache,
                message,
                error,
            } => {
                self.extension_busy = false;
                if self.library.settings.extension_sources != sources {
                    self.library.settings.extension_sources = sources;
                    self.mark_dirty();
                }
                self.extension_cache = cache;
                if let Some(message) = message {
                    self.extension_url.clear();
                    self.toast(message, false);
                }
                if let Some(error) = error {
                    self.toast(format!("{} : {}", tr("toast.error"), error), true);
                }
            }
            BackendEvent::SteamAutoImport {
                installed,
                playtimes,
            } => {
                if !self.demo && self.library.settings.steam_auto_import {
                    let report = backend::import_steam_installed_with(
                        &mut self.library,
                        &installed,
                        &playtimes,
                        true,
                    );
                    if report.added + report.updated > 0 {
                        self.mark_dirty();
                    }
                    if report.added > 0 {
                        self.toast(
                            tf("toast.steamImported", &[("n", &report.added.to_string())]),
                            false,
                        );
                    }
                }
            }
            BackendEvent::ProtonAutoUpdated { updated, failed } => {
                if !updated.is_empty() {
                    self.toast(
                        tf("proton.autoUpdated", &[("names", &updated.join(", "))]),
                        false,
                    );
                    self.lib_runtimes = proton::detect_runtimes();
                    self.proton_loaded = false;
                    self.jobs.proton_status();
                }
                if !failed.is_empty() {
                    let names = failed
                        .iter()
                        .map(|(label, _)| label.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let detail = failed
                        .iter()
                        .map(|(label, error)| format!("{label} : {error}"))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    self.toast(
                        format!(
                            "{} ({detail})",
                            tf("proton.autoUpdateFailed", &[("names", &names)])
                        ),
                        true,
                    );
                }
            }
            BackendEvent::Pad { action, pressed } => {
                if self.window_focused {
                    self.on_pad(action, pressed);
                }
            }
            BackendEvent::DeckStatus(status) => self.on_deck_status(status),
            BackendEvent::ModUpdates { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.mod_updates_loading = false;
                    detail.mod_updates = Some(result);
                }
            }
            BackendEvent::Toast { message, error } => self.toast(message, error),
            BackendEvent::Tray(action) => self.handle_tray_action(action),
            BackendEvent::Extra(event) => self.handle_extra(event),
        }
    }

    fn handle_extra(&mut self, event: Box<dyn std::any::Any + Send>) {
        self.dispatch_extra(event);
    }

    /// Travail périodique : sauvegarde différée, carrousel, recherche, etc.
    pub fn tick(&mut self) {
        self.flush_if_due();
        self.auto_backup_tick();
        self.toasts
            .retain(|toast| toast.at.elapsed() < Duration::from_secs(6));
        let settings = &self.library.settings;
        let hero_count = self.hero_games().len();
        if settings.carousel_auto && hero_count > 1 {
            let delay = settings.carousel_secs.clamp(3.0, 60.0) as u64;
            if self.hero_last.elapsed() >= Duration::from_secs(delay) {
                self.hero_index = (self.hero_index + 1) % hero_count;
                self.hero_last = Instant::now();
            }
        } else if hero_count > 0 {
            self.hero_index %= hero_count;
        }
        if let Some(due) = self.store_search_due
            && Instant::now() >= due
        {
            self.store_search_due = None;
            if self.store_query.trim() != self.store_query_sent {
                self.store_search_now();
            }
        }
        self.queue_tick();
        self.startup_tick();
        self.tray_tick();
    }

    pub fn on_store_query_changed(&mut self) {
        let query = self.store_query.trim().to_string();
        if query.chars().count() < 2 {
            self.store_search_due = None;
            self.store_results = None;
            self.store_searching = false;
            self.store_query_sent.clear();
        } else if query != self.store_query_sent {
            self.store_search_due = Some(Instant::now() + Duration::from_millis(450));
        }
    }

    // -----------------------------------------------------------------------
    // Accueil, bibliothèque, palette
    // -----------------------------------------------------------------------

    pub fn hero_games(&self) -> Vec<&Game> {
        let mut games: Vec<&Game> = self.library.games.iter().collect();
        let by_name = |a: &&Game, b: &&Game| a.name.to_lowercase().cmp(&b.name.to_lowercase());
        match self.library.settings.home_sort {
            HomeSort::Recent => games.sort_by(|a, b| {
                b.last_played
                    .unwrap_or(0)
                    .cmp(&a.last_played.unwrap_or(0))
                    .then_with(|| by_name(a, b))
            }),
            HomeSort::Added => {
                games.sort_by(|a, b| b.added_at.cmp(&a.added_at).then_with(|| by_name(a, b)))
            }
            HomeSort::Playtime => games.sort_by(|a, b| {
                b.playtime_secs
                    .cmp(&a.playtime_secs)
                    .then_with(|| by_name(a, b))
            }),
            HomeSort::Favorites => games.sort_by(|a, b| {
                b.favorite
                    .cmp(&a.favorite)
                    .then(b.last_played.unwrap_or(0).cmp(&a.last_played.unwrap_or(0)))
                    .then_with(|| by_name(a, b))
            }),
        }
        games.truncate(HomeSort::CAROUSEL);
        games
    }

    pub fn filtered_games(&self) -> Vec<&Game> {
        let query = self.lib_query.trim().to_lowercase();
        let mut games: Vec<&Game> = self
            .library
            .games
            .iter()
            .filter(|game| self.lib_filter.matches(game))
            .filter(|game| {
                query.is_empty()
                    || game.name.to_lowercase().contains(&query)
                    || game.developer.to_lowercase().contains(&query)
                    || game
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
                    || game
                        .genres
                        .iter()
                        .any(|genre| genre.to_lowercase().contains(&query))
            })
            .collect();
        match self.lib_sort {
            LibrarySort::Name => games.sort_by_key(|game| game.name.to_lowercase()),
            LibrarySort::Playtime => games.sort_by(|a, b| {
                b.playtime_secs
                    .cmp(&a.playtime_secs)
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            LibrarySort::Recent => games.sort_by(|a, b| {
                b.last_played
                    .unwrap_or(0)
                    .cmp(&a.last_played.unwrap_or(0))
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            LibrarySort::Added => games.sort_by(|a, b| {
                b.added_at
                    .cmp(&a.added_at)
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
            LibrarySort::Favorite => games.sort_by(|a, b| {
                b.favorite
                    .cmp(&a.favorite)
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            }),
        }
        games
    }

    pub fn library_grid_columns(&self, width: f32) -> usize {
        let tile = self.library.settings.grid_tile_width.clamp(120.0, 320.0);
        let gap = 18.0;
        (((width + gap) / (tile + gap)).floor() as usize).clamp(2, 10)
    }

    pub fn toggle_favorite(&mut self, game_id: &str) {
        if let Some(game) = self.library.get_mut(game_id) {
            game.favorite = !game.favorite;
        }
        self.mark_dirty();
    }

    pub fn change_theme(&mut self, id: &str) {
        self.library.settings.theme = id.to_string();
        self.mark_dirty();
    }

    pub fn cycle_theme(&mut self) {
        let ids = crate::theme::theme_ids();
        let current = self.library.settings.theme.clone();
        let index = ids
            .iter()
            .position(|(id, _)| *id == current)
            .map(|index| (index + 1) % ids.len())
            .unwrap_or(0);
        let next = ids[index].0.to_string();
        self.change_theme(&next);
    }

    pub fn change_language(&mut self, language: UiLanguage) {
        self.library.settings.ui_language = language;
        i18n::set_language(language);
        self.mark_dirty();
        self.refresh_tray();
    }

    pub fn open_wrapped(&mut self) {
        let year = quark::stats::wrapped_years(&self.library).first().copied();
        self.modal = Some(Modal::Wrapped(WrappedState { year, step: 0 }));
    }

    pub fn palette_items(&self, query: &str) -> Vec<PaletteItem> {
        let mut items: Vec<PaletteItem> = Vec::new();
        for view in View::ALL {
            if view == View::Settings {
                continue;
            }
            items.push(PaletteItem {
                label: view.label().to_string(),
                hint: tr("palette.navigate").to_string(),
                action: PaletteAction::Navigate(view),
            });
        }
        for tab in SettingsTab::ALL {
            items.push(PaletteItem {
                label: format!("{} · {}", View::Settings.label(), tab.label()),
                hint: tr("palette.navigate").to_string(),
                action: PaletteAction::OpenSettings(tab),
            });
        }
        if !self.demo {
            items.push(PaletteItem {
                label: tr("library.add").to_string(),
                hint: tr("palette.action").to_string(),
                action: PaletteAction::AddGame,
            });
        }
        items.push(PaletteItem {
            label: tr("store.refresh").to_string(),
            hint: tr("palette.action").to_string(),
            action: PaletteAction::RefreshStore,
        });
        items.push(PaletteItem {
            label: tr("settings.checkUpdates").to_string(),
            hint: tr("palette.action").to_string(),
            action: PaletteAction::CheckUpdates,
        });
        items.push(PaletteItem {
            label: tr("palette.cycleTheme").to_string(),
            hint: tr("palette.action").to_string(),
            action: PaletteAction::CycleTheme,
        });
        items.push(PaletteItem {
            label: tr("wrapped.open").to_string(),
            hint: tr("palette.action").to_string(),
            action: PaletteAction::OpenWrapped,
        });
        for game in &self.library.games {
            items.push(PaletteItem {
                label: game.name.clone(),
                hint: tr("palette.game").to_string(),
                action: PaletteAction::PlayGame(game.id.clone()),
            });
            items.push(PaletteItem {
                label: game.name.clone(),
                hint: tr("palette.openGame").to_string(),
                action: PaletteAction::OpenGame(game.id.clone()),
            });
        }
        let needle = query.trim().to_lowercase();
        if !needle.is_empty() {
            items.retain(|item| {
                item.label.to_lowercase().contains(&needle)
                    || item.hint.to_lowercase().contains(&needle)
            });
        }
        items.truncate(40);
        items
    }

    pub fn run_palette_action(&mut self, action: PaletteAction) {
        self.palette = None;
        match action {
            PaletteAction::Navigate(view) => self.navigate(view),
            PaletteAction::OpenSettings(tab) => self.open_settings_tab(tab),
            PaletteAction::OpenGame(id) => self.open_detail(&id),
            PaletteAction::PlayGame(id) => self.play_game(&id),
            PaletteAction::AddGame => self.open_add_modal(),
            PaletteAction::RefreshStore => {
                self.navigate(View::Store);
                self.refresh_store();
            }
            PaletteAction::CheckUpdates => {
                self.open_settings_tab(SettingsTab::About);
                self.check_updates();
            }
            PaletteAction::CycleTheme => {
                self.cycle_theme();
                let label = self.theme().label;
                self.toast(tf("palette.themeChanged", &[("name", &label)]), false);
            }
            PaletteAction::OpenWrapped => self.open_wrapped(),
        }
    }

    pub fn handle_global_keys(&mut self, keys: &[crate::ui::KeyPress]) {
        use crate::ui::Key;
        if keys.is_empty() {
            return;
        }
        let mut open_palette = false;
        for press in keys {
            if press.ctrl && matches!(press.key, Key::Char('k') | Key::Char('K')) {
                open_palette = true;
                continue;
            }
            if press.key == Key::Escape {
                if self.palette.is_some() {
                    self.palette = None;
                } else if matches!(self.modal, Some(Modal::PickFile(_))) {
                    self.cancel_picker();
                } else if matches!(&self.modal, Some(Modal::ProviderLogin(form)) if form.busy) {
                    // Connexion en cours : laisser la tâche se terminer.
                } else if matches!(&self.modal, Some(Modal::Installer(state)) if state.running) {
                    // Installation en cours : Échap ne doit pas perdre la modale.
                } else if matches!(self.modal, Some(Modal::Onboarding(_))) {
                    // Le guide de démarrage se termine par ses boutons.
                } else if self.modal.is_some() {
                    // Une confirmation ou un formulaire se ferme avec Échap.
                    self.dismiss_modal();
                } else if self.detail.is_some() {
                    self.close_detail();
                }
                continue;
            }
            if self.modal.is_some() || self.palette.is_some() {
                continue;
            }
            if press.ctrl && matches!(press.key, Key::Char('f') | Key::Char('F')) {
                if self.view == View::Library && self.detail.is_none() {
                    self.lib_focus_pending = true;
                } else if self.view == View::Store {
                    self.store_focus_pending();
                }
            }
            if press.ctrl && matches!(press.key, Key::Char('q') | Key::Char('Q')) && !self.demo {
                self.request_quit();
                continue;
            }
            if press.ctrl && press.key == Key::Char('1') {
                self.navigate(View::Home);
            }
            if press.ctrl && press.key == Key::Char('2') {
                self.navigate(View::Store);
            }
            if press.ctrl && press.key == Key::Char('3') {
                self.navigate(View::Library);
            }
            if press.ctrl && press.key == Key::Char('4') {
                self.navigate(View::MyGames);
            }
            if press.ctrl && press.key == Key::Char('5') {
                self.navigate(View::Downloads);
            }
            if press.ctrl && press.key == Key::Char('6') {
                self.navigate(View::Settings);
            }
            if press.ctrl && press.key == Key::Char('n') && !self.demo {
                self.open_add_modal();
            }
            let shortcut_spec = self.library.settings.screenshot_key.trim().to_string();
            if !shortcut_spec.is_empty()
                && let Some(shortcut) =
                    keys::parse_shortcut(&shortcut_spec).or_else(|| keys::parse_shortcut("F12"))
                && keys::shortcut_matches(press, &shortcut)
            {
                self.on_screenshot_shortcut();
                continue;
            }
            if press.key == Key::F5 {
                match self.view {
                    View::Store => self.refresh_store(),
                    View::MyGames => self.sync_all_providers(),
                    View::Settings => match self.settings_tab {
                        SettingsTab::Disk => self.rescan_disk(),
                        SettingsTab::About => self.refresh_doctor(),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        if open_palette {
            if self.palette.is_some() {
                self.palette = None;
            } else if self.modal.is_none() {
                self.palette = Some(PaletteState {
                    query: String::new(),
                    selected: 0,
                    focus_pending: true,
                });
            }
        }
    }

    fn store_focus_pending(&mut self) {
        self.palette = None;
        self.store_focus_pending = true;
    }
}

/// Retient les identifiants Steam des jeux retirés manuellement pour que
/// l'import automatique ne les réajoute pas au prochain passage.
pub fn remember_ignored_steam_apps(library: &mut Library, removed: &[Game]) -> bool {
    use quark::providers::model::Provider;
    let mut changed = false;
    for game in removed {
        let mut ids: Vec<u32> = Vec::new();
        if let Some(id) = game.steam_app_id {
            ids.push(id);
        }
        for installation in &game.installations {
            if installation.provider != Some(Provider::Steam) {
                continue;
            }
            if let Some(id) = installation
                .product_id
                .as_deref()
                .and_then(|value| value.parse::<u32>().ok())
            {
                ids.push(id);
            }
        }
        for id in ids {
            if !library.settings.steam_auto_import_ignored.contains(&id) {
                library.settings.steam_auto_import_ignored.push(id);
                changed = true;
            }
        }
    }
    changed
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

/// Relit le dossier courant du sélecteur de fichiers.
pub fn refresh_picker_entries(picker: &mut FilePicker) {
    picker.entries.clear();
    picker.selected = None;
    picker.error = None;
    let Ok(read) = std::fs::read_dir(&picker.dir) else {
        picker.error = Some(tr("picker.unreadable").to_string());
        return;
    };
    let mut entries = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !picker.show_hidden && name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let is_dir = meta.is_dir();
        if !is_dir && let PickPurpose::Artwork { .. } = picker.purpose {
            let ext = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
                continue;
            }
        }
        entries.push(PickEntry {
            name,
            path,
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries.truncate(800);
    picker.entries = entries;
}

/// Taille lisible (unités binaires, comme l'ancienne interface).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} o")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

pub fn human_secs(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    if hours > 0 {
        format!("{hours} h {minutes:02}")
    } else if minutes > 0 {
        format!("{minutes} min")
    } else {
        format!("{secs} s")
    }
}

pub fn clock_secs(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn date_label(ts: i64) -> String {
    let day = quark::stats::day_of(ts);
    quark::stats::date_label(day)
}

pub fn relative_time(ts: i64) -> String {
    let now = config::now_ts();
    let delta = (now - ts).max(0);
    if delta < 60 {
        tr("time.now").to_string()
    } else if delta < 3600 {
        tf("time.minutes", &[("n", &(delta / 60).to_string())])
    } else if delta < 86_400 {
        tf("time.hours", &[("n", &(delta / 3600).to_string())])
    } else if delta < 86_400 * 30 {
        tf("time.days", &[("n", &(delta / 86_400).to_string())])
    } else if delta < 86_400 * 365 {
        tf(
            "time.months",
            &[("n", &(delta / (86_400 * 30)).to_string())],
        )
    } else {
        tf(
            "time.years",
            &[("n", &(delta / (86_400 * 365)).to_string())],
        )
    }
}

pub fn game_hero_source(game: &Game) -> Option<String> {
    game.artwork
        .get(AssetKind::Hero)
        .or_else(|| game.artwork.get(AssetKind::Cover))
        .map(|path| path.display().to_string())
}

pub fn game_logo_source(game: &Game) -> Option<String> {
    game.artwork
        .get(AssetKind::Logo)
        .map(|path| path.display().to_string())
}

pub fn game_cover_source(game: &Game) -> Option<String> {
    game.artwork
        .get(AssetKind::Cover)
        .or_else(|| game.artwork.get(AssetKind::Hero))
        .map(|path| path.display().to_string())
}

pub fn provider_cover_source(
    library: &Library,
    record: &providers::model::ProviderGame,
) -> Option<String> {
    if let Some(path) = covers::cached(&record.key) {
        return Some(path.display().to_string());
    }
    if let Some(id) = record
        .quark_game_id
        .as_deref()
        .and_then(|id| library.get(id))
    {
        return game_cover_source(id);
    }
    record.cover_url.clone()
}

pub fn open_external(url: &str) {
    let _ = std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Copie un texte dans le presse-papiers via l'outil disponible du bureau.
pub fn copy_text(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    for (program, args) in [
        ("wl-copy", &[][..]),
        ("xclip", &["-selection", "clipboard"][..]),
        ("xsel", &["--clipboard", "--input"][..]),
    ] {
        let Ok(mut child) = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take()
            && stdin.write_all(text.as_bytes()).is_err()
        {
            continue;
        }
        // xclip/xsel gardent la main pour servir la sélection : on ne les
        // attend pas, wl-copy rend la main tout de suite.
        if program == "wl-copy" {
            let _ = child.wait();
        }
        return true;
    }
    false
}

pub fn open_folder_path(path: &Path) {
    let _ = session::open_folder(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extra_maintenance::{HealthIssue, HealthReport, MaintenanceEvent};
    use crate::extra_metadata::MetadataEvent;
    use std::sync::Arc;
    use std::sync::mpsc::{self, Receiver};

    fn demo_app() -> (App, Receiver<BackendEvent>) {
        let (tx, rx) = mpsc::channel();
        let jobs = Jobs::new(tx, Arc::new(|| {}), true);
        (App::new(true, false, jobs), rx)
    }

    fn metadata_events(rx: &Receiver<BackendEvent>) -> Vec<MetadataEvent> {
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let BackendEvent::Extra(boxed) = event
                && let Ok(metadata) = boxed.downcast::<MetadataEvent>()
            {
                events.push(*metadata);
            }
        }
        events
    }

    fn health_issue(id: &str, severity: &str) -> HealthIssue {
        HealthIssue {
            id: id.to_string(),
            severity: severity.to_string(),
            code: format!("code-{id}"),
            detail: "détail".to_string(),
            fix: None,
        }
    }

    fn health_report(issues: Vec<HealthIssue>) -> HealthReport {
        HealthReport {
            checked_at: 0,
            issues,
        }
    }

    fn running_installer() -> Modal {
        Modal::Installer(InstallerState {
            game_id: "hollow-knight".to_string(),
            title: "Hollow Knight".to_string(),
            path: "/tmp/jeu.exe".to_string(),
            running: true,
            result: None,
        })
    }

    #[test]
    fn onglets_de_fiche_dans_l_ordre_tauri() {
        assert_eq!(
            GameTab::ALL,
            [
                GameTab::Overview,
                GameTab::Media,
                GameTab::Shots,
                GameTab::Achievements,
                GameTab::News,
                GameTab::Activity,
                GameTab::Notes,
                GameTab::Launch,
                GameTab::Log,
                GameTab::Mods,
            ]
        );
    }

    #[test]
    fn travaux_de_demarrage_reparent_et_nettoyent() {
        let (mut app, _rx) = demo_app();
        let data_dir = std::env::temp_dir().join(format!(
            "quark-startup-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        // Ancienne capture rangée sous le nom du jeu, et reste de mise à jour.
        let legacy_shots = data_dir.join("screenshots").join("Hollow-Knight");
        std::fs::create_dir_all(&legacy_shots).unwrap();
        std::fs::write(legacy_shots.join("capture-old.png"), b"png").unwrap();
        let updates = data_dir.join("updates");
        std::fs::create_dir_all(&updates).unwrap();
        std::fs::write(updates.join("quark-3.7.0.tar.gz"), b"archive").unwrap();
        std::fs::write(updates.join("notes.txt"), b"garde").unwrap();
        let count = app.library.provider_library.games.len();
        // Un jeu de boutique resté « Installation… » dont le dossier a disparu.
        let index = app
            .library
            .provider_library
            .games
            .iter()
            .position(|record| record.key.provider != Provider::Gog)
            .expect("un jeu de boutique en démo");
        {
            let record = &mut app.library.provider_library.games[index];
            record.install_state = InstallState::Installing;
            record.install_path = Some(PathBuf::from("/nonexistent/quark-install-interrompue"));
        }
        // Un autre jeu dont le dossier est présent : il redevient installé.
        let other = (index + 1) % count;
        let present = std::env::temp_dir().join(format!(
            "quark-install-presente-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&present).unwrap();
        {
            let record = &mut app.library.provider_library.games[other];
            record.key.provider = Provider::Epic;
            record.install_state = InstallState::Queued;
            record.install_path = Some(present.clone());
        }

        assert!(
            startup_repair(&mut app.library, &data_dir),
            "les états transitoires doivent être réparés"
        );
        let repaired = &app.library.provider_library.games[index];
        assert_eq!(repaired.install_state, InstallState::NotInstalled);
        assert!(repaired.install_path.is_none());
        let kept = &app.library.provider_library.games[other];
        assert_eq!(kept.install_state, InstallState::Installed);
        assert_eq!(kept.install_path.as_deref(), Some(present.as_path()));
        // La capture héritée rejoint le dossier de l'identifiant du jeu.
        let hollow_id = app
            .library
            .games
            .iter()
            .find(|game| game.name == "Hollow Knight")
            .map(|game| game.id.clone())
            .expect("jeu Hollow Knight en démo");
        let moved = data_dir
            .join("screenshots")
            .join(crate::shots::safe_name(&hollow_id))
            .join("capture-old.png");
        assert!(moved.is_file(), "capture migrée vers {moved:?}");
        assert!(!legacy_shots.exists());
        // Seules les archives de mise à jour sont supprimées.
        assert!(!updates.join("quark-3.7.0.tar.gz").exists());
        assert!(updates.join("notes.txt").exists());
        // Un second passage ne change plus rien.
        assert!(!startup_repair(&mut app.library, &data_dir));
        let _ = std::fs::remove_dir_all(&data_dir);
        let _ = std::fs::remove_dir_all(&present);
    }

    #[test]
    fn taches_de_demarrage_planifiees_puis_executees() {
        let (mut app, rx) = demo_app();
        assert!(app.startup_ids_at.is_none());
        assert!(app.startup_artwork_at.is_none());
        assert!(!app.health_loading);
        let base = Instant::now();
        app.schedule_startup_tasks(base);
        assert_eq!(app.startup_ids_at, Some(base + STARTUP_IDS_DELAY));
        assert_eq!(app.startup_artwork_at, Some(base + STARTUP_ARTWORK_DELAY));
        assert!(app.health_loading);

        // Rien n'est lancé avant l'échéance.
        app.run_startup_tasks(base + STARTUP_IDS_DELAY - Duration::from_millis(1), true);
        assert!(app.startup_ids_at.is_some());
        assert!(app.startup_artwork_at.is_some());
        assert!(metadata_events(&rx).is_empty());

        // À 2,5 s : identifiants seulement.
        app.run_startup_tasks(base + STARTUP_IDS_DELAY, true);
        assert!(app.startup_ids_at.is_none());
        assert!(app.startup_artwork_at.is_some());
        let events = metadata_events(&rx);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, MetadataEvent::IdsResolved { .. }))
        );

        // À 5 s : illustrations (la passe se termine, même vide en démo).
        app.run_startup_tasks(base + STARTUP_ARTWORK_DELAY, true);
        assert!(app.startup_artwork_at.is_none());
        let events = metadata_events(&rx);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, MetadataEvent::ArtworkBackfillDone))
        );

        // Un second passage ne relance rien.
        app.run_startup_tasks(base + STARTUP_ARTWORK_DELAY + Duration::from_secs(30), true);
        assert!(metadata_events(&rx).is_empty());

        // `tick` exécute aussi les tâches échues (en démo, sans tâche).
        app.schedule_startup_tasks(Instant::now() - Duration::from_secs(30));
        app.tick();
        assert!(app.startup_ids_at.is_none());
        assert!(app.startup_artwork_at.is_none());
        assert!(metadata_events(&rx).is_empty());
    }

    #[test]
    fn bandeau_de_sante_affiche_masque_puis_rouvert() {
        let (mut app, _rx) = demo_app();
        assert_eq!(app.health_banner(), None);

        // Un bilan sans problème important n'affiche rien.
        app.handle_event(BackendEvent::Extra(Box::new(MaintenanceEvent::Health(
            health_report(vec![health_issue("info", "info")]),
        ))));
        assert!(!app.health_loading);
        assert_eq!(app.health_banner(), None);

        // Avertissement + critique + information : deux problèmes, un critique.
        app.handle_event(BackendEvent::Extra(Box::new(MaintenanceEvent::Health(
            health_report(vec![
                health_issue("w1", "warning"),
                health_issue("crit", "critical"),
                health_issue("info", "info"),
            ]),
        ))));
        let (count, critical, signature) = app.health_banner().unwrap();
        assert_eq!((count, critical), (2, 1));
        assert_eq!(signature, "crit,w1");

        // Masqué : il reste caché tant que la liste n'a pas changé.
        app.dismiss_health_banner();
        assert_eq!(app.health_banner(), None);
        app.handle_event(BackendEvent::Extra(Box::new(MaintenanceEvent::Health(
            health_report(vec![
                health_issue("w1", "warning"),
                health_issue("crit", "critical"),
                health_issue("info", "info"),
            ]),
        ))));
        assert_eq!(app.health_banner(), None);

        // Nouveau problème : le bandeau revient, les identifiants sont dédupliqués.
        app.handle_event(BackendEvent::Extra(Box::new(MaintenanceEvent::Health(
            health_report(vec![
                health_issue("w1", "warning"),
                health_issue("w1", "warning"),
                health_issue("w2", "warning"),
                health_issue("crit", "critical"),
            ]),
        ))));
        let (count, critical, signature) = app.health_banner().unwrap();
        assert_eq!((count, critical), (4, 1));
        assert_eq!(signature, "crit,w1,w2");

        // Les problèmes sans identifiant utilisent leur code comme signature.
        app.health = Some(health_report(vec![
            health_issue("", "warning"),
            health_issue("", "warning"),
        ]));
        assert_eq!(app.health_banner(), Some((2, 0, "code-".to_string())));

        // « Voir » ouvre les réglages sur À propos, sans filtre de recherche.
        app.settings_search = "proton".to_string();
        app.view = View::Home;
        app.settings_tab = SettingsTab::General;
        app.open_health_issues();
        assert_eq!(app.view, View::Settings);
        assert_eq!(app.settings_tab, SettingsTab::About);
        assert!(app.settings_search.is_empty());
    }

    #[test]
    fn confirmation_de_fermeture_et_sortie() {
        // Rien ne bloque : sortie immédiate.
        let (mut app, _rx) = demo_app();
        assert_eq!(app.quit_blockers(), (0, 0));
        assert!(!app.request_quit());
        assert!(app.quitting);
        assert!(!app.pending_quit);

        // Sans icône, la croix quitte directement.
        let (mut app, _rx) = demo_app();
        assert_eq!(app.on_window_close_request(), CloseRequest::Quit);
        assert!(app.quitting);

        // Un installateur tourne : confirmation, la modale en cours est empilée.
        let (mut app, _rx) = demo_app();
        app.modal = Some(running_installer());
        assert_eq!(app.quit_blockers(), (0, 1));
        assert!(app.request_quit());
        assert!(app.pending_quit);
        assert!(!app.quitting);
        assert!(app.window_show_requested);
        match &app.modal {
            Some(Modal::Confirm(confirm)) => {
                assert!(matches!(confirm.action, ConfirmAction::Quit));
                assert!(confirm.danger);
            }
            _ => panic!("confirmation de sortie attendue"),
        }
        assert!(
            matches!(app.return_modal.as_deref(), Some(Modal::Installer(state)) if state.running)
        );

        // Fermer la confirmation (Échap) : l'installateur revient, on reste.
        app.dismiss_modal();
        assert!(!app.pending_quit);
        assert!(!app.quitting);
        assert!(matches!(app.modal, Some(Modal::Installer(_))));
        assert!(app.return_modal.is_none());

        // Confirmation acceptée : sortie.
        assert!(app.request_quit());
        app.confirm_action();
        assert!(app.quitting);
        assert!(!app.pending_quit);
        assert!(app.modal.is_none());

        // Partie en cours : la croix demande confirmation.
        let (mut app, _rx) = demo_app();
        app.running.insert(
            "hollow-knight".to_string(),
            RunningInfo {
                started_ts: 0,
                secs: 0,
                stopping: false,
                handle: None,
                steam_app_id: None,
                name: "Hollow Knight".to_string(),
            },
        );
        assert_eq!(app.quit_blockers(), (1, 0));
        assert_eq!(app.on_window_close_request(), CloseRequest::ConfirmQuit);
        assert!(app.pending_quit);
        assert!(!app.quitting);
        app.confirm_action();
        assert!(app.quitting);

        // Partie + installateur : les deux sont comptés.
        let (mut app, _rx) = demo_app();
        app.modal = Some(running_installer());
        app.running.insert(
            "hollow-knight".to_string(),
            RunningInfo {
                started_ts: 0,
                secs: 0,
                stopping: false,
                handle: None,
                steam_app_id: None,
                name: "Hollow Knight".to_string(),
            },
        );
        assert_eq!(app.quit_blockers(), (1, 1));
        app.show_quit_confirm(1, 1);
        let body = match &app.modal {
            Some(Modal::Confirm(confirm)) => confirm.body.clone(),
            _ => panic!("confirmation attendue"),
        };
        assert!(body.contains('1'));
        assert!(app.modal.is_some());
    }

    #[test]
    fn icone_notification_actions_et_masquage() {
        // Icône active : la croix masque la fenêtre sans quitter ni demander.
        let (mut app, _rx) = demo_app();
        assert_eq!(app.close_request(true), CloseRequest::HideToTray);
        assert!(!app.quitting);
        assert!(!app.pending_quit);
        assert!(app.modal.is_none());

        // Un installateur tournant n'empêche pas de masquer dans l'icône.
        app.modal = Some(running_installer());
        assert_eq!(app.close_request(true), CloseRequest::HideToTray);

        // Sans icône prête, l'installateur bloque : confirmation.
        app.modal = Some(running_installer());
        assert_eq!(app.close_request(false), CloseRequest::ConfirmQuit);
        assert!(app.pending_quit);

        // En démo, l'icône n'est jamais demandée ni créée.
        let (mut app, _rx) = demo_app();
        assert!(!app.tray_desired());
        app.start_tray(true);
        assert!(app.tray.is_none());
        assert!(!app.tray_ready());

        // Menu de l'icône : ouvrir affiche la fenêtre.
        app.handle_tray_action(TrayAction::OpenWindow);
        assert!(app.window_show_requested);
        assert!(!app.window_toggle_requested);
        app.window_show_requested = false;

        // Jeu récent : affiche la fenêtre et lance le jeu (simulé en démo).
        app.handle_tray_action(TrayAction::LaunchRecent("hollow-knight".to_string()));
        assert!(app.window_show_requested);
        assert!(!app.toasts.is_empty());
        app.window_show_requested = false;

        // Clic sur l'icône : bascule si l'icône est prête et visible.
        app.tray_visible = true;
        app.toggle_window_from_tray(true);
        assert!(app.window_toggle_requested);
        assert!(!app.window_show_requested);
        app.window_toggle_requested = false;
        app.toggle_window_from_tray(false);
        assert!(app.window_show_requested);
        assert!(!app.window_toggle_requested);
        app.window_show_requested = false;
        app.tray_visible = false;
        app.toggle_window_from_tray(true);
        assert!(app.window_show_requested);
        assert!(!app.window_toggle_requested);

        // Quitter depuis l'icône : direct sans blocage.
        app.handle_tray_action(TrayAction::QuitRequest);
        assert!(app.quitting);
        assert!(!app.pending_quit);

        // Avec un blocage : confirmation au lieu de quitter.
        let (mut app, _rx) = demo_app();
        app.modal = Some(running_installer());
        app.handle_tray_action(TrayAction::QuitRequest);
        assert!(!app.quitting);
        assert!(app.pending_quit);
        assert!(matches!(app.modal, Some(Modal::Confirm(_))));
        assert!(app.window_show_requested);
    }

    #[test]
    fn mangohud_formulaire_presets_et_apercu() {
        let defaults = quark::config::MangoHudOptions::default();
        let mut form = MangoHudForm::from_options(&defaults);
        assert_eq!(form.to_options(), defaults);
        assert_eq!(form.config_preview(), defaults.config());

        form.apply_preset(MangoPreset::Minimal);
        let minimal = form.to_options();
        assert!(
            minimal.fps
                && minimal.gpu_stats
                && minimal.cpu_stats
                && minimal.gpu_temp
                && minimal.cpu_temp
        );
        assert!(!minimal.frame_time && !minimal.ram && !minimal.wine);
        let preview = form.config_preview().unwrap();
        assert!(
            preview.contains("fps")
                && preview.contains("gpu_stats")
                && preview.contains("position=top-left")
        );

        form.apply_preset(MangoPreset::Detailed);
        let detailed = form.to_options();
        assert!(detailed.frame_time && detailed.vulkan_driver && detailed.ram && !detailed.wine);

        form.apply_preset(MangoPreset::Performance);
        let performance = form.to_options();
        assert!(
            performance.fps
                && performance.frame_time
                && performance.gpu_load
                && performance.engine
                && performance.refresh_rate
        );
        assert!(
            !performance.gpu_temp
                && !performance.cpu_temp
                && !performance.battery
                && !performance.network
                && !performance.wine
        );

        // Bornes et validation à l'enregistrement, comme le cœur.
        let mut custom = MangoHudForm::from_options(&defaults);
        custom.font_size = "500".to_string();
        custom.background_alpha = "150".to_string();
        custom.fps_limit = "9999".to_string();
        custom.fps_color = "#00ff00".to_string();
        custom.toggle_key = "F11".to_string();
        let options = custom.to_options();
        assert_eq!(options.font_size, 72);
        assert_eq!(options.background_alpha, 100);
        assert_eq!(options.fps_limit, 1000);
        let preview = custom.config_preview().unwrap();
        assert!(
            preview.contains("font_size=72")
                && preview.contains("background_alpha=1.00")
                && preview.contains("fps_limit=1000")
                && preview.contains("fps_color=#00ff00")
                && preview.contains("toggle_hud=F11")
        );
    }

    #[test]
    fn mode_deck_activation_console_et_sortie() {
        let (mut app, _rx) = demo_app();
        app.library.settings.deck_mode = quark::config::DeckMode::Off;
        app.library.settings.console_mode = false;
        app.deck_status = crate::gamepad::DeckStatus::default();
        app.apply_deck_mode();
        assert!(!app.deck_active);

        // Mode Auto avec manette détectée : activé et plein écran.
        app.library.settings.deck_mode = quark::config::DeckMode::Auto;
        app.deck_status.gamepad = true;
        app.apply_deck_mode();
        assert!(app.deck_active);
        assert!(app.deck_fullscreen);

        // Sortie explicite : désactivé, puis bloqué jusqu'à un changement de
        // réglage même si le statut reste favorable.
        app.run_deck_menu_action("exit");
        assert!(!app.deck_active);
        assert!(app.deck_exited);
        app.on_deck_status(crate::gamepad::DeckStatus {
            gamepad: true,
            ..Default::default()
        });
        assert!(!app.deck_active);

        // Mode console : réactive et bascule sur l'accueil console (la bascule
        // de vue est faite par le réglage, comme dans Tauri).
        app.library.settings.console_mode = true;
        app.view = View::BigPicture;
        app.deck_exited = false;
        app.apply_deck_mode();
        assert!(app.deck_active);
        assert!(app.deck_console);
        assert_eq!(app.view, View::BigPicture);

        // Retour en mode normal : désactivé.
        app.library.settings.console_mode = false;
        app.library.settings.deck_mode = quark::config::DeckMode::Off;
        app.apply_deck_mode();
        assert!(!app.deck_active);
    }

    #[test]
    fn accueil_console_choisit_heros_et_recents() {
        let (app, _rx) = demo_app();
        let hero = app.bp_hero().cloned().expect("un jeu en démo");
        let recent = app.bp_recent(Some(&hero.id));
        assert!(recent.len() <= 8);
        assert!(recent.iter().all(|game| game.id != hero.id));
        // Le héros est le jeu le plus récemment joué (ou ajouté).
        for game in &recent {
            assert!(
                (game.last_played.unwrap_or(0), game.added_at)
                    <= (hero.last_played.unwrap_or(0), hero.added_at)
            );
        }
        // Sans héros, les récents ne dépendent que du tri.
        assert!(app.bp_recent(None).len() <= 8);
        assert_eq!(app.bp_hero().map(|game| game.id.clone()), Some(hero.id));
    }

    #[test]
    fn clavier_a_l_ecran_modifie_le_champ() {
        let (mut app, _rx) = demo_app();
        let theme = app.theme();
        let mut ui = crate::ui::Ui::new(theme.clone(), 800, 600, None);
        ui.begin_frame(800, 600, theme);
        let rect = crate::gfx::Rect::new(20.0, 20.0, 200.0, 36.0);
        let mut value = String::from("Ab");
        let _ = ui.field("palette.query", rect, &mut value, "");
        app.deck_osk = Some(crate::app_deck::OskState {
            field: "palette.query".to_string(),
            value: "Ab".to_string(),
        });
        app.osk_key_clicked(&mut ui, "osk.c");
        assert_eq!(app.deck_osk.as_ref().unwrap().value, "Abc");
        app.osk_key_clicked(&mut ui, "osk.space");
        assert_eq!(app.deck_osk.as_ref().unwrap().value, "Abc ");
        app.osk_key_clicked(&mut ui, "osk.back");
        assert_eq!(app.deck_osk.as_ref().unwrap().value, "Abc");
        app.osk_key_clicked(&mut ui, "osk.clear");
        assert_eq!(app.deck_osk.as_ref().unwrap().value, "");
        app.osk_key_clicked(&mut ui, "osk.done");
        assert!(app.deck_osk.is_none());
        assert_eq!(app.deck_focus.as_deref(), Some("palette.query"));
        ui.end_frame();
    }

    #[test]
    fn edition_enregistre_mangohud_et_overrides_dll() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal(&game_id);
        if let Some(Modal::Edit(form)) = app.modal.as_mut() {
            form.mangohud = true;
            form.mangohud_options.apply_preset(MangoPreset::Minimal);
            form.mangohud_options.fps_limit = "120".to_string();
            form.dll_overrides = vec![
                quark::config::DllOverride {
                    name: "winmm".to_string(),
                    native: true,
                    builtin: false,
                },
                quark::config::DllOverride {
                    name: "d3d11".to_string(),
                    native: false,
                    builtin: true,
                },
            ];
        } else {
            panic!("modale d'édition attendue");
        }
        app.submit_edit();
        let game = app.library.get(&game_id).unwrap();
        assert!(game.launch.mangohud);
        assert!(game.launch.mangohud_options.fps);
        assert_eq!(game.launch.mangohud_options.fps_limit, 120);
        assert!(!game.launch.mangohud_options.ram);
        let overrides = quark::config::dll_overrides_from_env(&game.env);
        assert_eq!(
            quark::config::dll_overrides_value(&overrides),
            "winmm=n;d3d11=b"
        );
        assert!(app.modal.is_none());
    }

    #[test]
    fn recherche_de_metadonnees_dans_la_modale_d_edition() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal(&game_id);
        if let Some(Modal::Edit(form)) = app.modal.as_mut() {
            form.name = "Hollow Knight".to_string();
            form.meta.kind = Some(MetadataSearchKind::Steam);
            form.meta.query = "Hollow Knight".to_string();
            form.meta.loading = true;
        }
        app.on_metadata_event(MetadataEvent::SteamSearch {
            query: "Hollow Knight".to_string(),
            result: Ok(vec![crate::extra_metadata::SteamHitItem {
                app_id: 367520,
                name: "Hollow Knight".to_string(),
                image: None,
            }]),
        });
        if let Some(Modal::Edit(form)) = app.modal.as_ref() {
            assert!(!form.meta.loading);
            let hits = form.meta.steam.as_ref().unwrap().as_ref().unwrap();
            assert_eq!(hits[0].app_id, 367520);
        } else {
            panic!("modale d'édition attendue");
        }
        app.edit_meta_pick_steam(367520);
        if let Some(Modal::Edit(form)) = app.modal.as_ref() {
            assert_eq!(form.steam_app_id, "367520");
            assert!(form.meta.kind.is_none());
            assert!(form.meta.steam.is_none());
        } else {
            panic!("modale d'édition attendue");
        }

        // Résolution IGDB : Tauri persiste l'IGDB ID tout de suite et met à
        // jour le champ IGDB du formulaire, sans toucher au champ Steam.
        let before = app.library.get(&game_id).unwrap().clone();
        if let Some(Modal::Edit(form)) = app.modal.as_mut() {
            form.meta.igdb_busy = true;
        }
        let mut fetched = before.clone();
        fetched.igdb_id = Some(1942);
        fetched.steam_app_id = Some(999);
        app.on_metadata_event(MetadataEvent::GameUpdated {
            game_id: game_id.clone(),
            result: Ok(crate::extra_metadata::GameDelta {
                original: Some(before.clone()),
                fetched,
                mode: crate::extra_metadata::MergeMode::IdsOnly,
                warnings: Vec::new(),
            }),
        });
        if let Some(Modal::Edit(form)) = app.modal.as_ref() {
            assert!(!form.meta.igdb_busy);
            assert_eq!(form.igdb_id, "1942");
            // L'AppID déjà choisi dans le formulaire n'est pas écrasé.
            assert_eq!(form.steam_app_id, "367520");
        } else {
            panic!("modale d'édition attendue");
        }
        let after = app.library.get(&game_id).unwrap();
        assert_eq!(after.igdb_id, Some(1942));
        // L'AppID Steam de la fiche n'est rempli que s'il manquait.
        if before.steam_app_id.is_none() {
            assert_eq!(after.steam_app_id, Some(999));
        } else {
            assert_eq!(after.steam_app_id, before.steam_app_id);
        }
    }
}
