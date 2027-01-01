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
use crate::theme::{self, Theme};
use crate::tray::{TrayAction, TrayService};
use crate::ui::Key;
use crate::views::theme_editor::ThemeEditorState;
use quark::config::{
    self, AssetKind, DetailTab, Game, GameStatus, GroupBy, HomeSort, Library, LibrarySort,
    ProtonMode, UiLanguage,
};
use quark::crash::{self, CrashHistory, Diagnosis, FixAction, FixProposal};
use quark::diagnostics::DoctorReport;
use quark::download_queue::DownloadQueue;
use quark::ludusavi::BackupEntry;
use quark::maintenance::Check;
use quark::news::NewsItem;
use quark::profile::ImportCategories;
use quark::proton;
use quark::proton_manager::{ChannelStatus, InstallProgress};
use quark::providers::{
    self, covers, credentials, epic_bridge, gog,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
    tools as provider_tools,
};
use quark::steam_store::{StoreItem, StoreSnapshot};
use quark::storage::StorageReport;
use quark::{recomp, session, steamlib, sysdeps, update, winetricks};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
    Crash,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 11] = [
        SettingsTab::General,
        SettingsTab::Defaults,
        SettingsTab::InGame,
        SettingsTab::Artwork,
        SettingsTab::Saves,
        SettingsTab::Stores,
        SettingsTab::Extensions,
        SettingsTab::Stats,
        SettingsTab::Disk,
        SettingsTab::Crash,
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
            SettingsTab::Crash => "settings.tab.crash",
            SettingsTab::About => "settings.tab.about",
        })
    }
}

/// Délais des tâches de démarrage, comme l'ancienne interface Tauri.
pub const STARTUP_IDS_DELAY: Duration = Duration::from_millis(2500);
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

/// Filtres combinables de la bibliothèque (état de session, comme Tauri).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibFilters {
    /// `None` = tous les statuts ; `Some(GameStatus::None)` = jeux sans statut.
    pub status: Option<GameStatus>,
    /// Genre exact, ou chaîne vide pour tous.
    pub genre: String,
    /// Tag exact, ou chaîne vide pour tous.
    pub tag: String,
    /// Favoris uniquement.
    pub fav: bool,
}

impl LibFilters {
    pub fn is_active(&self) -> bool {
        self.status.is_some() || !self.genre.is_empty() || !self.tag.is_empty() || self.fav
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn matches(&self, game: &Game) -> bool {
        self.status.is_none_or(|status| game.status == status)
            && (self.genre.is_empty() || game.genres.iter().any(|genre| genre == &self.genre))
            && (self.tag.is_empty() || game.tags.iter().any(|tag| tag == &self.tag))
            && (!self.fav || game.favorite)
    }
}

/// Ordre des statuts dans les groupes et les menus, comme `ST_ORDER` Tauri.
pub const ST_ORDER: [GameStatus; 5] = [
    GameStatus::Playing,
    GameStatus::Backlog,
    GameStatus::Finished,
    GameStatus::Dropped,
    GameStatus::None,
];

/// Clé technique d'un statut (valeur snake_case de la configuration Tauri).
pub fn status_key(status: GameStatus) -> &'static str {
    match status {
        GameStatus::Playing => "playing",
        GameStatus::Backlog => "backlog",
        GameStatus::Finished => "finished",
        GameStatus::Dropped => "dropped",
        GameStatus::None => "none",
    }
}

pub fn status_from_key(key: &str) -> Option<GameStatus> {
    match key {
        "playing" => Some(GameStatus::Playing),
        "backlog" => Some(GameStatus::Backlog),
        "finished" => Some(GameStatus::Finished),
        "dropped" => Some(GameStatus::Dropped),
        "none" => Some(GameStatus::None),
        _ => None,
    }
}

pub fn status_label(status: GameStatus) -> String {
    tr(match status {
        GameStatus::Playing => "status.playing",
        GameStatus::Backlog => "status.backlog",
        GameStatus::Finished => "status.finished",
        GameStatus::Dropped => "status.dropped",
        GameStatus::None => "status.none",
    })
    .to_string()
}

/// Ordre des tris dans le sélecteur, comme Tauri (`PICK_DEFS`).
pub const LIB_SORT_ORDER: [LibrarySort; 5] = [
    LibrarySort::Recent,
    LibrarySort::Name,
    LibrarySort::Playtime,
    LibrarySort::Added,
    LibrarySort::Favorites,
];

pub fn lib_sort_label(sort: LibrarySort) -> &'static str {
    tr(match sort {
        LibrarySort::Recent => "sort.recent",
        LibrarySort::Name => "sort.name",
        LibrarySort::Playtime => "sort.playtime",
        LibrarySort::Added => "sort.added",
        LibrarySort::Favorites => "detail.favorite",
    })
}

/// Libellé du sélecteur de regroupement : « Statut · Grouper », etc.
pub fn lib_group_label(group: GroupBy) -> String {
    let label = match group {
        GroupBy::Status => tr("status.label"),
        GroupBy::Store => tr("overview.source"),
        GroupBy::Genre => tr("overview.genres"),
        GroupBy::Year => tr("overview.released"),
        GroupBy::None => "—",
    };
    format!("{} · {}", label, tr("x.groupBy"))
}

/// Petit hacheur FNV-1a pour les signatures de cache de rendu.
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= *byte as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn u8(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    fn str(&mut self, value: &str) {
        self.u64(value.len() as u64);
        self.bytes(value.as_bytes());
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Normalisation de recherche commune, identique à `norm()` Tauri :
/// décomposition NFD, retrait des diacritiques U+0300..U+036F, minuscules.
/// « Pokémon » et « pokemon » donnent la même clé ; « œ » reste « œ ».
pub fn normalize_search(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    normalize_search_into(text, &mut out);
    out
}

/// Normalise dans `out` (vidé d'abord) en réutilisant sa capacité.
fn normalize_search_into(text: &str, out: &mut String) {
    out.clear();
    push_normalized_search(text, out);
}

/// Ajoute le texte normalisé à `out` sans le vider. Chemin rapide ASCII :
/// NFD est l'identité sur l'ASCII, seule la casse change.
fn push_normalized_search(text: &str, out: &mut String) {
    if text.is_ascii() {
        if text.bytes().any(|byte| byte.is_ascii_uppercase()) {
            out.extend(text.bytes().map(|byte| byte.to_ascii_lowercase() as char));
        } else {
            out.push_str(text);
        }
        return;
    }
    use unicode_normalization::UnicodeNormalization;
    out.extend(
        text.nfd()
            .filter(|ch| !('\u{0300}'..='\u{036F}').contains(ch))
            .flat_map(char::to_lowercase),
    );
}

/// Comparaison alphabétique insensible à la casse et aux accents, comme
/// `localeCompare(locale())` : clé NFD normalisée, puis départage stable sur
/// la casse et la forme d'origine.
pub fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    normalize_search(a)
        .cmp(&normalize_search(b))
        .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        .then_with(|| a.cmp(b))
}

/// Libellé de source localisé, comme `srcLabel` Tauri.
pub fn source_label(game: &Game) -> String {
    let raw = game
        .active_installation()
        .map(|installation| installation.source_label())
        .unwrap_or("Locale");
    match raw {
        "Locale" | "Local" => tr("source.local").to_string(),
        "Plusieurs" | "Multiple" => tr("source.multiple").to_string(),
        other => other.to_string(),
    }
}

/// Entrée de la liste de la bibliothèque : en-tête de groupe ou ligne de jeu.
#[derive(Clone, Debug, PartialEq)]
pub enum LibEntry {
    Group {
        key: String,
        label: String,
        count: usize,
        color: Option<(u8, u8, u8)>,
        dot: bool,
        collapsed: bool,
    },
    Row {
        game_id: String,
    },
}

/// Sélecteur du pied de la barre latérale actuellement ouvert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibPicker {
    Sort,
    Group,
}

/// Menu contextuel ouvert (clic droit sur une ligne ou une vignette).
#[derive(Clone, Debug, PartialEq)]
pub struct CtxMenu {
    pub game_id: String,
    pub x: f32,
    pub y: f32,
    pub sub_open: bool,
    /// Menu réduit du logo (clic droit sur le logo : redimensionner seulement).
    pub logo_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CtxAction {
    Play,
    Settings,
    Customize,
    Log,
    OpenFolder,
    ToggleFavorite,
    Status(GameStatus),
    Remove,
    UninstallProvider(ProviderGameKey),
    RemoveMarked,
    LogoScale,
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

// Réglages d'un jeu et modale « Personnaliser » : l'état et les actions
// vivent dans `app_settings.rs`, ré-exportés ici pour les vues et les tests.
pub use crate::app_settings::{
    CustomizeForm, CustomizeTab, EditGameForm, GameSettingsTab, MANGO_FLAG_KEYS,
    MANGO_TOGGLE_COUNT, MangoPreset, ProtonEdit,
};

pub use crate::native_dialog::{PickPurpose, PickTarget};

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
    /// Première entrée affichée : la molette déplace la liste d'un gros dossier.
    pub scroll: usize,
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
    RemoveGames(Vec<String>),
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
    StorageMove {
        game_id: String,
        destination: PathBuf,
    },
    StorageUninstall {
        game_id: String,
    },
    StorageArchive {
        game_id: String,
    },
    StorageRestore {
        archive_id: String,
    },
    StorageBtrfs {
        game_id: String,
        path: PathBuf,
        estimated_saved: u64,
    },
    CrashFix {
        game_id: String,
        crash_id: String,
        proposal: FixProposal,
    },
    CrashUndo {
        game_id: String,
        fix_id: String,
    },
    DeleteShot {
        game_id: String,
        path: PathBuf,
    },
    DeleteTheme(String),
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

/// Modale d'export d'un thème personnalisé vers un fichier JSON.
pub struct ThemeExportState {
    /// Identifiant du thème à retrouver dans les réglages au moment d'écrire.
    pub theme_id: String,
    /// Nom de fichier proposé quand un dossier est choisi.
    pub filename: String,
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
    Customize(Box<CustomizeForm>),
    Confirm(ConfirmState),
    BatchStatus(Vec<String>),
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
    LogoResize(LogoResizeState),
    /// File des transferts de boutiques en modale (menu Deck et Big Picture).
    Transfers(TransfersModalState),
    /// Gestion des profils de lancement nommés.
    LaunchProfiles(Box<LaunchProfilesState>),
    /// Crash Doctor après un arrêt anormal (ou ouvert depuis le journal).
    CrashDoctor,
    /// Éditeur visuel d'un thème personnalisé (création ou modification).
    ThemeEditor(Box<ThemeEditorState>),
    /// Export d'un thème personnalisé vers un fichier JSON.
    ThemeExport(ThemeExportState),
}

/// État partagé du Crash Doctor : onglet des réglages et modale.
#[derive(Default)]
pub struct CrashDoctorState {
    pub game_id: Option<String>,
    pub selected_crash: Option<String>,
    pub known_games: Vec<(String, String)>,
    pub history: CrashHistory,
    pub diagnosis: Option<Diagnosis>,
    pub proposals: Vec<FixProposal>,
    /// Correctif en cours d'application ou d'annulation (identifiant).
    pub busy: Option<String>,
    pub error: Option<String>,
    pub scroll: f32,
    /// Vrai une fois la liste des jeux avec plantages chargée depuis le disque.
    pub refreshed: bool,
}

/// Rails de l'accueil précalculés (voir `App::home_rails_rc`).
pub struct HomeRails {
    pub hero_ids: Vec<String>,
    pub recent: Vec<String>,
    pub favorites: Vec<String>,
    pub backlog: Vec<String>,
}

/// Nature du job qui modifie le préfixe d'un jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixJobKind {
    /// Correctif Crash Doctor en cours d'application.
    CrashFix,
    /// Annulation d'un correctif Crash Doctor.
    CrashUndo,
    /// Winetricks lancé manuellement depuis le gestionnaire Proton.
    Winetricks,
}

/// Job en cours sur le préfixe d'un jeu. Le verrou vit dans `App::prefix_jobs`,
/// indexé par identifiant de jeu : il ne dépend ni de la fiche ouverte, ni de
/// l'onglet affiché, et n'est libéré que par l'événement de fin portant son
/// jeton.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixJob {
    /// Jeton unique de l'exécution, recopié dans l'événement de fin.
    pub token: u64,
    pub kind: PrefixJobKind,
    /// Libellé affiché dans la modale Crash Doctor (correctif ou annulation).
    pub label: String,
}

/// Modale « Redimensionner le logo » (50 à 200 %, aperçu en direct).
pub struct LogoResizeState {
    pub game_id: String,
    pub value: f32,
}

/// État de la modale des transferts (défilement de la file).
#[derive(Default)]
pub struct TransfersModalState {
    pub scroll: f32,
}

/// État de la modale des profils de lancement : profil en cours d'édition,
/// profil sélectionné, jeu cible et confirmation de suppression.
#[derive(Default)]
pub struct LaunchProfilesState {
    pub selected: Option<String>,
    pub editing: Option<quark::config::LaunchProfile>,
    pub is_new: bool,
    pub apply_game_id: String,
    pub error: Option<String>,
    pub confirm_delete: Option<String>,
    pub scroll: f32,
    pub list_scroll: f32,
    /// Valeurs numériques gamescope en cours de saisie (champs texte).
    pub gamescope_width: String,
    pub gamescope_height: String,
    pub gamescope_fps: String,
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
    /// Première ligne affichée dans la liste défilante (molette).
    pub scroll: usize,
    pub focus_pending: bool,
}

#[derive(Clone, Debug)]
pub enum PaletteAction {
    Navigate(View),
    OpenSettings(SettingsTab),
    OpenGame { id: String },
    ProviderGame { title: String },
    AddGame,
    WebSearch { query: String },
}

/// Icône affichée devant un résultat de la palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteIcon {
    Game,
    Provider,
    Settings,
    Add,
    Transfers,
    Home,
    Library,
    Web,
}

pub struct PaletteItem {
    pub label: String,
    pub hint: String,
    pub action: PaletteAction,
    pub icon: PaletteIcon,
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

/// Échantillon de progression d'un transfert de boutique.
#[derive(Clone)]
pub struct ProviderRate {
    pub at: std::time::Instant,
    pub written: Option<u64>,
    pub speed: Option<String>,
    pub eta: Option<String>,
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

/// Travail confié au fil d'écriture de la configuration : l'instantané de la
/// bibliothèque et, pour les appels synchrones, un accusé de réception.
struct SaveJob {
    library: Library,
    done: Option<std::sync::mpsc::Sender<Result<(), String>>>,
}

/// Clé et résultat du cache de thème : CSS, thème actif, thème personnalisé
/// actif et thème résolu.
type ThemeCacheEntry = (
    String,
    String,
    Option<quark::config::CustomTheme>,
    Arc<Theme>,
);

pub struct App {
    pub demo: bool,
    pub library: Library,
    pub jobs: Jobs,
    pub view: View,
    pub previous_view: View,
    pub hero_last: Instant,
    pub detail: Option<DetailState>,
    /// Vrai après une fermeture explicite de la fiche en bibliothèque :
    /// la sélection automatique attend une nouvelle navigation.
    pub library_selection_dismissed: bool,
    /// Lecteur vidéo intégré de l'onglet Médias (une vidéo à la fois).
    pub media_player: crate::media::Player,
    pub modal: Option<Modal>,
    pub return_modal: Option<Box<Modal>>,
    pub palette: Option<PaletteState>,
    pub toasts: Vec<Toast>,
    next_toast_id: u64,
    pub dirty: bool,
    dirty_since: Option<Instant>,
    save_failed: bool,
    /// Fil d'écriture de la configuration (créé à la première sauvegarde
    /// asynchrone). Les écritures sont sérialisées dans l'ordre d'envoi.
    save_tx: Option<std::sync::mpsc::Sender<SaveJob>>,
    // Caches de rendu : recalculés uniquement quand les données changent.
    theme_cache: RefCell<Option<ThemeCacheEntry>>,
    filtered_cache: RefCell<Option<(u64, Vec<usize>)>>,
    home_sorted_cache: RefCell<Option<(u64, Vec<usize>)>>,
    mygames_cache: RefCell<Option<(u64, Vec<usize>)>>,
    /// Liste groupée de la bibliothèque, recalculée seulement quand la
    /// révision de la bibliothèque, les filtres ou les groupes repliés changent.
    library_entries_cache: RefCell<Option<(u64, std::rc::Rc<Vec<LibEntry>>)>>,
    /// Rails de l'accueil (bannière, continuer, favoris, à jouer) mémorisés par
    /// révision : la vue ne refiltre plus les fiches à chaque image.
    home_rails_cache: RefCell<Option<(u64, std::rc::Rc<HomeRails>)>>,

    // Accueil
    pub hero_index: usize,
    pub scroll_home: f32,
    /// Décalage horizontal de chaque carrousel de jaquettes de l'accueil.
    pub home_rail_scroll: [f32; 4],
    /// Pool mélangé du rail « Découvrir » (clés de jeux de boutique, session).
    pub home_discover: Option<Vec<ProviderGameKey>>,
    /// Jeux résolus du rail « Découvrir » (cache court, voir `discover_games`).
    home_discover_items: Option<(Instant, Vec<ProviderGame>)>,

    // Bibliothèque
    pub lib_query: String,
    /// Texte effectivement appliqué au filtrage (debounce de 90 ms).
    pub lib_query_applied: String,
    pub lib_query_due: Option<Instant>,
    pub lib_filters: LibFilters,
    pub lib_focus_pending: bool,
    pub lib_filter_open: bool,
    pub lib_picker: Option<LibPicker>,
    /// Sélecteur ouvert par un appui encore maintenu (glisser-relâcher Tauri).
    pub lib_picker_held: bool,
    /// Option surlignée dans le sélecteur ouvert (appui, glisser ou clavier).
    pub lib_picker_hot: Option<usize>,
    /// Le pointeur a dépassé 6 px depuis l'appui qui a ouvert le sélecteur.
    pub lib_picker_moved: bool,
    /// Position de l'appui qui a ouvert le sélecteur.
    pub lib_picker_press: (f32, f32),
    /// Groupes repliés (clés de groupe, session seulement).
    pub lib_collapsed: HashSet<String>,
    /// Jeux marqués pour la sélection multiple (session seulement).
    pub lib_marked: HashSet<String>,
    /// Ancre de la sélection par plage (Maj+clic).
    pub lib_select_anchor: Option<String>,
    pub ctx_menu: Option<CtxMenu>,
    /// Overlays ouverts au début de la frame (ctx, palette, modale) : une
    /// seule touche Échap ne doit fermer qu'un seul niveau.
    pub frame_overlay_before: (bool, bool, bool),
    /// Zones dont le tween de scroll doit être annulé à la prochaine frame
    /// (resets applicatifs faits hors de la vue : recherche, tri, onglets…).
    pub pending_scroll_cancels: Vec<&'static str>,
    /// Dernier clic (double-clic < 360 ms sur une ligne ou une vignette).
    pub last_click: Option<(String, Instant)>,
    /// Dernière zone visible de la liste (pour amener la sélection à l'écran).
    pub lib_list_viewport: f32,
    pub scroll_library: f32,
    pub scroll_detail: f32,
    /// Défilement propre à la carte APERÇU de la fiche.
    pub scroll_detail_aside: f32,
    pub scroll_edit_modal: f32,
    /// Hauteur mesurée du contenu de la modale d'édition (dernière image).
    pub scroll_edit_content: f32,

    // Boutique
    pub store: Option<StoreSnapshot>,
    /// Incrémenté à chaque nouvel instantané de la boutique.
    pub store_rev: u64,
    /// Incrémenté à chaque modification de la bibliothèque (nom, favori,
    /// import, suppression…) pour invalider les dérivés de la boutique.
    pub library_rev: u64,
    /// Catalogue dérivé (à la une, offres, tendances, recommandations,
    /// sections) mis en cache entre deux actualisations.
    pub store_catalog_cache: Option<crate::views::store::StoreCatalogCache>,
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
    pub scroll_mygames: f32,
    pub sync_pending: usize,
    pub sync_errors: Vec<String>,
    pub syncing: bool,
    /// Bandeau global « Hors ligne » : passe à vrai après une erreur réseau.
    pub offline: bool,
    /// Défilement horizontal des rails de la Boutique.
    pub store_trends_scroll: f32,
    pub store_deals_scroll: f32,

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
    pub storage: Option<StorageReport>,
    pub storage_error: Option<String>,
    pub storage_loading: bool,
    /// Action de stockage en cours (`move:…`, `estimate:…`, etc.).
    pub storage_busy: Option<String>,
    /// Génération du scan de stockage demandé : les rapports d'une demande
    /// plus ancienne sont ignorés.
    pub storage_scan_gen: u64,
    /// Un rescan a été demandé pendant qu'un scan tournait : il est rejoué
    /// une fois à la fin du scan courant.
    pub storage_rescan_queued: bool,
    /// Incrémentée à chaque rapport de stockage accepté : la mise en page
    /// (hauteurs, boutons) est recalculée une fois par révision.
    pub storage_revision: u64,
    /// Mise en page en cache de la liste des jeux de la vue stockage.
    pub storage_layout: Option<crate::views::storage::StorageLayoutCache>,
    /// Crash Doctor : générations des chargements hors fil UI.
    pub crash_known_gen: u64,
    pub crash_known_loading: bool,
    pub crash_load_seq: u64,
    pub crash_analyze_seq: u64,
    /// Vrai pendant le chargement de l'historique d'un jeu.
    pub crash_loading: bool,
    /// Vrai pendant l'analyse d'un journal de session.
    pub crash_analyzing: bool,
    pub crash_state: CrashDoctorState,
    /// Jobs qui modifient le préfixe d'un jeu, indexés par identifiant de jeu.
    prefix_jobs: HashMap<String, PrefixJob>,
    next_prefix_job: u64,

    // Sessions
    pub running: HashMap<String, RunningInfo>,
    pub launching: HashSet<String>,

    // Réglages temporaires
    pub lib_runtimes: Vec<proton::ProtonRuntime>,
    /// Détection disque des runtimes Proton déjà faite (ou lancée).
    pub runtimes_loaded: bool,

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
    /// Raccourci global disponible (X11 seulement ; Wayland ne le permet pas).
    pub global_shortcut_supported: bool,
    /// Échelle physique de la fenêtre (pixels physiques / pixels logiques),
    /// pour choisir le palier HLS sur la largeur réelle.
    pub window_scale: f32,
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
    /// Dernier relevé d'octets par transfert, pour calculer vitesse et ETA
    /// quand la boutique ne les publie pas (itch.io).
    pub provider_rates: HashMap<String, ProviderRate>,
    pub provider_updates: HashMap<String, extra_providers::ProviderUpdate>,
    pub provider_active: String,
    /// File persistante des installations de boutiques.
    pub provider_queue: DownloadQueue,
    /// Démarrage différé de la file (reprise après redémarrage).
    pub provider_pump_at: Option<Instant>,
    pub queue_save_failed: bool,
    pub provider_covers_asked: HashSet<String>,
    /// Dernier ordre de la vue My games entièrement passé en revue pour les
    /// couvertures : évite de refaire ces recherches à chaque image.
    pub provider_covers_scanned: Vec<usize>,
    pub provider_covers_busy: bool,
    pub provider_updates_checked: bool,
    /// Chargement initial / actualisation de la bibliothèque de boutiques.
    pub provider_loading: bool,
    pub provider_loaded: bool,
    /// Erreur bloquante quand aucune donnée n'a pu être chargée.
    pub provider_error: Option<String>,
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
    /// Incrémenté à chaque nouveau catalogue RecompLauncher.
    pub recomp_rev: u64,
    /// Indices filtrés du catalogue Recomp (aucune copie des fiches).
    pub recomp_filter_cache: Option<crate::views::store::RecompFilterCache>,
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
            library_selection_dismissed: false,
            media_player: crate::media::Player::new(),
            modal: None,
            return_modal: None,
            palette: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            dirty: false,
            dirty_since: None,
            save_failed: false,
            save_tx: None,
            theme_cache: RefCell::new(None),
            filtered_cache: RefCell::new(None),
            home_sorted_cache: RefCell::new(None),
            mygames_cache: RefCell::new(None),
            library_entries_cache: RefCell::new(None),
            home_rails_cache: RefCell::new(None),
            hero_index: 0,
            hero_last: Instant::now(),
            scroll_home,
            home_rail_scroll: [0.0; 4],
            home_discover: None,
            home_discover_items: None,
            lib_query: String::new(),
            lib_query_applied: String::new(),
            lib_query_due: None,
            lib_filters: LibFilters::default(),
            lib_focus_pending: false,
            lib_filter_open: false,
            lib_picker: None,
            lib_picker_held: false,
            lib_picker_hot: None,
            lib_picker_moved: false,
            lib_picker_press: (0.0, 0.0),
            lib_collapsed: HashSet::new(),
            lib_marked: HashSet::new(),
            lib_select_anchor: None,
            ctx_menu: None,
            frame_overlay_before: (false, false, false),
            pending_scroll_cancels: Vec::new(),
            last_click: None,
            lib_list_viewport: 400.0,
            scroll_library: 0.0,
            scroll_detail: 0.0,
            scroll_detail_aside: 0.0,
            scroll_edit_modal: 0.0,
            scroll_edit_content: 1240.0,
            store: None,
            store_rev: 0,
            library_rev: 0,
            store_catalog_cache: None,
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
            scroll_mygames: 0.0,
            sync_pending: 0,
            sync_errors: Vec::new(),
            syncing: false,
            offline: false,
            store_trends_scroll: 0.0,
            store_deals_scroll: 0.0,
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
            storage: None,
            storage_error: None,
            storage_loading: false,
            storage_busy: None,
            storage_scan_gen: 0,
            storage_rescan_queued: false,
            storage_revision: 0,
            storage_layout: None,
            crash_known_gen: 0,
            crash_known_loading: false,
            crash_load_seq: 0,
            crash_analyze_seq: 0,
            crash_loading: false,
            crash_analyzing: false,
            crash_state: CrashDoctorState::default(),
            prefix_jobs: HashMap::new(),
            next_prefix_job: 0,
            running: HashMap::new(),
            launching: HashSet::new(),
            lib_runtimes: Vec::new(),
            runtimes_loaded: false,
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
            global_shortcut_supported: false,
            window_scale: 1.0,
            deck_pad_pending: Vec::new(),
            deck_blur: false,
            deck_exited: false,
            settings_search: String::new(),
            update_installing: false,
            extension_cache,
            extension_url: String::new(),
            extension_busy: false,
            provider_progress: HashMap::new(),
            provider_rates: HashMap::new(),
            provider_updates: HashMap::new(),
            provider_active: String::new(),
            provider_queue: DownloadQueue::new(),
            provider_pump_at: None,
            queue_save_failed: false,
            provider_covers_asked: HashSet::new(),
            provider_covers_scanned: Vec::new(),
            provider_covers_busy: false,
            provider_updates_checked: false,
            provider_loading: false,
            provider_loaded: false,
            provider_error: None,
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
            recomp_rev: 0,
            recomp_filter_cache: None,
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
            app.save_background();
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
        // Comme Tauri : en liste, la bibliothèque ouvre le premier jeu.
        app.ensure_library_selection(None);
        app
    }

    /// Thème actif, résolu une seule fois par combinaison (id, CSS, thème
    /// personnalisé). Le `Arc` évite tout clone profond à chaque image.
    pub fn theme(&self) -> Arc<Theme> {
        let theme_id = &self.library.settings.theme;
        let css = &self.library.settings.custom_css;
        let custom = self
            .library
            .settings
            .custom_themes
            .iter()
            .find(|theme| theme.id == *theme_id);
        {
            let cache = self.theme_cache.borrow();
            if let Some((cached_id, cached_css, cached_custom, theme)) = cache.as_ref()
                && cached_id == theme_id
                && cached_css == css
                && cached_custom.as_ref() == custom
            {
                return Arc::clone(theme);
            }
        }
        let base = theme::resolve_theme(theme_id, &self.library.settings.custom_themes);
        let theme = if css.trim().is_empty() {
            base
        } else {
            base.with_css(css)
        };
        let theme = Arc::new(theme);
        self.theme_cache.replace(Some((
            theme_id.clone(),
            css.clone(),
            custom.cloned(),
            Arc::clone(&theme),
        )));
        theme
    }

    pub fn mark_dirty(&mut self) {
        self.library_rev = self.library_rev.wrapping_add(1);
        if self.demo || self.library.load_error.is_some() {
            return;
        }
        self.dirty = true;
        self.dirty_since = Some(Instant::now());
        self.save_failed = false;
    }

    /// Confie un instantané au fil d'écriture (créé au premier besoin).
    /// Renvoie faux si le fil n'a pas pu être lancé ou a disparu.
    fn queue_save(
        &mut self,
        library: Library,
        done: Option<std::sync::mpsc::Sender<Result<(), String>>>,
    ) -> bool {
        if self.save_tx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<SaveJob>();
            let jobs = self.jobs.clone();
            let spawned = std::thread::Builder::new()
                .name("quark-save".to_string())
                .spawn(move || {
                    while let Ok(mut job) = rx.recv() {
                        let result = job.library.save();
                        if let Some(done) = job.done.take() {
                            let _ = done.send(result);
                        } else if let Err(error) = result {
                            jobs.send(BackendEvent::SaveFailed(error));
                        }
                    }
                });
            if spawned.is_ok() {
                self.save_tx = Some(tx);
            }
        }
        self.save_tx
            .as_ref()
            .is_some_and(|tx| tx.send(SaveJob { library, done }).is_ok())
    }

    pub fn save_now(&mut self) -> Result<(), String> {
        if self.demo || self.library.load_error.is_some() {
            return Ok(());
        }
        // Une fois le fil d'écriture lancé, il reste seul écrivain : un appel
        // synchrone attend son tour pour ne jamais écraser un état plus récent.
        if self.save_tx.is_some() {
            let (done_tx, done_rx) = std::sync::mpsc::channel();
            if self.queue_save(self.library.clone(), Some(done_tx)) {
                let result = done_rx
                    .recv()
                    .unwrap_or_else(|_| Err("fil de sauvegarde arrêté".to_string()));
                if result.is_ok() {
                    self.dirty = false;
                    self.dirty_since = None;
                }
                return result;
            }
        }
        let result = self.library.save();
        if result.is_ok() {
            self.dirty = false;
            self.dirty_since = None;
        }
        result
    }

    /// Confie la sauvegarde au fil d'écriture sans bloquer l'interface ;
    /// repli synchrone seulement si le fil n'a pas pu être lancé.
    pub fn save_background(&mut self) {
        if self.demo || self.library.load_error.is_some() {
            return;
        }
        if self.queue_save(self.library.clone(), None) {
            self.dirty = false;
            self.dirty_since = None;
        } else {
            let _ = self.save_now();
        }
    }

    pub fn flush_if_due(&mut self) {
        if !self.dirty {
            return;
        }
        if self
            .dirty_since
            .is_some_and(|since| since.elapsed() >= Duration::from_millis(600))
        {
            // Écriture hors du fil d'interface : la sérialisation et le disque
            // ne figent plus le rendu pendant une interaction.
            if self.queue_save(self.library.clone(), None) {
                self.dirty = false;
                self.dirty_since = None;
            } else if let Err(error) = self.save_now()
                && !self.save_failed
            {
                self.save_failed = true;
                self.toast(format!("{} : {error}", tr("toast.error")), true);
            }
        }
    }

    pub fn flush_all(&mut self) {
        if self.save_tx.is_some() && !self.demo && self.library.load_error.is_none() {
            let (done_tx, done_rx) = std::sync::mpsc::channel();
            if self.queue_save(self.library.clone(), Some(done_tx)) {
                match done_rx.recv() {
                    Ok(Ok(())) => {
                        self.dirty = false;
                        self.dirty_since = None;
                        return;
                    }
                    Ok(Err(error)) => {
                        eprintln!("[quark] sauvegarde impossible : {error}");
                        return;
                    }
                    Err(_) => {}
                }
            }
        }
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
        if let Some(due) = self.lib_query_due {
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
        if let Some(due) = self.media_player.next_deadline() {
            consider(due);
        }
        next
    }

    /// Démarre une bande-annonce dans le lecteur intégré de l'onglet Médias.
    /// `media_volume` est la position mémorisée du curseur (0 à 1), convertie
    /// par la courbe logarithmique du lecteur.
    pub fn play_trailer(&mut self, url: &str, width: u32, height: u32) {
        let volume = crate::media::volume_gain(self.library.settings.media_volume);
        self.media_player.play(url, width, height, volume);
    }

    /// Arrête le lecteur intégré dès que la fiche ou l'onglet Médias n'est
    /// plus affiché (réglages, autre vue, Big Picture, jeu supprimé…), pour
    /// qu'aucune bande-annonce ne continue à décoder ni à émettre du son
    /// hors de sa page.
    pub fn stop_media_if_hidden(&mut self) {
        let visible = self.view != View::BigPicture
            && self.detail.as_ref().is_some_and(|detail| {
                detail.tab == GameTab::Media && self.library.get(&detail.game_id).is_some()
            });
        if !visible {
            self.media_player.stop();
        }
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
            if view == View::Library {
                self.library_selection_dismissed = false;
                self.ensure_library_selection(None);
            }
            return;
        }
        let previous_selected = self.detail.as_ref().map(|detail| detail.game_id.clone());
        self.media_player.stop();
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
            View::Library => {
                // Comme Tauri : la liste rouvre le jeu sélectionné (ou le
                // premier jeu filtré), jamais la grille.
                self.library_selection_dismissed = false;
                self.ensure_library_selection(previous_selected.as_deref());
            }
            _ => {}
        }
    }

    /// Sélection automatique de la bibliothèque en vue liste : garde le jeu
    /// ouvert s'il existe encore, sinon ouvre le jeu préféré (`preferred`) ou
    /// le premier jeu filtré. Sans effet en grille ou après une fermeture
    /// explicite de la fiche (Échap).
    pub fn ensure_library_selection(&mut self, preferred: Option<&str>) {
        if self.view != View::Library
            || self.library.settings.view != quark::config::ViewMode::List
            || self.library_selection_dismissed
        {
            return;
        }
        if let Some(detail) = self.detail.as_ref()
            && self.library.get(&detail.game_id).is_some()
        {
            return;
        }
        let target = preferred
            .filter(|id| self.library.get(id).is_some())
            .map(str::to_string)
            .or_else(|| self.filtered_games().first().map(|game| game.id.clone()))
            .or_else(|| self.library.games.first().map(|game| game.id.clone()));
        match target {
            Some(id) => self.open_detail(&id),
            None => self.detail = None,
        }
    }

    /// Demande l'annulation du tween d'une zone à la prochaine image.
    pub fn cancel_scroll_id(&mut self, id: &'static str) {
        if !self.pending_scroll_cancels.contains(&id) {
            self.pending_scroll_cancels.push(id);
        }
    }

    /// Identifiants de scroll de la fiche (tous onglets et panneau latéral).
    pub fn cancel_detail_scrolls(&mut self) {
        for id in [
            "detail.overview",
            "detail.activity",
            "detail.launch",
            "detail.log",
            "detail.news",
            "detail.saves",
            "detail.media",
            "detail.aside",
            "detail.ach",
            "detail.shots",
            "detail.mods",
        ] {
            self.cancel_scroll_id(id);
        }
    }

    fn scroll_reset(&mut self) {
        match self.view {
            View::Home => {
                self.scroll_home = 0.0;
                self.home_rail_scroll = [0.0; 4];
                self.cancel_scroll_id("home.scroll");
                for slot in 0..4 {
                    let id = match slot {
                        0 => "home.rail.0",
                        1 => "home.rail.1",
                        2 => "home.rail.2",
                        _ => "home.rail.3",
                    };
                    self.cancel_scroll_id(id);
                }
            }
            View::Library => {
                self.scroll_library = 0.0;
                self.cancel_scroll_id("library.list");
                self.cancel_scroll_id("library.grid");
            }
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
        self.scroll_library = 0.0;
        self.cancel_scroll_id("library.list");
        self.cancel_scroll_id("library.grid");
        if !grid {
            self.detail = None;
            self.cancel_detail_scrolls();
        }
        if self.view != View::Library {
            self.navigate(View::Library);
        } else if self.library.settings.view == quark::config::ViewMode::List {
            // Retour en liste : même sélection automatique que Tauri.
            self.library_selection_dismissed = false;
            self.ensure_library_selection(None);
        }
    }

    /// Ouvre la modale de gestion des profils de lancement nommés.
    pub fn open_launch_profiles(&mut self) {
        let detail_game = self.detail.as_ref().map(|detail| detail.game_id.clone());
        let apply_game_id = detail_game
            .filter(|id| self.library.get(id).is_some())
            .or_else(|| self.filtered_games().first().map(|game| game.id.clone()))
            .or_else(|| self.library.games.first().map(|game| game.id.clone()))
            .unwrap_or_default();
        self.modal = Some(Modal::LaunchProfiles(Box::new(LaunchProfilesState {
            apply_game_id,
            ..Default::default()
        })));
    }

    /// Enregistre (crée ou remplace) un profil de lancement nommé et marque
    /// la configuration à sauvegarder. Le nom doit être non vide et unique.
    pub fn save_launch_profile(
        &mut self,
        profile: quark::config::LaunchProfile,
    ) -> Result<(), String> {
        self.library.settings.upsert_profile(profile)?;
        self.mark_dirty();
        Ok(())
    }

    /// Supprime un profil nommé. Renvoie vrai s'il existait.
    pub fn delete_launch_profile(&mut self, id: &str) -> bool {
        let removed = self.library.settings.remove_profile(id);
        if removed {
            self.mark_dirty();
        }
        removed
    }

    /// Applique un profil nommé à un jeu (arguments, variables, Proton, umu,
    /// journal, anti-triche et options de lancement), puis marque la
    /// configuration à sauvegarder. Renvoie faux si le profil ou le jeu manque.
    pub fn apply_launch_profile(&mut self, profile_id: &str, game_id: &str) -> bool {
        let Some(profile) = self.library.settings.profile(profile_id).cloned() else {
            return false;
        };
        let Some(game) = self.library.get_mut(game_id) else {
            return false;
        };
        profile.apply(game);
        self.mark_dirty();
        true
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
            SettingsTab::Crash => self.crash_ensure(),
            SettingsTab::About => self.ensure_about(),
            SettingsTab::Stores => self.ensure_proton(),
            SettingsTab::Defaults => self.ensure_runtimes(),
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

    /// Détecte les runtimes Proton une seule fois : le scan des dossiers Steam,
    /// Heroic et Lutris est coûteux et ne doit pas tourner à chaque image.
    /// Le bouton « Détecter à nouveau » relance la détection.
    pub fn ensure_runtimes(&mut self) {
        if !self.runtimes_loaded {
            self.runtimes_loaded = true;
            self.lib_runtimes = proton::detect_runtimes();
        }
    }

    pub(crate) fn ensure_disk(&mut self) {
        if self.storage.is_none() && !self.storage_loading {
            self.start_storage_scan();
        }
    }

    /// Demande un nouveau scan. Si un scan tourne déjà, un seul nouveau scan
    /// est programmé pour la fin de celui-ci (pas de scans concurrents).
    pub fn rescan_disk(&mut self) {
        if self.storage_loading {
            self.storage_rescan_queued = true;
            return;
        }
        self.start_storage_scan();
    }

    pub(crate) fn start_storage_scan(&mut self) {
        self.storage_scan_gen = self.storage_scan_gen.wrapping_add(1);
        self.storage_loading = true;
        self.storage_error = None;
        // Instantané compact : la bibliothèque complète n'est pas clonée.
        let input = quark::storage::ScanInput::from_library(&self.library);
        self.jobs.storage_scan(input, self.storage_scan_gen);
    }

    // -----------------------------------------------------------------------
    // Gestion du stockage : confirmations et actions
    // -----------------------------------------------------------------------

    pub fn storage_game(&self, game_id: &str) -> Option<&quark::storage::GameStorage> {
        self.storage
            .as_ref()?
            .games
            .iter()
            .find(|game| game.game_id == game_id)
    }

    /// Vrai si une tâche de stockage travaille sur ce jeu (`move:…`,
    /// `uninstall:…`, `archive:…`, `restore:…`, `btrfs:…`).
    pub fn storage_job_for(&self, game_id: &str) -> bool {
        let Some(busy) = self.storage_busy.as_deref() else {
            return false;
        };
        match busy.split_once(':') {
            Some(("restore", archive_id)) => self
                .storage
                .as_ref()
                .and_then(|report| {
                    report
                        .archives
                        .iter()
                        .find(|record| record.id == archive_id)
                })
                .is_some_and(|record| record.game_id == game_id),
            Some((_, id)) => id == game_id,
            None => false,
        }
    }

    /// Vrai si un correctif Crash Doctor (application ou annulation) travaille
    /// sur le préfixe de ce jeu, que le jeu soit affiché ou non.
    pub fn crash_job_for(&self, game_id: &str) -> bool {
        self.prefix_jobs.get(game_id).is_some_and(|job| {
            matches!(job.kind, PrefixJobKind::CrashFix | PrefixJobKind::CrashUndo)
        })
    }

    /// Vrai si un Winetricks manuel travaille sur le préfixe de ce jeu.
    pub fn winetricks_job_for(&self, game_id: &str) -> bool {
        self.prefix_jobs
            .get(game_id)
            .is_some_and(|job| job.kind == PrefixJobKind::Winetricks)
    }

    /// Vrai si un job de préfixe (Crash Doctor ou Winetricks) travaille sur ce jeu.
    pub fn prefix_job_for(&self, game_id: &str) -> bool {
        self.crash_job_for(game_id) || self.winetricks_job_for(game_id)
    }

    /// Vrai si au moins un job de préfixe tourne, tous jeux confondus.
    pub fn prefix_jobs_running(&self) -> bool {
        !self.prefix_jobs.is_empty()
    }

    /// Vrai si une tâche (stockage, Crash Doctor ou Winetricks) modifie ce jeu.
    pub fn game_job_busy(&self, game_id: &str) -> bool {
        self.storage_job_for(game_id) || self.prefix_job_for(game_id)
    }

    /// Libellé du correctif en cours pour ce jeu (affichage de la modale).
    fn crash_job_label(&self, game_id: &str) -> Option<String> {
        self.prefix_jobs
            .get(game_id)
            .filter(|job| matches!(job.kind, PrefixJobKind::CrashFix | PrefixJobKind::CrashUndo))
            .map(|job| job.label.clone())
    }

    /// Réserve le verrou de préfixe d'un jeu. Refusé si un job y travaille déjà.
    pub(crate) fn start_prefix_job(
        &mut self,
        game_id: &str,
        kind: PrefixJobKind,
        label: String,
    ) -> Option<u64> {
        if self.prefix_jobs.contains_key(game_id) {
            return None;
        }
        self.next_prefix_job = self.next_prefix_job.wrapping_add(1);
        let token = self.next_prefix_job;
        self.prefix_jobs
            .insert(game_id.to_string(), PrefixJob { token, kind, label });
        Some(token)
    }

    /// Libère le verrou d'un jeu seulement si `token` est celui du job en
    /// cours : un événement de fin périmé ne touche à rien.
    pub(crate) fn finish_prefix_job(&mut self, game_id: &str, token: u64) -> bool {
        let Some(job) = self.prefix_jobs.get(game_id) else {
            return false;
        };
        if job.token != token {
            return false;
        }
        self.prefix_jobs.remove(game_id);
        if self.crash_state.game_id.as_deref() == Some(game_id) {
            self.crash_state.busy = self.crash_job_label(game_id);
        }
        true
    }

    pub fn request_storage_move(&mut self, game_id: &str, destination: &Path) {
        let Some(game) = self.storage_game(game_id).cloned() else {
            return;
        };
        let Some(from) = game.install_path.clone() else {
            return;
        };
        let to = from
            .file_name()
            .map(|name| destination.join(name))
            .unwrap_or_else(|| destination.to_path_buf());
        let body = tf(
            "storage.confirm.moveBody",
            &[
                ("name", &game.name),
                ("from", &from.display().to_string()),
                ("to", &to.display().to_string()),
            ],
        );
        self.request_confirm(ConfirmState {
            title: tr("storage.confirm.moveTitle").to_string(),
            body,
            confirm_label: tr("storage.btn.move").to_string(),
            danger: false,
            action: ConfirmAction::StorageMove {
                game_id: game_id.to_string(),
                destination: destination.to_path_buf(),
            },
        });
    }

    pub fn request_storage_uninstall(&mut self, game_id: &str) {
        let Some(game) = self.storage_game(game_id).cloned() else {
            return;
        };
        let path = game
            .install_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let body = tf(
            "storage.confirm.uninstallBody",
            &[("name", &game.name), ("path", &path)],
        );
        self.request_confirm(ConfirmState {
            title: tr("storage.confirm.uninstallTitle").to_string(),
            body,
            confirm_label: tr("storage.btn.uninstall").to_string(),
            danger: true,
            action: ConfirmAction::StorageUninstall {
                game_id: game_id.to_string(),
            },
        });
    }

    pub fn request_storage_archive(&mut self, game_id: &str) {
        let Some(game) = self.storage_game(game_id).cloned() else {
            return;
        };
        let path = game
            .install_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let body = tf(
            "storage.confirm.archiveBody",
            &[
                ("name", &game.name),
                ("path", &path),
                (
                    "archives",
                    &quark::storage::archives_dir().display().to_string(),
                ),
            ],
        );
        self.request_confirm(ConfirmState {
            title: tr("storage.confirm.archiveTitle").to_string(),
            body,
            confirm_label: tr("storage.btn.archive").to_string(),
            danger: false,
            action: ConfirmAction::StorageArchive {
                game_id: game_id.to_string(),
            },
        });
    }

    pub fn request_storage_restore(&mut self, archive_id: &str) {
        let Some(record) = self
            .storage
            .as_ref()
            .and_then(|report| {
                report
                    .archives
                    .iter()
                    .find(|record| record.id == archive_id)
            })
            .cloned()
        else {
            return;
        };
        let body = tf(
            "storage.confirm.restoreBody",
            &[("name", &record.name), ("path", &record.original_dir)],
        );
        self.request_confirm(ConfirmState {
            title: tr("storage.confirm.restoreTitle").to_string(),
            body,
            confirm_label: tr("storage.btn.restore").to_string(),
            danger: false,
            action: ConfirmAction::StorageRestore {
                archive_id: record.id,
            },
        });
    }

    /// Mesure le gain Btrfs en arrière-plan avant de demander confirmation.
    pub fn request_storage_btrfs(&mut self, game_id: &str, path: &Path) {
        if self.storage_busy.is_some() {
            return;
        }
        if self.running.contains_key(game_id) || self.launching.contains(game_id) {
            self.toast(tr("detail.playingNow"), true);
            return;
        }
        if self.prefix_job_for(game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        self.storage_busy = Some(format!("estimate:{game_id}"));
        self.jobs
            .storage_estimate(game_id.to_string(), path.display().to_string());
    }

    pub(crate) fn request_storage_btrfs_confirm(
        &mut self,
        game_id: &str,
        path: PathBuf,
        gain: u64,
    ) {
        let name = self
            .library
            .get(game_id)
            .map(|game| game.name.clone())
            .unwrap_or_default();
        let gain_text = quark::disk::format_bytes(gain);
        let body = tf(
            "storage.confirm.btrfsBody",
            &[
                ("name", &name),
                ("path", &path.display().to_string()),
                ("gain", &gain_text),
            ],
        );
        self.request_confirm(ConfirmState {
            title: tr("storage.confirm.btrfsTitle").to_string(),
            body,
            confirm_label: tr("storage.btn.btrfs").to_string(),
            danger: false,
            action: ConfirmAction::StorageBtrfs {
                game_id: game_id.to_string(),
                path,
                estimated_saved: gain,
            },
        });
    }

    pub fn request_clear_shaders(&mut self, game_id: &str) {
        if self.running.contains_key(game_id) || self.launching.contains(game_id) {
            self.toast(tr("detail.playingNow"), true);
            return;
        }
        if self.game_job_busy(game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        self.request_confirm(ConfirmState {
            title: tr("maint.clearCache").to_string(),
            body: tr("maint.confirmCache").to_string(),
            confirm_label: tr("maint.clearCache").to_string(),
            danger: false,
            action: ConfirmAction::ClearGameCache(game_id.to_string()),
        });
    }

    // -----------------------------------------------------------------------
    // Crash Doctor
    // -----------------------------------------------------------------------

    /// Relit la liste des jeux qui ont un historique de plantage, hors fil UI.
    pub fn crash_refresh_games(&mut self) {
        self.crash_state.refreshed = true;
        if self.demo {
            self.crash_state.known_games.clear();
            self.crash_known_loading = false;
            return;
        }
        self.crash_known_gen = self.crash_known_gen.wrapping_add(1);
        self.crash_known_loading = true;
        let games: Vec<(String, String)> = self
            .library
            .games
            .iter()
            .map(|game| (game.id.clone(), game.name.clone()))
            .collect();
        self.jobs.crash_refresh_games(self.crash_known_gen, games);
    }

    /// Demande l'historique et le diagnostic d'un jeu. En démonstration, tout
    /// est appliqué sans I/O ; sinon le chargement est fait dans une tâche de
    /// fond et l'événement `CrashHistoryLoaded` remplit l'état.
    pub(crate) fn crash_apply_state_for(&mut self, game_id: &str, select: Option<&str>) {
        // Le verrou vit dans le registre par jeu : afficher un autre jeu ne
        // l'efface jamais, et revenir sur ce jeu réaffiche son état occupé.
        self.crash_state.busy = self.crash_job_label(game_id);
        if self.demo {
            let history = CrashHistory::default();
            self.apply_crash_history(game_id, select, history);
            self.crash_loading = false;
            return;
        }
        let same_game = self.crash_state.game_id.as_deref() == Some(game_id);
        self.crash_state.game_id = Some(game_id.to_string());
        if !same_game {
            self.crash_state.selected_crash = select.map(str::to_string);
            self.crash_state.history = CrashHistory::default();
            self.crash_state.diagnosis = None;
            self.crash_state.proposals = Vec::new();
        }
        self.crash_load_seq = self.crash_load_seq.wrapping_add(1);
        self.crash_loading = true;
        let previous = self.crash_state.selected_crash.clone();
        let game = self.library.get(game_id).cloned();
        let settings = self.library.settings.clone();
        let lib_runtimes = self.lib_runtimes.clone();
        self.jobs.crash_load_history(
            self.crash_load_seq,
            game_id.to_string(),
            select.map(str::to_string),
            previous,
            game,
            settings,
            lib_runtimes,
        );
    }

    /// Applique un historique vide en démonstration (sans I/O).
    fn apply_crash_history(&mut self, game_id: &str, select: Option<&str>, history: CrashHistory) {
        let previous = self
            .crash_state
            .selected_crash
            .clone()
            .filter(|id| history.crash(id).is_some());
        let selected = select
            .map(str::to_string)
            .filter(|id| history.crash(id).is_some())
            .or(previous)
            .or_else(|| history.latest().map(|crash| crash.id.clone()));
        let diagnosis = selected
            .as_deref()
            .and_then(|id| history.crash(id))
            .map(|crash| crash.diagnosis());
        self.ensure_runtimes();
        let proposals = match (&diagnosis, self.library.get(game_id)) {
            (Some(diagnosis), Some(game)) => {
                let runtimes = self.lib_runtimes.clone();
                crash::propose_fixes(game, &self.library.settings, diagnosis, &runtimes)
            }
            _ => Vec::new(),
        };
        self.crash_state.game_id = Some(game_id.to_string());
        self.crash_state.selected_crash = selected;
        self.crash_state.history = history;
        self.crash_state.diagnosis = diagnosis;
        self.crash_state.proposals = proposals;
    }

    /// Applique le résultat d'un chargement d'historique fait hors fil UI.
    pub(crate) fn apply_crash_loaded(
        &mut self,
        game_id: &str,
        selected: Option<String>,
        history: CrashHistory,
        diagnosis: Option<crash::Diagnosis>,
        proposals: Vec<FixProposal>,
    ) {
        self.crash_loading = false;
        self.crash_state.busy = self.crash_job_label(game_id);
        self.crash_state.game_id = Some(game_id.to_string());
        self.crash_state.selected_crash = selected;
        self.crash_state.history = history;
        self.crash_state.diagnosis = diagnosis;
        self.crash_state.proposals = proposals;
    }

    /// Charge le Crash Doctor pour un jeu, sans ouvrir de modale.
    pub fn crash_open_for(&mut self, game_id: &str, select: Option<&str>) {
        self.crash_refresh_games();
        self.crash_state.selected_crash = None;
        self.crash_state.error = None;
        // Ne jamais remettre `busy` à zéro ici : le verrou du jeu est dans
        // `prefix_jobs` et `crash_apply_state_for` le relit pour ce jeu.
        self.crash_apply_state_for(game_id, select);
    }

    /// Ouvre la modale Crash Doctor pour un jeu (crash automatique ou journal).
    pub fn crash_open_modal(&mut self, game_id: &str, select: Option<&str>) {
        self.crash_open_for(game_id, select);
        self.modal = Some(Modal::CrashDoctor);
    }

    pub fn crash_ensure(&mut self) {
        if !self.crash_state.refreshed {
            self.crash_refresh_games();
        }
        let valid = self
            .crash_state
            .game_id
            .as_deref()
            .is_some_and(|id| self.library.get(id).is_some());
        if !valid {
            // En mode réel, attendre la liste des jeux avec historique avant
            // de choisir un jeu par défaut.
            if self.crash_known_loading {
                return;
            }
            if let Some((id, _)) = self.crash_state.known_games.first().cloned() {
                self.crash_apply_state_for(&id, None);
            } else if let Some(first) = self.library.games.first() {
                let id = first.id.clone();
                self.crash_apply_state_for(&id, None);
            } else {
                let scroll = self.crash_state.scroll;
                let refreshed = self.crash_state.refreshed;
                self.crash_state = CrashDoctorState {
                    scroll,
                    refreshed,
                    ..CrashDoctorState::default()
                };
                self.crash_loading = false;
            }
        }
    }

    pub fn crash_select_game(&mut self, game_id: &str) {
        self.crash_state.selected_crash = None;
        self.crash_state.error = None;
        self.crash_apply_state_for(game_id, None);
    }

    pub fn crash_select_crash(&mut self, crash_id: &str) {
        let Some(game_id) = self.crash_state.game_id.clone() else {
            return;
        };
        self.crash_apply_state_for(&game_id, Some(crash_id));
    }

    /// Analyse le journal de session du jeu sélectionné, hors fil UI.
    pub fn crash_analyze_log(&mut self) {
        let Some(game_id) = self.crash_state.game_id.clone() else {
            return;
        };
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        if self.demo {
            self.crash_state.error = Some(tr("crash.noLog").to_string());
            return;
        }
        if self.crash_loading || self.crash_analyzing || self.prefix_jobs.contains_key(&game_id) {
            return;
        }
        self.crash_analyze_seq = self.crash_analyze_seq.wrapping_add(1);
        self.crash_analyzing = true;
        self.crash_state.error = None;
        let settings = self.library.settings.clone();
        self.jobs
            .crash_analyze_log(self.crash_analyze_seq, game_id, game, settings);
    }

    pub fn crash_request_apply(&mut self, proposal: &FixProposal) {
        let Some(game_id) = self.crash_state.game_id.clone() else {
            return;
        };
        let Some(crash_id) = self.crash_state.selected_crash.clone() else {
            return;
        };
        if self.crash_loading || self.crash_analyzing {
            return;
        }
        if self.prefix_jobs.contains_key(&game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
            self.toast(tr("crash.closeGame"), true);
            return;
        }
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        let label = fix_action_label(&proposal.action);
        let mut body = tf(
            "crash.confirmApplyBody",
            &[("name", &game.name), ("fix", &label)],
        );
        if matches!(
            proposal.action,
            FixAction::Winetricks { .. } | FixAction::RepairPrefix | FixAction::RecreatePrefix
        ) {
            let prefix = game.prefix_path(&self.library.settings);
            body.push('\n');
            body.push_str(&tf(
                "crash.confirmPath",
                &[("path", &prefix.display().to_string())],
            ));
        }
        if proposal.destructive {
            body.push_str("\n\n");
            body.push_str(tr("crash.destructiveWarning"));
        }
        self.request_confirm(ConfirmState {
            title: tr("crash.confirmApplyTitle").to_string(),
            body,
            confirm_label: tr("crash.apply").to_string(),
            danger: proposal.destructive,
            action: ConfirmAction::CrashFix {
                game_id,
                crash_id,
                proposal: proposal.clone(),
            },
        });
    }

    pub fn crash_request_undo(&mut self, fix_id: &str) {
        let Some(game_id) = self.crash_state.game_id.clone() else {
            return;
        };
        if self.crash_loading || self.crash_analyzing {
            return;
        }
        if self.prefix_jobs.contains_key(&game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
            return;
        }
        if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
            self.toast(tr("crash.closeGame"), true);
            return;
        }
        let mut body = tr("crash.confirmUndoBody").to_string();
        if let Some(fix) = self
            .crash_state
            .history
            .fixes
            .iter()
            .find(|fix| fix.id == fix_id)
            && let Some(path) = quark::crash::undo_path(&fix.undo)
        {
            body.push('\n');
            body.push_str(&tf("crash.confirmPath", &[("path", path)]));
        }
        self.request_confirm(ConfirmState {
            title: tr("crash.confirmUndoTitle").to_string(),
            body,
            confirm_label: tr("crash.undo").to_string(),
            danger: false,
            action: ConfirmAction::CrashUndo {
                game_id,
                fix_id: fix_id.to_string(),
            },
        });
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
        self.library_selection_dismissed = false;
        self.media_player.stop();
        let from = self.view;
        self.detail = Some(DetailState::new(game_id.to_string(), from));
        self.scroll_detail = 0.0;
        self.scroll_detail_aside = 0.0;
        self.cancel_detail_scrolls();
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
        self.media_player.stop();
        if let Some(detail) = self.detail.take() {
            self.view = detail.from;
            if detail.from == View::Library {
                // Fermeture explicite (Échap) : ne pas rouvrir la fiche tout
                // de suite ; la prochaine navigation vers la bibliothèque la
                // resélectionne comme Tauri.
                self.library_selection_dismissed = true;
            }
            self.scroll_reset();
            self.scroll_detail_aside = 0.0;
            self.cancel_detail_scrolls();
        }
    }

    pub fn set_detail_tab(&mut self, tab: GameTab) {
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.tab == tab {
            return;
        }
        self.media_player.stop();
        detail.tab = tab;
        self.scroll_detail = 0.0;
        self.scroll_detail_aside = 0.0;
        self.cancel_detail_scrolls();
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
            self.save_background();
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
    /// Sous Flatpak, l'entrée de l'hôte n'est pas accessible : le réglage est
    /// remis à faux (l'interface affiche pourquoi) au lieu d'échouer à chaque
    /// lancement.
    pub fn sync_autostart(&mut self) {
        if self.demo {
            return;
        }
        if crate::autostart::is_flatpak() {
            if self.library.settings.start_at_login {
                self.library.settings.start_at_login = false;
                self.mark_dirty();
            }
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
        if self.game_job_busy(game_id) {
            self.toast(tr("common.gameBusy").to_string(), true);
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
        self.save_background();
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

    /// Ferme la modale courante comme la touche Échap. Les tâches en cours et
    /// le guide de démarrage restent ouverts ; dans l'éditeur, une recherche
    /// non vide est effacée d'abord, sinon la fermeture demande confirmation
    /// s'il y a des changements.
    pub fn handle_modal_escape(&mut self) {
        self.handle_modal_close(true);
    }

    /// Clic en dehors du panneau : même fermeture qu'Échap, mais un clic
    /// extérieur ferme aussi l'éditeur sans vider sa recherche au passage.
    /// Renvoie vrai si la modale a été fermée ou remplacée (il ne faut alors
    /// pas dessiner l'ancienne modale cette image).
    pub fn handle_modal_outside_click(&mut self) -> bool {
        self.handle_modal_close(false)
    }

    fn handle_modal_close(&mut self, clear_edit_search: bool) -> bool {
        if self.modal.is_none() {
            return false;
        }
        if matches!(self.modal, Some(Modal::PickFile(_))) {
            self.cancel_picker();
            return true;
        }
        if matches!(&self.modal, Some(Modal::ProviderLogin(form)) if form.busy)
            || matches!(&self.modal, Some(Modal::Installer(state)) if state.running)
            || matches!(self.modal, Some(Modal::Onboarding(_)))
        {
            // Tâche en cours ou guide de démarrage : la modale reste ouverte.
            return false;
        }
        if matches!(self.modal, Some(Modal::Edit(_))) {
            if clear_edit_search
                && let Some(Modal::Edit(form)) = self.modal.as_mut()
                && !form.search.is_empty()
            {
                form.search.clear();
                return false;
            }
            self.edit_request_close();
            // Modifié : la confirmation « abandonner » reste dans l'éditeur,
            // qu'il faut continuer à dessiner. Sinon la modale a disparu.
            return !matches!(self.modal, Some(Modal::Edit(_)));
        }
        self.dismiss_modal();
        true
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
        // Le contrôle de santé ne lit que les fiches Quark, les réglages et
        // l'erreur de chargement : inutile de cloner les centaines de jeux de
        // boutique au démarrage.
        let snapshot = quark::config::Library {
            games: self.library.games.clone(),
            settings: self.library.settings.clone(),
            provider_library: Default::default(),
            load_error: self.library.load_error.clone(),
        };
        self.jobs.health_check(snapshot);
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
                if self.game_job_busy(&id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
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
                    self.lib_marked.remove(&id);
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
                    self.save_background();
                    self.toast(tr("toast.removed"), false);
                }
            }
            ConfirmAction::RemoveGames(ids) => {
                // Un job sur le préfixe d'une des fiches bloque toute la
                // suppression : la fiche ne doit pas disparaître sous le job.
                if ids.iter().any(|id| self.game_job_busy(id)) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                let removable: Vec<String> = ids
                    .into_iter()
                    .filter(|id| !self.running.contains_key(id) && !self.launching.contains(id))
                    .collect();
                if removable.is_empty() {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                let before = self.library.games.len();
                let removed: Vec<Game> = self
                    .library
                    .games
                    .iter()
                    .filter(|game| removable.contains(&game.id))
                    .cloned()
                    .collect();
                self.library
                    .games
                    .retain(|game| !removable.contains(&game.id));
                let removed_count = before - self.library.games.len();
                for record in &mut self.library.provider_library.games {
                    if record
                        .quark_game_id
                        .as_deref()
                        .is_some_and(|id| removable.iter().any(|gone| gone == id))
                    {
                        record.quark_game_id = None;
                    }
                }
                if self
                    .detail
                    .as_ref()
                    .is_some_and(|detail| removable.contains(&detail.game_id))
                {
                    self.detail = None;
                }
                self.lib_marked.clear();
                self.lib_select_anchor = None;
                if removed_count > 0 {
                    remember_ignored_steam_apps(&mut self.library, &removed);
                    self.mark_dirty();
                    self.save_background();
                    self.toast(tr("toast.removed"), false);
                }
            }
            ConfirmAction::RemoveGameFolder(id) => {
                if self.running.contains_key(&id) || self.launching.contains(&id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                if self.game_job_busy(&id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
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
                self.save_background();
                self.toast(tr("toast.removed"), false);
            }
            ConfirmAction::RemoveMissingGames(ids) => {
                // Un jeu dont le préfixe est en cours de mutation reste dans la
                // bibliothèque, même s'il est signalé manquant.
                let busy: HashSet<String> = ids
                    .iter()
                    .filter(|id| self.game_job_busy(id))
                    .cloned()
                    .collect();
                let targets: HashSet<String> = ids.into_iter().collect();
                let mut removed: Vec<Game> = Vec::new();
                self.library.games.retain(|game| {
                    let keep = !targets.contains(&game.id)
                        || self.running.contains_key(&game.id)
                        || self.launching.contains(&game.id)
                        || busy.contains(&game.id);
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
                    self.save_background();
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
                if self.game_job_busy(&keep) || self.game_job_busy(&remove) {
                    self.toast(tr("common.gameBusy").to_string(), true);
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
            ConfirmAction::StorageMove {
                game_id,
                destination,
            } => {
                if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                if self.prefix_job_for(&game_id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                self.storage_busy = Some(format!("move:{game_id}"));
                self.jobs
                    .storage_move(game_id, self.library.clone(), destination);
            }
            ConfirmAction::StorageUninstall { game_id } => {
                if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                if self.prefix_job_for(&game_id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                self.storage_busy = Some(format!("uninstall:{game_id}"));
                self.jobs.storage_uninstall(game_id, self.library.clone());
            }
            ConfirmAction::StorageArchive { game_id } => {
                if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                if self.prefix_job_for(&game_id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                self.storage_busy = Some(format!("archive:{game_id}"));
                self.jobs.storage_archive(game_id, self.library.clone());
            }
            ConfirmAction::StorageRestore { archive_id } => {
                let game_id = self.storage.as_ref().and_then(|report| {
                    report
                        .archives
                        .iter()
                        .find(|record| record.id == archive_id)
                        .map(|record| record.game_id.clone())
                });
                if let Some(game_id) = game_id {
                    if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                        self.toast(tr("detail.playingNow"), true);
                        return;
                    }
                    if self.prefix_job_for(&game_id) {
                        self.toast(tr("common.gameBusy").to_string(), true);
                        return;
                    }
                }
                self.storage_busy = Some(format!("restore:{archive_id}"));
                self.jobs.storage_restore(archive_id, self.library.clone());
            }
            ConfirmAction::StorageBtrfs {
                game_id,
                path,
                estimated_saved: _,
            } => {
                if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                if self.prefix_job_for(&game_id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                self.storage_busy = Some(format!("btrfs:{game_id}"));
                self.jobs
                    .storage_compress(game_id, path.display().to_string());
            }
            ConfirmAction::CrashFix {
                game_id,
                crash_id,
                proposal,
            } => {
                if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                    self.toast(tr("crash.closeGame"), true);
                    return;
                }
                if self.storage_job_for(&game_id) || self.prefix_jobs.contains_key(&game_id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                let label = proposal.id.clone();
                let Some(token) = self.start_prefix_job(&game_id, PrefixJobKind::CrashFix, label)
                else {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                };
                self.crash_state.busy = self.crash_job_label(&game_id);
                self.crash_state.error = None;
                self.modal = Some(Modal::CrashDoctor);
                self.jobs
                    .crash_apply_fix(game_id, crash_id, proposal, self.library.clone(), token);
            }
            ConfirmAction::CrashUndo { game_id, fix_id } => {
                if self.running.contains_key(&game_id) || self.launching.contains(&game_id) {
                    self.toast(tr("crash.closeGame"), true);
                    return;
                }
                if self.storage_job_for(&game_id) || self.prefix_jobs.contains_key(&game_id) {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                }
                let Some(token) =
                    self.start_prefix_job(&game_id, PrefixJobKind::CrashUndo, fix_id.clone())
                else {
                    self.toast(tr("common.gameBusy").to_string(), true);
                    return;
                };
                self.crash_state.busy = self.crash_job_label(&game_id);
                self.crash_state.error = None;
                self.modal = Some(Modal::CrashDoctor);
                self.jobs
                    .crash_undo_fix(game_id, fix_id, self.library.clone(), token);
            }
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
            ConfirmAction::DeleteTheme(id) => {
                if self.delete_custom_theme(&id) {
                    self.toast(tr("theme.deleted"), false);
                }
            }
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
                // La confirmation peut venir de la modale des réglages du jeu :
                // on la restaure pour continuer l'édition une fois la tâche
                // lancée.
                self.modal = self.return_modal.take().map(|previous| *previous);
                if let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.game_id == game_id
                {
                    form.saves.busy = true;
                }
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
        let job_key = extra_providers::install_job_key(&record.key);
        self.provider_updates.remove(&job_key);
        self.provider_covers_asked.remove(&job_key);
        self.provider_progress.remove(&job_key);
        self.provider_rates.remove(&job_key);
        self.mark_dirty();
        // Écriture immédiate : une fermeture rapide ne doit pas ressusciter la
        // fiche supprimée.
        self.save_background();
        self.toast(tr("toast.removed"), false);
    }

    // -----------------------------------------------------------------------
    // Fichiers (sélecteur intégré)
    // -----------------------------------------------------------------------

    /// Ouvre le sélecteur natif du bureau (kdialog KDE, zenity en secours) ;
    /// le sélecteur intégré reste le repli quand aucun dialogue n'existe.
    pub fn open_pick_file(&mut self, purpose: PickPurpose, start: Option<PathBuf>) {
        let default_dir = Self::picker_start_dir(start.as_deref());
        if crate::native_dialog::available() {
            let request = crate::native_dialog::Request::for_purpose(&purpose, default_dir.clone());
            self.jobs.spawn(move |jobs| {
                let result = crate::native_dialog::pick(&request);
                jobs.send(BackendEvent::NativePick {
                    purpose,
                    result,
                    start: default_dir,
                });
            });
            return;
        }
        self.open_picker_builtin(purpose, start);
    }

    fn picker_start_dir(start: Option<&Path>) -> PathBuf {
        start
            .filter(|path| path.is_dir())
            .map(Path::to_path_buf)
            .or_else(|| {
                start
                    .and_then(|path| path.parent().map(Path::to_path_buf))
                    .filter(|path| path.is_dir())
            })
            .or_else(|| config::home_dir().is_dir().then(config::home_dir))
            .unwrap_or_else(|| PathBuf::from("/"))
    }

    fn open_picker_builtin(&mut self, purpose: PickPurpose, start: Option<PathBuf>) {
        // Un sélecteur ouvert depuis un formulaire (ajout, édition) le met de
        // côté pour le restaurer tel quel à la validation ou à l'annulation.
        if self.modal.is_some()
            && !matches!(self.modal, Some(Modal::PickFile(_)))
            && let Some(previous) = self.modal.take()
        {
            self.return_modal = Some(Box::new(previous));
        }
        let mut picker = FilePicker {
            purpose,
            dir: Self::picker_start_dir(start.as_deref()),
            entries: Vec::new(),
            selected: None,
            error: None,
            show_hidden: false,
            scroll: 0,
        };
        refresh_picker_entries(&mut picker);
        self.modal = Some(Modal::PickFile(picker));
    }

    fn on_native_pick(
        &mut self,
        purpose: PickPurpose,
        result: Result<Option<PathBuf>, String>,
        start: PathBuf,
    ) {
        match result {
            Ok(Some(path)) => self.finish_picked_path(purpose, path),
            Ok(None) => {}
            // Dialogue natif indisponible ou en échec : on garde le sélecteur
            // intégré au lieu de perdre l'action.
            Err(_) => self.open_picker_builtin(purpose, Some(start)),
        }
    }

    fn finish_picked_path(&mut self, purpose: PickPurpose, path: PathBuf) {
        match purpose {
            PickPurpose::Artwork { game_id, kind } => {
                // Depuis « Personnaliser », la modale reste ouverte derrière
                // le sélecteur d'image ; depuis la fiche, on la ferme.
                if !matches!(self.modal, Some(Modal::Customize(_))) {
                    self.modal = None;
                }
                self.apply_artwork_path(&game_id, kind, path);
            }
            PickPurpose::Exe(target) | PickPurpose::Folder(target) => {
                self.apply_picked_path(target, path.display().to_string());
            }
        }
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
        self.finish_picked_path(purpose, path);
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
                    form.dlls = None;
                    form.dlls_loading = false;
                }
                // Comme `dll-pick` dans Tauri : changer de dossier relance
                // aussitôt l'analyse des DLL.
                if !self.demo {
                    self.edit_scan_dlls();
                }
            }
            PickTarget::EditSavePath => {
                if let Some(Modal::Edit(form)) = self.modal.as_ref() {
                    let game_id = form.game_id.clone();
                    self.edit_apply_save_path(&game_id, &value);
                }
            }
            PickTarget::SettingsSaveRoot => {
                self.library.settings.save_root = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
                self.mark_dirty();
                if matches!(self.modal, Some(Modal::Edit(_))) {
                    self.save_background();
                    self.edit_on_save_root_changed();
                }
                if self.health.is_some() {
                    self.run_health_check();
                }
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
            PickTarget::StorageMoveDir(game_id) => {
                self.request_storage_move(&game_id, Path::new(&value));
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
            PickTarget::ThemeImport => {
                let path = Path::new(&value);
                let result = match self.modal.as_mut() {
                    Some(Modal::ThemeEditor(state)) => state.import_file(path),
                    _ => Err(tr("theme.importTitle").to_string()),
                };
                match result {
                    Ok(()) => self.toast(tr("theme.imported"), false),
                    Err(error) => self.toast(&error, true),
                }
            }
            PickTarget::ThemeExportDir(filename) => {
                if let Some(Modal::ThemeExport(state)) = self.modal.as_mut() {
                    state.value = Path::new(&value).join(&filename).display().to_string();
                    state.error = None;
                }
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
                .filter(|ext| {
                    matches!(
                        ext.as_str(),
                        "png" | "jpg" | "jpeg" | "webp" | "gif" | "ico"
                    )
                })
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

    /// Fichiers déposés sur la fenêtre (glisser-déposer Wayland ou X11) :
    /// une image devient la jaquette (ou la bannière si la jaquette existe
    /// déjà) du jeu ouvert ; un exécutable ouvre l'ajout de jeu prérempli.
    pub fn handle_dropped_files(&mut self, paths: &[std::path::PathBuf]) -> bool {
        let mut handled = false;
        for path in paths {
            if path.is_dir() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.to_ascii_lowercase())
                .unwrap_or_default();
            let is_image = matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "ico"
            );
            if is_image {
                let Some(game_id) = self.detail.as_ref().map(|detail| detail.game_id.clone())
                else {
                    self.toast(tr("drop.openGameFirst"), true);
                    handled = true;
                    continue;
                };
                let kind = match self.library.get(&game_id) {
                    Some(game) if game.artwork.get(AssetKind::Cover).is_none() => AssetKind::Cover,
                    Some(game) if game.artwork.get(AssetKind::Hero).is_none() => AssetKind::Hero,
                    _ => AssetKind::Cover,
                };
                self.apply_artwork_path(&game_id, kind, path.clone());
                handled = true;
                continue;
            }
            let executable = ext == "exe"
                || ext == "appimage"
                || ext == "sh"
                || std::fs::metadata(path)
                    .map(|meta| {
                        use std::os::unix::fs::PermissionsExt;
                        meta.permissions().mode() & 0o111 != 0
                    })
                    .unwrap_or(false);
            if executable {
                self.modal = Some(Modal::Add(AddGameForm {
                    name: path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("")
                        .to_string(),
                    exe: path.display().to_string(),
                    args: self.library.settings.default_args.clone(),
                    error: None,
                    steam_hits: None,
                    steam_loading: false,
                    selected_app: None,
                    steam_preview: None,
                    preview_loading: false,
                }));
                handled = true;
                continue;
            }
            self.toast(tr("drop.unsupported"), true);
            handled = true;
        }
        handled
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
        // Lecture des manifestes hors du fil d'interface ; le résumé et la
        // fusion arrivent par `SteamManualImport` avec `report` vrai.
        self.jobs.steam_import_manual(true);
    }

    /// Vrai si le message ressemble à une panne réseau (mêmes motifs que
    /// Tauri : réseau, connexion, DNS, délai, passerelle, HTTP 5xx).
    pub fn is_network_error(message: &str) -> bool {
        let lower = message.to_lowercase();
        [
            "network",
            "fetch",
            "réseau",
            "reseau",
            "connexion",
            "connection",
            "connect",
            "dns",
            "timed out",
            "timeout",
            "service unavailable",
            "bad gateway",
            "gateway timeout",
            "http 5",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    }

    /// Signale une erreur de tâche de fond : un motif réseau allume le
    /// bandeau « Hors ligne ».
    pub fn note_backend_error(&mut self, error: &str) {
        if Self::is_network_error(error) {
            self.offline = true;
        }
    }

    /// Bouton « Réessayer » du bandeau hors ligne : efface l'état d'erreur et
    /// relance la requête de la vue courante.
    pub fn retry_network(&mut self) {
        self.offline = false;
        self.store_error = None;
        if self.demo {
            return;
        }
        match self.view {
            View::Store => self.refresh_store(),
            View::MyGames => self.sync_all_providers(),
            _ => {}
        }
    }

    pub fn sync_all_providers(&mut self) {
        let creds = credentials::load(&config::credentials_path()).unwrap_or_default();
        let configured = [
            (Provider::Epic, epic_bridge::is_logged_in()),
            (Provider::Gog, gog::GogAdapter::is_logged_in()),
            (
                Provider::Itch,
                creds
                    .itch_api_key
                    .as_deref()
                    .is_some_and(|key| !key.trim().is_empty()),
            ),
        ];
        self.begin_provider_sync(configured, creds);
    }

    /// Démarre la synchronisation des boutiques configurées. Comme la version
    /// Tauri, « Tout synchroniser » ne relance qu'Epic, GOG et itch.io :
    /// l'import Steam reste réservé au bouton « Importer de Steam » et à
    /// l'import automatique quand le réglage `steam_auto_import` est coché.
    fn begin_provider_sync(
        &mut self,
        configured: [(Provider, bool); 3],
        creds: quark::providers::credentials::Credentials,
    ) {
        if self.syncing {
            return;
        }
        self.syncing = true;
        self.provider_error = None;
        if !self.demo {
            self.provider_loading = true;
        }
        self.sync_errors.clear();
        let jobs: Vec<Provider> = configured
            .into_iter()
            .filter_map(|(provider, is_configured)| is_configured.then_some(provider))
            .collect();
        if jobs.is_empty() {
            self.syncing = false;
            self.provider_loading = false;
            if !self.sync_errors.is_empty() && self.library.provider_library.games.is_empty() {
                self.provider_error = Some(self.sync_errors.join(" · "));
            }
            if self.sync_errors.is_empty() {
                self.toast(tr("mygames.synced"), false);
            } else {
                self.toast(
                    tf(
                        "mygames.syncPartial",
                        &[("detail", &self.sync_errors.join(" · "))],
                    ),
                    true,
                );
            }
            return;
        }
        self.sync_pending = jobs.len();
        // Un seul instantané partagé par toutes les boutiques synchronisées
        // (au lieu d'un clone complet de la liste par boutique).
        let existing = Arc::new(self.library.provider_library.games.clone());
        for provider in jobs {
            self.jobs
                .provider_sync_shared(provider, Arc::clone(&existing), creds.clone());
        }
    }

    /// Décrémente le compteur de synchronisations en cours et conclut quand
    /// tout est terminé (message ou erreur, chargement terminé).
    fn finish_sync_pending(&mut self) {
        self.sync_pending = self.sync_pending.saturating_sub(1);
        if self.sync_pending > 0 {
            return;
        }
        self.syncing = false;
        self.provider_loading = false;
        if !self.sync_errors.is_empty() && self.library.provider_library.games.is_empty() {
            self.provider_error = Some(self.sync_errors.join(" · "));
        }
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
            // L'exécutable vient de l'édition de boutique ci-dessous : partir
            // d'un exe vide évite une édition locale automatique en double
            // qui resterait active après la désinstallation de la boutique.
            let mut game = Game::new(record.title.clone(), String::new());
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
            // WINEDLLOVERRIDES par défaut est conservé pour préremplir le
            // menu DLL overrides de la fiche du nouveau jeu.
            game.env = settings.default_env.clone();
            game.tabs = settings.default_tabs.clone();
            game.refresh_inherited(&settings);
            game.normalize_installations();
            if let Some(cover) = cover {
                game.artwork.set(AssetKind::Cover, cover);
            }
            if record.install_exe.is_some() || record.install_path.is_some() {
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
                    exe: record
                        .install_exe
                        .as_ref()
                        .map(|path| path.display().to_string())
                        .unwrap_or_default(),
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
        let language = self.library.settings.language.clone();
        let country = self.library.settings.country.clone();
        self.jobs.store_search(query, language, country);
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
                if let Some(error) = &refresh_error {
                    self.note_backend_error(error);
                }
                if snapshot.sections.is_empty() && refresh_error.is_some() {
                    self.store_error = refresh_error.clone();
                } else {
                    self.store = Some(snapshot);
                    self.store_rev = self.store_rev.wrapping_add(1);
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
                        let merged = backend::merge_provider_sync(
                            provider,
                            &self.library.provider_library.games,
                            synced,
                        );
                        self.library.provider_library.games = merged;
                        self.mark_dirty();
                    }
                    Err(error) => {
                        self.note_backend_error(&error);
                        self.sync_errors.push(format!("{label} : {error}"));
                    }
                }
                self.finish_sync_pending();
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
            BackendEvent::Doctor(report) => {
                self.doctor_loading = false;
                self.doctor = Some(report);
            }
            BackendEvent::UpdateChecked(result) => match result {
                Ok(release) => self.update_state = UpdateState::Latest(release),
                Err(error) => self.update_state = UpdateState::Error(error),
            },
            BackendEvent::Backups { game_id, result } => {
                if let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.game_id == game_id
                {
                    form.saves.busy = false;
                    form.saves.entries = Some(result.clone());
                }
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
                let edit_error = if let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.game_id == game_id
                {
                    form.saves.busy = false;
                    if let Ok(text) = &result {
                        form.saves.preview = text.clone();
                    }
                    result.as_ref().err().cloned()
                } else {
                    None
                };
                if let Some(error) = edit_error {
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
                }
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
                if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                    form.saves.busy = false;
                }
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
                if let Some(Modal::Edit(form)) = self.modal.as_mut()
                    && form.game_id == game_id
                {
                    if let Some(list) = &backups {
                        form.saves.entries = Some(Ok(list.clone()));
                    }
                    form.saves.busy = false;
                    if !created && !error {
                        form.saves.preview = message.clone();
                    }
                }
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.backups_loading = false;
                    if let Some(list) = backups {
                        detail.backups = Some(Ok(list));
                    }
                }
                let edit_open = matches!(self.modal.as_ref(), Some(Modal::Edit(form)) if form.game_id == game_id);
                if edit_open {
                    if created {
                        let text = if error {
                            format!("{} : {message}", tr("toast.error"))
                        } else {
                            tr("saves.backupDone").to_string()
                        };
                        self.toast(text, error);
                    } else if error {
                        self.toast(format!("{} : {message}", tr("toast.error")), true);
                    } else {
                        self.toast(tr("saves.restored"), false);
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
                if !edit_open {
                    self.toast(message, error);
                }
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
                signal,
                stopped_by_user,
                needs_backup,
            } => {
                self.launching.remove(&game_id);
                let running = self.running.remove(&game_id);
                let name = running
                    .as_ref()
                    .map(|run| run.name.clone())
                    .or_else(|| self.library.get(&game_id).map(|game| game.name.clone()))
                    .unwrap_or_default();
                let crash_game = self
                    .library
                    .get(&game_id)
                    .filter(|game| should_capture_crash(self.demo, game))
                    .cloned();
                let crash_settings = self.library.settings.clone();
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
                self.save_background();
                // Crash Doctor : la capture (lecture du journal, analyse) tourne
                // hors fil UI ; l'événement CrashSessionRecorded ouvre le
                // diagnostic si besoin. Un arrêt demandé n'est jamais compté
                // comme crash.
                if let Some(game) = crash_game {
                    self.jobs.crash_record_session(
                        game_id.clone(),
                        game,
                        crash_settings,
                        code,
                        signal,
                        secs,
                        stopped_by_user,
                        config::now_ts(),
                    );
                }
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
                    Ok(()) => {
                        self.toast(tr("pv.toolDone"), false);
                        if self.health.is_some() {
                            self.run_health_check();
                        }
                    }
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
            BackendEvent::SteamManualImport { result, report } => {
                match result {
                    Ok((installed, playtimes)) => {
                        let fusion = backend::import_steam_installed_with(
                            &mut self.library,
                            &installed,
                            &playtimes,
                            false,
                        );
                        if fusion.changed() {
                            self.mark_dirty();
                        }
                        if report {
                            if fusion.found == 0 {
                                self.toast(tr("pv.noSteam"), false);
                            } else {
                                let count = fusion.added + fusion.updated;
                                if count == 0 {
                                    self.toast(tr("pv.already"), false);
                                } else {
                                    self.toast(
                                        tf("pv.imported", &[("n", &count.to_string())]),
                                        false,
                                    );
                                }
                            }
                        }
                    }
                    Err(error) => {
                        self.note_backend_error(&error);
                        if report {
                            self.toast(error, true);
                        } else {
                            self.sync_errors.push(format!("Steam : {error}"));
                        }
                    }
                }
                if !report {
                    self.finish_sync_pending();
                }
            }
            BackendEvent::SaveFailed(error) => {
                // La sauvegarde asynchrone a échoué : on reprogramme un essai
                // et on prévient une seule fois, comme avant.
                self.dirty = true;
                if self.dirty_since.is_none() {
                    self.dirty_since = Some(Instant::now());
                }
                if !self.save_failed {
                    self.save_failed = true;
                    self.toast(format!("{} : {error}", tr("toast.error")), true);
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
                    self.runtimes_loaded = true;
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
            BackendEvent::NativePick {
                purpose,
                result,
                start,
            } => self.on_native_pick(purpose, result, start),
            BackendEvent::Extra(event) => self.handle_extra(event),
        }
        // Un import ou une synchronisation peut remplir la bibliothèque ou
        // supprimer le jeu affiché : la sélection suit comme Tauri.
        self.ensure_library_selection(None);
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
        if let Some(due) = self.lib_query_due
            && Instant::now() >= due
        {
            self.apply_lib_query();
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

    /// Signature des données qui déterminent le tri de l'accueil. O(1) :
    /// `library_rev` est incrémenté par `mark_dirty` à chaque changement de la
    /// bibliothèque ; seuls le tri et la taille (filet de sécurité pour les
    /// mutations directes des tests) sont ajoutés.
    fn home_sorted_signature(&self) -> u64 {
        let mut hash = Fnv::new();
        hash.u64(self.library_rev);
        hash.u64(self.library.games.len() as u64);
        hash.u8(match self.library.settings.home_sort {
            HomeSort::Recent => 0,
            HomeSort::Added => 1,
            HomeSort::Playtime => 2,
            HomeSort::Favorites => 3,
        });
        hash.finish()
    }

    /// Jeux triés selon le tri du carrousel (`home_sort`), comme Tauri.
    /// L'ordre est mémorisé tant que la bibliothèque et le tri ne changent pas.
    pub fn sorted_home_games(&self) -> Vec<&Game> {
        let signature = self.home_sorted_signature();
        let cached = self
            .home_sorted_cache
            .borrow()
            .as_ref()
            .filter(|(cached, _)| *cached == signature)
            .map(|(_, order)| order.clone());
        let order = match cached {
            Some(order) => order,
            None => {
                let games = &self.library.games;
                let mut order: Vec<usize> = (0..games.len()).collect();
                let lower: Vec<String> =
                    games.iter().map(|game| game.name.to_lowercase()).collect();
                let by_name = |a: usize, b: usize| lower[a].cmp(&lower[b]);
                match self.library.settings.home_sort {
                    HomeSort::Recent => order.sort_by(|&a, &b| {
                        games[b]
                            .last_played
                            .unwrap_or(0)
                            .cmp(&games[a].last_played.unwrap_or(0))
                            .then_with(|| by_name(a, b))
                    }),
                    HomeSort::Added => order.sort_by(|&a, &b| {
                        games[b]
                            .added_at
                            .cmp(&games[a].added_at)
                            .then_with(|| by_name(a, b))
                    }),
                    HomeSort::Playtime => order.sort_by(|&a, &b| {
                        games[b]
                            .playtime_secs
                            .cmp(&games[a].playtime_secs)
                            .then_with(|| by_name(a, b))
                    }),
                    HomeSort::Favorites => order.sort_by(|&a, &b| {
                        games[b]
                            .favorite
                            .cmp(&games[a].favorite)
                            .then_with(|| {
                                games[b]
                                    .last_played
                                    .unwrap_or(0)
                                    .cmp(&games[a].last_played.unwrap_or(0))
                            })
                            .then_with(|| by_name(a, b))
                    }),
                }
                self.home_sorted_cache
                    .replace(Some((signature, order.clone())));
                order
            }
        };
        order
            .into_iter()
            .filter_map(|index| self.library.games.get(index))
            .collect()
    }

    /// Rails de l'accueil, calculés une seule fois par révision de la
    /// bibliothèque et par tri : bannière, « Continuer », « Favoris » et
    /// « À jouer ». Les identifiants sont prêtés sans recopier les fiches.
    pub fn home_rails_rc(&self) -> std::rc::Rc<HomeRails> {
        let signature = self.home_sorted_signature();
        if let Some((cached, rails)) = self.home_rails_cache.borrow().as_ref()
            && *cached == signature
        {
            return std::rc::Rc::clone(rails);
        }
        let hero_ids: Vec<String> = self
            .hero_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect();
        let sorted: Vec<String> = self
            .sorted_home_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect();
        let mut recent: Vec<(Option<i64>, String)> = sorted
            .iter()
            .filter_map(|id| self.library.get(id))
            .filter(|game| game.last_played.is_some())
            .map(|game| (game.last_played, game.id.clone()))
            .collect();
        recent.sort_by_key(|(last_played, _)| std::cmp::Reverse(*last_played));
        let recent: Vec<String> = recent.into_iter().map(|(_, id)| id).collect();
        let favorites: Vec<String> = sorted
            .iter()
            .filter(|id| self.library.get(id).is_some_and(|game| game.favorite))
            .cloned()
            .collect();
        let backlog: Vec<String> = sorted
            .iter()
            .filter(|id| {
                self.library
                    .get(id)
                    .is_some_and(|game| game.status == GameStatus::Backlog)
            })
            .cloned()
            .collect();
        let rails = std::rc::Rc::new(HomeRails {
            hero_ids,
            recent,
            favorites,
            backlog,
        });
        self.home_rails_cache
            .replace(Some((signature, std::rc::Rc::clone(&rails))));
        rails
    }

    /// Jeux du carrousel : les six premiers triés ayant une illustration
    /// (`heroUrl || coverUrl`). Sans aucune illustration, Tauri retombe sur le
    /// premier jeu trié (bannière avec monogramme), donc sans pagination.
    pub fn hero_games(&self) -> Vec<&Game> {
        let sorted = self.sorted_home_games();
        let mut with_art: Vec<&Game> = sorted
            .iter()
            .copied()
            .filter(|game| {
                game.artwork.get(AssetKind::Hero).is_some()
                    || game.artwork.get(AssetKind::Cover).is_some()
            })
            .collect();
        if with_art.is_empty() {
            return sorted.into_iter().take(1).collect();
        }
        with_art.truncate(HomeSort::CAROUSEL);
        with_art
    }

    /// Signature des données qui déterminent le filtrage et le tri de la
    /// bibliothèque. O(1) par révision : `library_rev` couvre les fiches, et
    /// seuls la recherche, les filtres et le tri (petits champs) sont hachés.
    fn filtered_signature(&self) -> u64 {
        let mut hash = Fnv::new();
        hash.u64(self.library_rev);
        hash.str(&self.lib_query_applied);
        hash.u8(match self.library.settings.library_sort {
            LibrarySort::Name => 0,
            LibrarySort::Recent => 1,
            LibrarySort::Added => 2,
            LibrarySort::Playtime => 3,
            LibrarySort::Favorites => 4,
        });
        match self.lib_filters.status {
            Some(status) => {
                hash.u8(1);
                hash.str(status_key(status));
            }
            None => hash.u8(0),
        }
        hash.str(&self.lib_filters.genre);
        hash.str(&self.lib_filters.tag);
        hash.bool(self.lib_filters.fav);
        hash.u64(self.library.games.len() as u64);
        hash.finish()
    }

    /// Jeux filtrés (filtres combinables + recherche normalisée) et triés
    /// exactement comme la version Tauri (`filtered()` de library.js).
    /// Le résultat est mémorisé tant que la bibliothèque, les filtres, la
    /// recherche et le tri ne changent pas.
    pub fn filtered_games(&self) -> Vec<&Game> {
        let signature = self.filtered_signature();
        let cached = self
            .filtered_cache
            .borrow()
            .as_ref()
            .filter(|(cached, _)| *cached == signature)
            .map(|(_, order)| order.clone());
        let order = match cached {
            Some(order) => order,
            None => {
                let query = normalize_search(self.lib_query_applied.trim());
                let games = &self.library.games;
                let mut haystack = String::new();
                let mut order: Vec<usize> = games
                    .iter()
                    .enumerate()
                    .filter(|(_, game)| self.lib_filters.matches(game))
                    .filter(|(_, game)| {
                        if query.is_empty() {
                            return true;
                        }
                        // Chaîne unique nom + développeur + tags + genres, comme
                        // `[g.name, g.developer, ...g.tags, ...g.genres].join(" ")`,
                        // normalisée directement dans un tampon réutilisé.
                        haystack.clear();
                        let parts = [game.name.as_str(), game.developer.as_str()]
                            .into_iter()
                            .chain(game.tags.iter().map(String::as_str))
                            .chain(game.genres.iter().map(String::as_str));
                        for (position, part) in parts.enumerate() {
                            if position > 0 {
                                haystack.push(' ');
                            }
                            push_normalized_search(part, &mut haystack);
                        }
                        haystack.contains(&query)
                    })
                    .map(|(index, _)| index)
                    .collect();
                match self.library.settings.library_sort {
                    LibrarySort::Name => {
                        let mut keys: Vec<(usize, String, String)> = order
                            .iter()
                            .map(|&index| {
                                let name = &games[index].name;
                                (index, normalize_search(name), name.to_lowercase())
                            })
                            .collect();
                        keys.sort_by(|a, b| {
                            a.1.cmp(&b.1)
                                .then_with(|| a.2.cmp(&b.2))
                                .then_with(|| games[a.0].name.cmp(&games[b.0].name))
                        });
                        order = keys.into_iter().map(|(index, _, _)| index).collect();
                    }
                    LibrarySort::Recent => order.sort_by(|&a, &b| {
                        games[b]
                            .last_played
                            .unwrap_or(0)
                            .cmp(&games[a].last_played.unwrap_or(0))
                    }),
                    LibrarySort::Added => {
                        order.sort_by(|&a, &b| games[b].added_at.cmp(&games[a].added_at))
                    }
                    LibrarySort::Playtime => {
                        order.sort_by(|&a, &b| games[b].playtime_secs.cmp(&games[a].playtime_secs))
                    }
                    LibrarySort::Favorites => order.sort_by(|&a, &b| {
                        games[b].favorite.cmp(&games[a].favorite).then_with(|| {
                            games[b]
                                .last_played
                                .unwrap_or(0)
                                .cmp(&games[a].last_played.unwrap_or(0))
                        })
                    }),
                }
                self.filtered_cache
                    .replace(Some((signature, order.clone())));
                order
            }
        };
        order
            .into_iter()
            .filter_map(|index| self.library.games.get(index))
            .collect()
    }

    /// Signature des données qui déterminent la liste « Mes jeux ». O(1) par
    /// révision ; la taille des fiches de boutique sert de filet de sécurité.
    fn mygames_signature(&self, query: &str) -> u64 {
        let mut hash = Fnv::new();
        hash.u64(self.library_rev);
        hash.str(query);
        hash.u8(self.mygames_providers);
        hash.u8(match self.mygames_filter {
            MyGamesFilter::All => 0,
            MyGamesFilter::Installed => 1,
            MyGamesFilter::Missing => 2,
        });
        hash.u8(match self.mygames_sort {
            MyGamesSort::Title => 0,
            MyGamesSort::Installed => 1,
            MyGamesSort::Synced => 2,
        });
        hash.u64(self.library.provider_library.games.len() as u64);
        hash.finish()
    }

    /// Jeux de boutique filtrés et triés pour « Mes jeux » (indices dans
    /// `provider_library.games`). La liste complète n'est recalculée que
    /// lorsque la recherche, les filtres, le tri ou les jeux changent ; la vue
    /// affiche tous les jeux d'un seul tenant.
    pub fn mygames_order(&self) -> Vec<usize> {
        let query = normalize_search(self.mygames_query.trim());
        let signature = self.mygames_signature(&query);
        {
            let cache = self.mygames_cache.borrow();
            if let Some((cached, order)) = cache.as_ref()
                && *cached == signature
            {
                return order.clone();
            }
        }
        let records = &self.library.provider_library.games;
        let mask = self.mygames_providers;
        let provider_matches = |provider: Provider| {
            if mask == 0 {
                return true;
            }
            let bit = match provider {
                Provider::Epic => 1,
                Provider::Gog => 2,
                Provider::Itch => 4,
                Provider::Steam => 0,
            };
            bit != 0 && mask & bit != 0
        };
        let mut haystack = String::new();
        let mut keys: Vec<(usize, String, String)> = records
            .iter()
            .enumerate()
            .filter(|(_, record)| provider_matches(record.key.provider))
            .filter(|(_, record)| match self.mygames_filter {
                MyGamesFilter::All => true,
                MyGamesFilter::Installed => record.install_state == InstallState::Installed,
                MyGamesFilter::Missing => record.install_state != InstallState::Installed,
            })
            .filter(|(_, record)| {
                if query.is_empty() {
                    return true;
                }
                // Même chaîne que `format!("{} {} {}", titre, boutique, id)`,
                // normalisée sans allocation intermédiaire.
                haystack.clear();
                push_normalized_search(&record.title, &mut haystack);
                haystack.push(' ');
                push_normalized_search(backend::provider_label(record.key.provider), &mut haystack);
                haystack.push(' ');
                push_normalized_search(&record.key.product_id, &mut haystack);
                haystack.contains(&query)
            })
            .map(|(index, record)| {
                (
                    index,
                    normalize_search(&record.title),
                    record.title.to_lowercase(),
                )
            })
            .collect();
        let compare_titles = |a: &(usize, String, String), b: &(usize, String, String)| {
            a.1.cmp(&b.1)
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| records[a.0].title.cmp(&records[b.0].title))
                .then_with(|| {
                    records[a.0]
                        .key
                        .product_id
                        .cmp(&records[b.0].key.product_id)
                })
        };
        match self.mygames_sort {
            MyGamesSort::Title => keys.sort_by(compare_titles),
            MyGamesSort::Installed => keys.sort_by(|a, b| {
                let a_installed = records[a.0].install_state == InstallState::Installed;
                let b_installed = records[b.0].install_state == InstallState::Installed;
                b_installed
                    .cmp(&a_installed)
                    .then_with(|| compare_titles(a, b))
            }),
            MyGamesSort::Synced => keys.sort_by(|a, b| {
                records[b.0]
                    .last_synced
                    .unwrap_or(0)
                    .cmp(&records[a.0].last_synced.unwrap_or(0))
                    .then_with(|| compare_titles(a, b))
            }),
        }
        let order: Vec<usize> = keys.into_iter().map(|(index, _, _)| index).collect();
        self.mygames_cache.replace(Some((signature, order.clone())));
        order
    }

    /// Clé de cache de la liste groupée : filtres, tri, groupement, groupes
    /// repliés et révision de la bibliothèque.
    fn library_entries_signature(&self) -> u64 {
        let mut hash = Fnv::new();
        hash.u64(self.filtered_signature());
        hash.u8(match self.library.settings.group_by {
            GroupBy::None => 0,
            GroupBy::Status => 1,
            GroupBy::Store => 2,
            GroupBy::Genre => 3,
            GroupBy::Year => 4,
        });
        let mut collapsed: Vec<&str> = self.lib_collapsed.iter().map(String::as_str).collect();
        collapsed.sort_unstable();
        for key in collapsed {
            hash.str(key);
        }
        hash.finish()
    }

    /// Entrées de la liste groupée (en-têtes + lignes, groupes repliés
    /// exclus), dans l'ordre d'affichage Tauri. Partagées sans copie : la vue
    /// les parcourt à chaque image sans reconstruire les groupes.
    pub fn library_entries_rc(&self) -> std::rc::Rc<Vec<LibEntry>> {
        let signature = self.library_entries_signature();
        if let Some((cached, entries)) = self.library_entries_cache.borrow().as_ref()
            && *cached == signature
        {
            return std::rc::Rc::clone(entries);
        }
        let entries = std::rc::Rc::new(self.build_library_entries());
        self.library_entries_cache
            .replace(Some((signature, std::rc::Rc::clone(&entries))));
        entries
    }

    /// Entrées de la liste groupée (copie possédée, pour les tests et les
    /// appelants qui modifient le résultat).
    pub fn library_entries(&self) -> Vec<LibEntry> {
        (*self.library_entries_rc()).clone()
    }

    fn build_library_entries(&self) -> Vec<LibEntry> {
        let games = self.filtered_games();
        let group_by = self.library.settings.group_by;
        if group_by == GroupBy::None {
            return games
                .into_iter()
                .map(|game| LibEntry::Row {
                    game_id: game.id.clone(),
                })
                .collect();
        }
        struct Group {
            key: String,
            label: String,
            count: usize,
            color: Option<(u8, u8, u8)>,
            dot: bool,
            ids: Vec<String>,
        }
        let mut groups: Vec<Group> = Vec::new();
        for game in games {
            let (key, label, color, dot) = match group_by {
                GroupBy::Status => (
                    status_key(game.status).to_string(),
                    status_label(game.status),
                    (game.status != GameStatus::None).then(|| game.status.color()),
                    game.status != GameStatus::None,
                ),
                GroupBy::Store => {
                    let label = source_label(game);
                    (label.clone(), label, None, false)
                }
                GroupBy::Genre => {
                    let label = game
                        .genres
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "—".to_string());
                    (label.clone(), label, None, false)
                }
                GroupBy::Year => {
                    let label = year_group_label(&game.released);
                    (label.clone(), label, None, false)
                }
                GroupBy::None => unreachable!(),
            };
            if let Some(group) = groups.iter_mut().find(|group| group.key == key) {
                group.count += 1;
                group.ids.push(game.id.clone());
            } else {
                groups.push(Group {
                    key,
                    label,
                    count: 1,
                    color,
                    dot,
                    ids: vec![game.id.clone()],
                });
            }
        }
        match group_by {
            GroupBy::Status => groups.sort_by_key(|group| {
                ST_ORDER
                    .iter()
                    .position(|status| status_key(*status) == group.key)
                    .unwrap_or(usize::MAX)
            }),
            GroupBy::Year => groups.sort_by(|a, b| b.key.cmp(&a.key)),
            _ => groups.sort_by(|a, b| locale_compare(&a.key, &b.key)),
        }
        let mut entries = Vec::new();
        for group in groups {
            let collapsed = self.lib_collapsed.contains(&group.key);
            entries.push(LibEntry::Group {
                key: group.key,
                label: group.label,
                count: group.count,
                color: group.color,
                dot: group.dot,
                collapsed,
            });
            if !collapsed {
                for game_id in group.ids {
                    entries.push(LibEntry::Row { game_id });
                }
            }
        }
        entries
    }

    /// Genres et tags uniques de la bibliothèque, triés (contenu du popover
    /// de filtres).
    pub fn library_filter_choices(&self) -> (Vec<String>, Vec<String>) {
        let mut genres: Vec<String> = self
            .library
            .games
            .iter()
            .flat_map(|game| game.genres.iter().cloned())
            .collect();
        genres.sort();
        genres.dedup();
        let mut tags: Vec<String> = self
            .library
            .games
            .iter()
            .flat_map(|game| game.tags.iter().cloned())
            .collect();
        tags.sort();
        tags.dedup();
        (genres, tags)
    }

    /// La frappe dans la recherche de la bibliothèque est différée de 90 ms
    /// comme dans Tauri ; la liste reste sur l'ancien filtre en attendant.
    pub fn on_lib_query_changed(&mut self) {
        self.lib_query_due = Some(Instant::now() + Duration::from_millis(90));
    }

    /// Applique la recherche différée. Comme `renderList` Tauri, la position
    /// de défilement de la liste est conservée (le navigateur la borne seul).
    pub fn apply_lib_query(&mut self) {
        self.lib_query_due = None;
        if self.lib_query_applied != self.lib_query {
            self.lib_query_applied = self.lib_query.clone();
        }
    }

    pub fn clear_library_search(&mut self) {
        self.lib_query.clear();
        self.lib_query_applied.clear();
        self.lib_query_due = None;
    }

    // -----------------------------------------------------------------------
    // Sélecteurs « Trier par » / « Regrouper par » (qpick Tauri)
    // -----------------------------------------------------------------------

    pub const LIB_PICKER_LEN: usize = 5;

    /// Ferme le sélecteur et efface son état d'appui, de survol et de glisser.
    pub fn close_lib_picker(&mut self) {
        self.lib_picker = None;
        self.lib_picker_held = false;
        self.lib_picker_hot = None;
        self.lib_picker_moved = false;
    }

    /// Index de l'option actuellement configurée pour ce sélecteur.
    pub fn lib_picker_current(&self, picker: LibPicker) -> usize {
        match picker {
            LibPicker::Sort => LIB_SORT_ORDER
                .iter()
                .position(|sort| *sort == self.library.settings.library_sort)
                .unwrap_or(0),
            LibPicker::Group => GroupBy::ALL
                .iter()
                .position(|group| *group == self.library.settings.group_by)
                .unwrap_or(0),
        }
    }

    /// Appui sur un bouton de sélecteur, comme `pointerdown` sur `.qpick-btn` :
    /// rouvre sur la même cible pour la refermer, sinon ferme l'autre sélecteur
    /// ou le popover de filtres et ouvre celui-ci avec l'option courante
    /// surlignée. Le menu reste ouvert tant que le bouton n'est pas relâché.
    pub fn press_lib_picker(&mut self, picker: LibPicker, x: f32, y: f32) -> bool {
        if self.lib_picker == Some(picker) {
            self.close_lib_picker();
            return false;
        }
        self.close_lib_picker();
        self.lib_filter_open = false;
        self.lib_picker = Some(picker);
        self.lib_picker_held = true;
        self.lib_picker_moved = false;
        self.lib_picker_press = (x, y);
        self.lib_picker_hot = Some(self.lib_picker_current(picker));
        true
    }

    /// Mouvement du pointeur pendant l'appui : au-delà de 6 px, le geste
    /// devient un glisser ; l'option survolée est surlignée.
    pub fn move_lib_picker(&mut self, x: f32, y: f32, hovered_option: Option<usize>) {
        if !self.lib_picker_held {
            return;
        }
        let (sx, sy) = self.lib_picker_press;
        if (x - sx).hypot(y - sy) > 6.0 {
            self.lib_picker_moved = true;
        }
        if let Some(index) = hovered_option {
            self.lib_picker_hot = Some(index.min(Self::LIB_PICKER_LEN - 1));
        }
    }

    /// Relâchement après un appui : une option survolée est choisie ; un
    /// glisser sans option referme le menu ; un simple clic le laisse ouvert.
    pub fn release_lib_picker(&mut self, hovered_option: Option<usize>) -> bool {
        if !self.lib_picker_held {
            return false;
        }
        self.lib_picker_held = false;
        let Some(picker) = self.lib_picker else {
            self.close_lib_picker();
            return false;
        };
        if let Some(index) = hovered_option {
            self.commit_lib_picker(picker, index);
            return true;
        }
        if self.lib_picker_moved {
            self.close_lib_picker();
        }
        false
    }

    /// Clavier du sélecteur ouvert, comme le gestionnaire `keydown` Tauri :
    /// flèches (boucle), Début/Fin, Entrée/Espace valident, Tab referme.
    /// Échap est traité par `handle_global_keys`.
    pub fn lib_picker_key(&mut self, key: Key) -> bool {
        let Some(picker) = self.lib_picker else {
            return false;
        };
        let current = self
            .lib_picker_hot
            .unwrap_or_else(|| self.lib_picker_current(picker))
            .min(Self::LIB_PICKER_LEN - 1);
        match key {
            Key::Down => {
                self.lib_picker_hot = Some((current + 1) % Self::LIB_PICKER_LEN);
                self.lib_picker_held = false;
                true
            }
            Key::Up => {
                self.lib_picker_hot =
                    Some((current + Self::LIB_PICKER_LEN - 1) % Self::LIB_PICKER_LEN);
                self.lib_picker_held = false;
                true
            }
            Key::Home => {
                self.lib_picker_hot = Some(0);
                self.lib_picker_held = false;
                true
            }
            Key::End => {
                self.lib_picker_hot = Some(Self::LIB_PICKER_LEN - 1);
                self.lib_picker_held = false;
                true
            }
            Key::Enter | Key::Char(' ') => {
                self.commit_lib_picker(picker, current);
                true
            }
            Key::Tab => {
                self.close_lib_picker();
                true
            }
            _ => false,
        }
    }

    /// Valide l'option `index` du sélecteur (tri ou regroupement).
    pub fn commit_lib_picker(&mut self, picker: LibPicker, index: usize) {
        let index = index.min(Self::LIB_PICKER_LEN - 1);
        match picker {
            LibPicker::Sort => self.set_library_sort(LIB_SORT_ORDER[index]),
            LibPicker::Group => self.set_group_by(GroupBy::ALL[index]),
        }
    }

    pub fn set_library_sort(&mut self, sort: LibrarySort) {
        if self.library.settings.library_sort != sort {
            self.library.settings.library_sort = sort;
            self.mark_dirty();
            self.save_background();
        }
        self.close_lib_picker();
    }

    pub fn set_group_by(&mut self, group: GroupBy) {
        if self.library.settings.group_by != group {
            self.library.settings.group_by = group;
            self.mark_dirty();
            self.save_background();
        }
        self.close_lib_picker();
    }

    pub fn reset_library_filters(&mut self) {
        self.lib_filters.reset();
    }

    pub fn toggle_marked(&mut self, game_id: &str) {
        if !self.lib_marked.remove(game_id) {
            self.lib_marked.insert(game_id.to_string());
        }
    }

    pub fn mark_all_filtered(&mut self) {
        // Marque tous les jeux filtrés, même ceux des groupes repliés ;
        // l'ancre est le premier d'entre eux dans l'ordre affiché.
        let marked: HashSet<String> = self
            .filtered_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect();
        let anchor = self
            .library_display_order()
            .into_iter()
            .find(|id| marked.contains(id))
            .or_else(|| marked.iter().next().cloned());
        self.lib_select_anchor = anchor;
        self.lib_marked = marked;
    }

    /// Ordre réellement affiché dans la bibliothèque : la liste suit les
    /// groupes (et leurs sections repliées), la grille suit le tri filtré.
    pub fn library_display_order(&self) -> Vec<String> {
        if self.library.settings.view == quark::config::ViewMode::List
            && self.library.settings.group_by != GroupBy::None
        {
            return self
                .library_entries()
                .into_iter()
                .filter_map(|entry| match entry {
                    LibEntry::Row { game_id } => Some(game_id),
                    LibEntry::Group { .. } => None,
                })
                .collect();
        }
        self.filtered_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect()
    }

    pub fn clear_marked(&mut self) {
        self.lib_marked.clear();
        self.lib_select_anchor = None;
    }

    /// Sélectionne la plage entre l'ancre et `game_id` dans l'ordre filtré
    /// courant. `additive` (Ctrl+Maj+clic) ajoute la plage à la sélection
    /// existante ; sinon la plage remplace la sélection.
    pub fn select_library_range(&mut self, game_id: &str, additive: bool) {
        let order = self.library_display_order();
        let Some(target) = order.iter().position(|id| id == game_id) else {
            return;
        };
        let anchor = self
            .lib_select_anchor
            .as_deref()
            .and_then(|anchor| order.iter().position(|id| id == anchor));
        let Some(anchor) = anchor else {
            // Ancre absente (jeu filtré ou supprimé) : le clic devient l'ancre.
            self.lib_select_anchor = Some(game_id.to_string());
            if additive {
                self.lib_marked.insert(game_id.to_string());
            } else {
                self.lib_marked.clear();
                self.lib_marked.insert(game_id.to_string());
            }
            return;
        };
        let (start, end) = if anchor <= target {
            (anchor, target)
        } else {
            (target, anchor)
        };
        if additive {
            for id in &order[start..=end] {
                self.lib_marked.insert(id.clone());
            }
        } else {
            self.lib_marked = order[start..=end].iter().cloned().collect();
        }
    }

    /// Favori en lot : active si au moins un jeu marqué n'est pas favori.
    pub fn batch_favorite(&mut self) {
        let ids: Vec<String> = self.lib_marked.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        let enable = ids
            .iter()
            .any(|id| self.library.get(id).is_some_and(|game| !game.favorite));
        for id in &ids {
            if let Some(game) = self.library.get_mut(id) {
                game.favorite = enable;
            }
        }
        self.lib_marked.clear();
        self.lib_select_anchor = None;
        self.mark_dirty();
        self.save_background();
        self.toast(tr("toast.saved"), false);
    }

    pub fn open_batch_status_modal(&mut self) {
        let ids: Vec<String> = self.lib_marked.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        self.modal = Some(Modal::BatchStatus(ids));
    }

    pub fn batch_set_status(&mut self, status: GameStatus) {
        let ids: Vec<String> = self.lib_marked.iter().cloned().collect();
        for id in &ids {
            if let Some(game) = self.library.get_mut(id) {
                game.status = status;
            }
        }
        self.lib_marked.clear();
        self.lib_select_anchor = None;
        self.mark_dirty();
        self.save_background();
        self.toast(tr("toast.saved"), false);
    }

    pub fn open_batch_remove_confirm(&mut self) {
        let count = self.lib_marked.len();
        if count == 0 {
            return;
        }
        let ids: Vec<String> = self.lib_marked.iter().cloned().collect();
        self.request_confirm(ConfirmState {
            title: tr("batch.remove").to_string(),
            body: tf("batch.removeBody", &[("n", &count.to_string())]),
            confirm_label: tr("batch.remove").to_string(),
            danger: true,
            action: ConfirmAction::RemoveGames(ids),
        });
    }

    // -----------------------------------------------------------------------
    // Clic, double-clic, menu contextuel et sélection au clavier
    // -----------------------------------------------------------------------

    pub fn library_item_clicked(&mut self, game_id: &str, ctrl: bool, shift: bool) {
        if shift {
            self.select_library_range(game_id, ctrl);
            self.last_click = None;
            return;
        }
        if ctrl {
            self.toggle_marked(game_id);
            self.lib_select_anchor = Some(game_id.to_string());
            self.last_click = None;
            return;
        }
        self.lib_select_anchor = Some(game_id.to_string());
        let now = Instant::now();
        let double = self.last_click.as_ref().is_some_and(|(previous, at)| {
            previous == game_id && now.duration_since(*at) < Duration::from_millis(360)
        });
        if double {
            self.last_click = None;
            if self.detail.as_ref().map(|detail| detail.game_id.as_str()) != Some(game_id) {
                self.open_detail(game_id);
            }
            self.request_play_toggle(game_id);
            return;
        }
        self.last_click = Some((game_id.to_string(), now));
        // Comme `select()` Tauri : la fiche s'ouvre dès le premier clic, en
        // liste comme en grille, et remplace la grille.
        self.open_detail(game_id);
    }

    /// Annule le double-clic en attente (clic dans le vide de la grille).
    pub fn cancel_pending_library_open(&mut self) {
        self.last_click = None;
    }

    pub fn request_play_toggle(&mut self, game_id: &str) {
        if self.running.contains_key(game_id) {
            self.request_stop_game(game_id);
        } else {
            self.play_game(game_id);
        }
    }

    pub fn request_stop_game(&mut self, game_id: &str) {
        let stopping = self.running.get(game_id).is_some_and(|info| info.stopping);
        if stopping {
            return;
        }
        if let Some(game) = self.library.get(game_id).cloned() {
            self.request_confirm(ConfirmState {
                title: tr("detail.stop").to_string(),
                body: tf("detail.stopBody", &[("name", &game.name)]),
                confirm_label: tr("detail.stop").to_string(),
                danger: true,
                action: ConfirmAction::StopGame(game_id.to_string()),
            });
        }
    }

    pub fn confirm_remove_game(&mut self, game_id: &str) {
        if let Some(game) = self.library.get(game_id).cloned() {
            self.request_confirm(ConfirmState {
                title: tr("x.remove").to_string(),
                body: tf("detail.removeBody", &[("name", &game.name)]),
                confirm_label: tr("x.remove").to_string(),
                danger: true,
                action: ConfirmAction::RemoveGame(game_id.to_string()),
            });
        }
    }

    pub fn open_context_menu(&mut self, game_id: &str, x: f32, y: f32) {
        if self.library.get(game_id).is_none() {
            return;
        }
        if !self.lib_marked.contains(game_id) {
            self.lib_marked.clear();
            self.lib_select_anchor = Some(game_id.to_string());
        } else if self.lib_select_anchor.is_none() {
            self.lib_select_anchor = Some(game_id.to_string());
        }
        let changed = self.detail.as_ref().map(|detail| detail.game_id.as_str()) != Some(game_id);
        if changed {
            self.open_detail(game_id);
        }
        self.close_lib_picker();
        self.lib_filter_open = false;
        self.ctx_menu = Some(CtxMenu {
            game_id: game_id.to_string(),
            x,
            y,
            sub_open: false,
            logo_only: false,
        });
    }

    /// Clé de jeu de boutique à désinstaller pour une fiche Quark, si elle
    /// provient d'Epic ou GOG avec un identifiant produit.
    pub fn context_provider_key(&self, game_id: &str) -> Option<ProviderGameKey> {
        if let Some(record) = self
            .library
            .provider_library
            .games
            .iter()
            .find(|record| record.quark_game_id.as_deref() == Some(game_id))
        {
            // Seules les boutiques Epic et GOG savent désinstaller un jeu ;
            // un jeu Steam ou itch.io lié reste un simple « Retirer ».
            if matches!(record.key.provider, Provider::Epic | Provider::Gog)
                && !record.key.product_id.is_empty()
            {
                return Some(record.key.clone());
            }
        }
        let game = self.library.get(game_id)?;
        game.installations.iter().find_map(|installation| {
            let provider = installation.provider?;
            if !matches!(provider, Provider::Epic | Provider::Gog) {
                return None;
            }
            let product_id = installation.product_id.clone()?;
            Some(ProviderGameKey {
                provider,
                product_id,
            })
        })
    }

    pub fn game_folder_path(&self, game_id: &str) -> Option<PathBuf> {
        let game = self.library.get(game_id)?;
        Some(
            game.active_installation()
                .and_then(|installation| installation.path.clone())
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
                .or_else(|| {
                    let exe = game.exe_path();
                    exe.parent()
                        .filter(|parent| parent.is_dir())
                        .map(|parent| parent.to_path_buf())
                })
                .unwrap_or_else(|| game.prefix_path(&self.library.settings)),
        )
    }

    /// Menu contextuel du logo (clic droit sur le logo du héros) : comme
    /// `showLogoMenu` Tauri, il ne propose que « Redimensionner le logo ».
    pub fn open_logo_menu(&mut self, game_id: &str, x: f32, y: f32) {
        if self.library.get(game_id).is_none() {
            return;
        }
        self.ctx_menu = Some(CtxMenu {
            game_id: game_id.to_string(),
            x,
            y,
            sub_open: false,
            logo_only: true,
        });
    }

    pub fn open_logo_resize(&mut self, game_id: &str) {
        let value = self
            .library
            .get(game_id)
            .map(|game| f32::from(quark::config::clamp_logo_scale(game.logo_scale)))
            .unwrap_or(100.0);
        self.modal = Some(Modal::LogoResize(LogoResizeState {
            game_id: game_id.to_string(),
            value,
        }));
    }

    pub fn save_logo_scale(&mut self, game_id: &str, value: f32) {
        let scale = quark::config::clamp_logo_scale(value.round().clamp(0.0, 255.0) as u8);
        if let Some(game) = self.library.get_mut(game_id) {
            game.logo_scale = scale;
        }
        self.mark_dirty();
        self.save_background();
        self.modal = None;
        self.toast(tr("toast.saved"), false);
    }

    pub fn apply_context_action(&mut self, action: CtxAction) {
        let Some(menu) = self.ctx_menu.take() else {
            return;
        };
        let id = menu.game_id;
        match action {
            CtxAction::Play => self.request_play_toggle(&id),
            CtxAction::Settings => self.open_edit_modal(&id),
            CtxAction::Customize => self.open_customize_modal(&id),
            CtxAction::Log => {
                if self.detail.as_ref().map(|detail| detail.game_id.as_str()) != Some(id.as_str()) {
                    self.open_detail(&id);
                }
                self.set_detail_tab(GameTab::Log);
            }
            CtxAction::OpenFolder => {
                if let Some(path) = self.game_folder_path(&id) {
                    self.open_folder(&path);
                }
            }
            CtxAction::ToggleFavorite => {
                self.toggle_favorite(&id);
                self.save_background();
            }
            CtxAction::Status(status) => {
                if let Some(game) = self.library.get_mut(&id) {
                    game.status = status;
                }
                self.mark_dirty();
                self.save_background();
            }
            CtxAction::Remove => self.confirm_remove_game(&id),
            CtxAction::UninstallProvider(key) => {
                // Confirmation obligatoire avant de toucher aux fichiers,
                // comme `confirmUninstall` dans Tauri.
                let title = self
                    .library
                    .provider_library
                    .games
                    .iter()
                    .find(|record| record.key == key)
                    .map(|record| record.title.clone())
                    .or_else(|| self.library.get(&id).map(|game| game.name.clone()))
                    .unwrap_or_default();
                self.request_confirm(ConfirmState {
                    title: tr("pv.uninstall").to_string(),
                    body: tf("pv.uninstallBody", &[("name", &title)]),
                    confirm_label: tr("pv.uninstall").to_string(),
                    danger: true,
                    action: ConfirmAction::UninstallProvider(key),
                });
            }
            CtxAction::RemoveMarked => self.open_batch_remove_confirm(),
            CtxAction::LogoScale => self.open_logo_resize(&id),
        }
    }

    /// Amène une ligne de la bibliothèque dans la zone visible (flèches).
    pub fn reveal_library_id(&mut self, game_id: &str) {
        let row_h: f32 = self
            .theme()
            .row_h
            .unwrap_or(if self.library.settings.ui_compact {
                44.0
            } else {
                54.0
            });
        const GROUP_H: f32 = 36.0;
        let entries = self.library_entries();
        let mut offset = 0.0_f32;
        for entry in &entries {
            match entry {
                LibEntry::Group { .. } => offset += GROUP_H,
                LibEntry::Row { game_id: id } => {
                    if id == game_id {
                        let viewport = self.lib_list_viewport.max(60.0);
                        let top = offset;
                        let bottom = offset + row_h;
                        if top < self.scroll_library || bottom > self.scroll_library + viewport {
                            self.scroll_library = (top - 8.0).max(0.0);
                        }
                        return;
                    }
                    offset += row_h;
                }
            }
        }
    }

    /// Flèche haut/bas dans la liste : ouvre la fiche du jeu voisin et
    /// l'amène à l'écran.
    pub fn step_library_selection(&mut self, delta: i32) {
        let rows: Vec<String> = self
            .library_entries()
            .into_iter()
            .filter_map(|entry| match entry {
                LibEntry::Row { game_id } => Some(game_id),
                LibEntry::Group { .. } => None,
            })
            .collect();
        if rows.is_empty() {
            return;
        }
        let current = self.detail.as_ref().map(|detail| detail.game_id.clone());
        let index = current
            .as_ref()
            .and_then(|id| rows.iter().position(|row| row == id))
            .map(|index| index as i32)
            .unwrap_or(-1);
        let next = (index + delta).clamp(0, rows.len() as i32 - 1) as usize;
        let id = rows[next].clone();
        if current.as_deref() != Some(id.as_str()) {
            self.open_detail(&id);
        }
        self.reveal_library_id(&id);
    }

    /// Jeux du rail « Découvrir » : jeux de boutique non Steam, mélangés une
    /// fois par session (bouton shuffle pour changer). Le mélange n'est tiré
    /// qu'une fois et les enregistrements résolus sont mémorisés brièvement
    /// au lieu de reparcourir tous les jeux de boutique à chaque image.
    pub fn discover_games(&mut self) -> Vec<ProviderGame> {
        if self.home_discover.is_none() {
            let mut indices: Vec<usize> = self
                .library
                .provider_library
                .games
                .iter()
                .enumerate()
                .filter(|(_, record)| record.key.provider != Provider::Steam)
                .map(|(index, _)| index)
                .collect();
            if indices.is_empty() {
                self.home_discover_items = None;
                return Vec::new();
            }
            let mut seed = (config::now_ts() as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(self.library.games.len() as u64);
            for i in (1..indices.len()).rev() {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let j = ((seed >> 33) as usize) % (i + 1);
                indices.swap(i, j);
            }
            let keys: Vec<ProviderGameKey> = indices
                .iter()
                .take(8)
                .filter_map(|index| self.library.provider_library.games.get(*index))
                .map(|record| record.key.clone())
                .collect();
            self.home_discover = Some(keys);
            self.home_discover_items = None;
        }
        let keys = self.home_discover.clone().unwrap_or_default();
        if keys.is_empty() {
            self.home_discover_items = None;
            return Vec::new();
        }
        if let Some((at, items)) = &self.home_discover_items
            && at.elapsed() < Duration::from_secs(2)
            && items.len() == keys.len()
            && items
                .iter()
                .zip(keys.iter())
                .all(|(record, key)| &record.key == key)
        {
            return items.clone();
        }
        let items: Vec<ProviderGame> = keys
            .iter()
            .filter_map(|key| {
                self.library
                    .provider_library
                    .games
                    .iter()
                    .find(|record| &record.key == key)
                    .cloned()
            })
            .collect();
        self.home_discover_items = Some((Instant::now(), items.clone()));
        items
    }

    pub fn shuffle_discover(&mut self) {
        self.home_discover = None;
        self.home_discover_items = None;
    }

    /// Clic sur une tuile « Découvrir » : fiche du jeu lié, sinon Mes jeux
    /// avec la recherche préremplie sur le titre.
    pub fn open_discover_game(&mut self, record: &quark::providers::model::ProviderGame) {
        if let Some(id) = record.quark_game_id.clone()
            && self.library.get(&id).is_some()
        {
            if self.view != View::Library {
                self.navigate(View::Library);
            }
            self.open_detail(&id);
            return;
        }
        self.mygames_query = record.title.clone();
        self.mygames_filter = MyGamesFilter::All;
        self.mygames_providers = 0;
        self.navigate(View::MyGames);
        self.scroll_mygames = 0.0;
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
        let id = id.trim();
        let known = theme::is_builtin_theme(id)
            || self
                .library
                .settings
                .custom_themes
                .iter()
                .any(|theme| theme.id == id);
        if !known {
            return;
        }
        self.library.settings.theme = id.to_string();
        self.mark_dirty();
    }

    /// Ouvre l'éditeur visuel pour créer un thème à partir du thème actif.
    pub fn open_theme_editor_new(&mut self) {
        let active = self.theme();
        let active_id = self.library.settings.theme.clone();
        let base = self
            .library
            .settings
            .custom_themes
            .iter()
            .find(|theme| theme.id == active_id)
            .map(|theme| theme.base.clone())
            .filter(|base| theme::is_builtin_theme(base))
            .or_else(|| theme::is_builtin_theme(&active_id).then(|| active_id.clone()))
            .unwrap_or_else(|| "amoled".to_string());
        let default_row_h = active.row_h.unwrap_or(if self.library.settings.ui_compact {
            44.0
        } else {
            54.0
        });
        let state = ThemeEditorState::new(&base, &active, None, default_row_h);
        self.modal = Some(Modal::ThemeEditor(Box::new(state)));
    }

    /// Ouvre l'éditeur visuel sur un thème personnalisé existant.
    pub fn open_theme_editor_edit(&mut self, id: &str) {
        let Some(custom) = self
            .library
            .settings
            .custom_themes
            .iter()
            .find(|theme| theme.id == id)
            .cloned()
        else {
            return;
        };
        let active = Theme::from_custom(&custom);
        let default_row_h = active.row_h.unwrap_or(if self.library.settings.ui_compact {
            44.0
        } else {
            54.0
        });
        let state = ThemeEditorState::new(&custom.base, &active, Some(&custom), default_row_h);
        self.modal = Some(Modal::ThemeEditor(Box::new(state)));
    }

    /// Enregistre un thème personnalisé et l'active. La liste est limitée à
    /// `MAX_CUSTOM_THEMES` ; un thème existant est remplacé sans changer son
    /// identifiant.
    pub fn save_custom_theme(&mut self, custom: quark::config::CustomTheme) -> Result<(), String> {
        let custom = custom.sanitized()?;
        let existing = self
            .library
            .settings
            .custom_themes
            .iter()
            .position(|theme| theme.id == custom.id);
        if existing.is_none()
            && self.library.settings.custom_themes.len() >= quark::config::MAX_CUSTOM_THEMES
        {
            return Err(tf(
                "theme.editor.limitReached",
                &[("n", &quark::config::MAX_CUSTOM_THEMES.to_string())],
            ));
        }
        let id = custom.id.clone();
        match existing {
            Some(index) => self.library.settings.custom_themes[index] = custom,
            None => self.library.settings.custom_themes.push(custom),
        }
        self.library.settings.theme = id;
        self.mark_dirty();
        self.save_background();
        Ok(())
    }

    /// Supprime un thème personnalisé. S'il était actif, la base du thème
    /// devient active à la place.
    pub fn delete_custom_theme(&mut self, id: &str) -> bool {
        let Some(index) = self
            .library
            .settings
            .custom_themes
            .iter()
            .position(|theme| theme.id == id)
        else {
            return false;
        };
        let removed = self.library.settings.custom_themes.remove(index);
        if self.library.settings.theme == removed.id {
            self.library.settings.theme = if theme::is_builtin_theme(&removed.base) {
                removed.base
            } else {
                "amoled".to_string()
            };
        }
        self.mark_dirty();
        self.save_background();
        true
    }

    /// Demande confirmation avant de supprimer un thème personnalisé :
    /// l'action est définitive.
    pub fn request_delete_theme(&mut self, id: &str) {
        let body = self
            .library
            .settings
            .custom_themes
            .iter()
            .find(|theme| theme.id == id)
            .map(|theme| tf("theme.deleteBody", &[("name", &theme.label)]));
        let Some(body) = body else {
            return;
        };
        self.request_confirm(ConfirmState {
            title: tr("theme.deleteTitle").to_string(),
            body,
            confirm_label: tr("theme.delete").to_string(),
            danger: true,
            action: ConfirmAction::DeleteTheme(id.to_string()),
        });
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
        let trimmed = query.trim();
        let q = normalize_search(trimmed);
        let empty_query = q.is_empty();
        let mut scratch = String::new();
        let mut matches = |text: &str| {
            if empty_query {
                return true;
            }
            normalize_search_into(text, &mut scratch);
            scratch.contains(&q)
        };
        let mut items: Vec<PaletteItem> = Vec::new();
        // Jeux de la bibliothèque : 8 au plus, dernière session d'abord.
        let mut games: Vec<&Game> = self
            .library
            .games
            .iter()
            .filter(|game| matches(&game.name))
            .collect();
        games.sort_by_key(|game| std::cmp::Reverse(game.last_played.unwrap_or(0)));
        for game in games.into_iter().take(8) {
            let hint = match game.last_played {
                Some(ts) => relative_time(ts),
                None => tr("time.never").to_string(),
            };
            items.push(PaletteItem {
                label: game.name.clone(),
                hint,
                action: PaletteAction::OpenGame {
                    id: game.id.clone(),
                },
                icon: PaletteIcon::Game,
            });
        }
        // Jeux des boutiques : 6 au plus, filtre sur le titre.
        for record in self
            .library
            .provider_library
            .games
            .iter()
            .filter(|record| matches(&record.title))
            .take(6)
        {
            items.push(PaletteItem {
                label: record.title.clone(),
                hint: backend::provider_label(record.key.provider).to_string(),
                action: PaletteAction::ProviderGame {
                    title: record.title.clone(),
                },
                icon: PaletteIcon::Provider,
            });
        }
        // Correspondances de réglages : seulement avec une requête.
        if !q.is_empty() {
            for (tab, label) in crate::views::settings::palette_matches(trimmed)
                .into_iter()
                .take(8)
            {
                items.push(PaletteItem {
                    label: format!("{} · {}", tr("settings.title"), label),
                    hint: tr("palette.openSetting").to_string(),
                    action: PaletteAction::OpenSettings(tab),
                    icon: PaletteIcon::Settings,
                });
            }
        }
        // Actions fixes, dans l'ordre Tauri.
        let actions: [(String, PaletteAction, PaletteIcon); 5] = [
            (
                tr("add.title").to_string(),
                PaletteAction::AddGame,
                PaletteIcon::Add,
            ),
            (
                tr("settings.title").to_string(),
                PaletteAction::OpenSettings(SettingsTab::General),
                PaletteIcon::Settings,
            ),
            (
                tr("pv.transfers").to_string(),
                PaletteAction::Navigate(View::Downloads),
                PaletteIcon::Transfers,
            ),
            (
                tr("x.home").to_string(),
                PaletteAction::Navigate(View::Home),
                PaletteIcon::Home,
            ),
            (
                tr("nav.library").to_string(),
                PaletteAction::Navigate(View::Library),
                PaletteIcon::Library,
            ),
        ];
        for (label, action, icon) in actions {
            if matches(&label) {
                items.push(PaletteItem {
                    label,
                    hint: String::new(),
                    action,
                    icon,
                });
            }
        }
        if trimmed.chars().count() >= 2 {
            let label = tr("web.title").to_string();
            if matches(&label) {
                items.push(PaletteItem {
                    label,
                    hint: String::new(),
                    action: PaletteAction::WebSearch {
                        query: trimmed.to_string(),
                    },
                    icon: PaletteIcon::Web,
                });
            }
        }
        items
    }

    /// Exécute l'action choisie dans la palette. `play` (Maj+Entrée) lance le
    /// jeu au lieu d'ouvrir sa fiche.
    pub fn run_palette_action(&mut self, action: PaletteAction, play: bool) {
        self.palette = None;
        match action {
            PaletteAction::Navigate(view) => self.navigate(view),
            PaletteAction::OpenSettings(tab) => {
                // Comme Tauri : la recherche de réglages en cours est effacée
                // pour ne pas détourner l'onglet demandé.
                self.settings_search.clear();
                self.open_settings_tab(tab);
            }
            PaletteAction::OpenGame { id } => {
                if self.view != View::Library {
                    self.navigate(View::Library);
                }
                self.open_detail(&id);
                if play {
                    self.play_game(&id);
                }
            }
            PaletteAction::ProviderGame { title } => {
                self.mygames_query = title;
                self.mygames_filter = MyGamesFilter::All;
                self.mygames_providers = 0;
                self.navigate(View::MyGames);
                self.scroll_mygames = 0.0;
            }
            PaletteAction::AddGame => self.open_add_modal(),
            PaletteAction::WebSearch { query } => self.open_web_search(query, false),
        }
    }

    /// Raccourcis clavier globaux, dans l'ordre de priorité Tauri.
    /// `typing` est vrai quand un champ de texte a le focus : les raccourcis
    /// d'une seule touche ne doivent pas voler la saisie.
    pub fn handle_global_keys(&mut self, keys: &[crate::ui::KeyPress], typing: bool) {
        use crate::ui::Key;
        if keys.is_empty() {
            return;
        }
        let mut open_palette = false;
        // Une fiche ouverte (même depuis l'accueil ou Mes jeux) compte comme
        // contexte bibliothèque pour les raccourcis, comme le `#sheet` Tauri.
        let in_library = self.view == View::Library || self.detail.is_some();
        for press in keys {
            if press.ctrl
                && matches!(
                    press.key,
                    Key::Char('k') | Key::Char('K') | Key::Char('f') | Key::Char('F')
                )
            {
                open_palette = true;
                continue;
            }
            if press.key == Key::Escape {
                let (ctx_before, palette_before, modal_before) = self.frame_overlay_before;
                // 1. Menu contextuel : fermer d'abord le sous-menu statut.
                if ctx_before || self.ctx_menu.is_some() {
                    if let Some(menu) = self.ctx_menu.as_mut() {
                        if menu.sub_open {
                            menu.sub_open = false;
                        } else {
                            self.ctx_menu = None;
                        }
                    }
                    continue;
                }
                // 2. Palette.
                if palette_before || self.palette.is_some() {
                    self.palette = None;
                    continue;
                }
                // 3. Modale.
                if modal_before || self.modal.is_some() {
                    if self.modal.is_none() {
                        // Déjà fermée pendant le dessin de la frame.
                        continue;
                    }
                    self.handle_modal_escape();
                    continue;
                }
                // 3b. Sélecteur de tri/groupement ou popover de filtres.
                if self.lib_picker.is_some() || self.lib_filter_open {
                    self.close_lib_picker();
                    self.lib_filter_open = false;
                    continue;
                }
                // 4. Recherche de la bibliothèque non vide : l'effacer.
                if !self.lib_query.is_empty() || !self.lib_query_applied.is_empty() {
                    self.clear_library_search();
                    continue;
                }
                // 4b. Recherche de réglages non vide : l'effacer d'abord.
                if self.view == View::Settings && !self.settings_search.is_empty() {
                    self.settings_search.clear();
                    continue;
                }
                // 5. Réglages : revenir à la bibliothèque.
                if self.view == View::Settings && self.detail.is_none() {
                    self.navigate(View::Library);
                    continue;
                }
                // 6. Fiche du jeu (extension propre au natif).
                if self.detail.is_some() {
                    self.close_detail();
                }
                continue;
            }
            // Ctrl+S enregistre la modale des réglages du jeu.
            if press.ctrl
                && matches!(press.key, Key::Char('s') | Key::Char('S'))
                && matches!(self.modal, Some(Modal::Edit(_)))
            {
                self.submit_edit();
                continue;
            }
            if self.modal.is_some() || self.palette.is_some() {
                continue;
            }
            // Sélecteur de tri/regroupement ouvert : ses touches sont traitées
            // ici (comme le `keydown` Tauri qui appelle preventDefault) pour ne
            // pas déclencher en plus le lancement ou la navigation de liste.
            if self.lib_picker.is_some()
                && (matches!(
                    press.key,
                    Key::Down
                        | Key::Up
                        | Key::Home
                        | Key::End
                        | Key::Enter
                        | Key::Tab
                        | Key::Char(' ')
                ))
            {
                self.lib_picker_key(press.key);
                continue;
            }
            if press.ctrl && matches!(press.key, Key::Char('q') | Key::Char('Q')) && !self.demo {
                self.request_quit();
                continue;
            }
            // Ctrl+A : marquer tous les jeux filtrés de la bibliothèque.
            if press.ctrl
                && matches!(press.key, Key::Char('a') | Key::Char('A'))
                && in_library
                && !typing
            {
                self.mark_all_filtered();
                continue;
            }
            // « / » hors saisie : palette.
            if press.key == Key::Char('/') && !press.ctrl && !press.alt && !typing && in_library {
                open_palette = true;
                continue;
            }
            // Flèches haut/bas dans la liste : jeu précédent/suivant. Quand un
            // sélecteur est ouvert, ses propres flèches ont la priorité (Tauri).
            if in_library
                && !typing
                && self.lib_picker.is_none()
                && self.library.settings.view == quark::config::ViewMode::List
                && matches!(press.key, Key::Up | Key::Down)
            {
                let delta = if press.key == Key::Down { 1 } else { -1 };
                self.step_library_selection(delta);
                continue;
            }
            // Entrée : lancer le jeu sélectionné (ouvre la fiche au préalable
            // si besoin). En grille, seulement quand la fiche est ouverte.
            if press.key == Key::Enter
                && !press.ctrl
                && !press.alt
                && !typing
                && self.lib_picker.is_none()
                && in_library
            {
                let sheet_open = self.detail.is_some()
                    || self.library.settings.view == quark::config::ViewMode::List;
                if sheet_open
                    && let Some(id) = self.detail.as_ref().map(|detail| detail.game_id.clone())
                {
                    self.request_play_toggle(&id);
                }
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
                self.ctx_menu = None;
                self.palette = Some(PaletteState {
                    query: String::new(),
                    selected: 0,
                    scroll: 0,
                    focus_pending: true,
                });
            }
        }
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

/// Relit le dossier courant du sélecteur de fichiers.
pub fn refresh_picker_entries(picker: &mut FilePicker) {
    picker.entries.clear();
    picker.selected = None;
    picker.scroll = 0;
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
            if !matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "ico"
            ) {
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

/// Vrai si la fin d'une session doit être analysée par le Crash Doctor :
/// jamais en démonstration, et jamais pour un jeu lancé par Steam (Steam gère
/// le processus et son code de sortie n'est pas celui du jeu).
fn should_capture_crash(demo: bool, game: &Game) -> bool {
    !demo && !game.launches_via_steam()
}

/// Taille lisible (unités binaires, comme l'ancienne interface).
/// Libellé traduit d'un correctif proposé par le Crash Doctor.
pub fn fix_action_label(action: &FixAction) -> String {
    match action {
        FixAction::Winetricks { verbs } => {
            tf("crash.fix.winetricks", &[("verbs", &verbs.join(" "))])
        }
        FixAction::DllOverride { dll } => tf("crash.fix.dllOverride", &[("dll", dll)]),
        FixAction::ChangeProton { runtime } => match runtime {
            Some(runtime) => tf("crash.fix.changeProton", &[("runtime", runtime)]),
            None => tr("crash.fix.changeProtonNone").to_string(),
        },
        FixAction::SetEnv { name, value } => {
            tf("crash.fix.setEnv", &[("name", name), ("value", value)])
        }
        FixAction::RepairPrefix => tr("crash.fix.repairPrefix").to_string(),
        FixAction::RecreatePrefix => tr("crash.fix.recreatePrefix").to_string(),
    }
}

pub fn format_bytes(bytes: u64) -> String {
    // Même format que le reste de l'interface : unités et séparateur décimal
    // de la langue active (Stockage, Téléchargements, Mes jeux, fiche).
    quark::disk::format_bytes(bytes)
}

/// Débit lisible depuis un nombre d'octets par seconde (« 12,3 Mo/s »).
pub fn rate_text(bytes_per_sec: f64) -> String {
    if !bytes_per_sec.is_finite() || bytes_per_sec <= 0.0 {
        return String::new();
    }
    format!("{}/s", format_bytes(bytes_per_sec.max(1.0).round() as u64))
}

/// Temps restant au format court de Tauri (`etaText`) : « 4:05 » ou « 1:04:05 ».
pub fn eta_text(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return String::new();
    }
    let total = seconds.round().min(359_999.0) as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Durée au format court de Tauri (`hm` dans core.js) : « 0 min » sous une
/// minute, « N min » sous une heure, « N.N h » à une décimale ensuite.
pub fn playtime_hm(secs: u64) -> String {
    if secs < 60 {
        "0 min".to_string()
    } else if secs < 3600 {
        format!("{} min", secs / 60)
    } else {
        let hours = (secs as f64 / 3600.0 * 10.0).round() / 10.0;
        if (hours - hours.round()).abs() < 0.05 {
            format!("{} h", hours.round() as u64)
        } else {
            format!("{hours:.1} h")
        }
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

/// Clé de groupe « Année » : 4 premiers caractères de la date de sortie,
/// ou « — » si vide (comme `(g.released || "").slice(0, 4) || "—"`).
fn year_group_label(released: &str) -> String {
    let key: String = released.chars().take(4).collect();
    if key.is_empty() {
        "—".to_string()
    } else {
        key
    }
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

/// Illustration carrée de la liste des jeux : l'icône du jeu quand elle existe
/// (PNG, WebP ou `.ico`), sinon la jaquette, comme `iconUrl || coverUrl` dans
/// la version Tauri.
pub fn game_list_art_source(game: &Game) -> Option<String> {
    game.artwork
        .get(AssetKind::Icon)
        .or_else(|| game.artwork.get(AssetKind::Cover))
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
    use crate::app_settings::MangoHudForm;
    use crate::extra_maintenance::{HealthIssue, HealthReport, MaintenanceEvent};
    use crate::extra_metadata::MetadataEvent;
    use crate::ui::Key;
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

    #[test]
    fn un_theme_personnalise_s_enregistre_s_active_et_se_supprime() {
        let (mut app, _rx) = demo_app();
        app.change_theme("nord");
        app.open_theme_editor_new();
        let Some(Modal::ThemeEditor(mut state)) = app.modal.take() else {
            panic!("l'éditeur de thème doit s'ouvrir");
        };
        assert_eq!(state.base, "nord");
        assert!(state.editing.is_none());
        state.label = "Mon thème".to_string();
        if let Some((_, raw)) = state.colors.iter_mut().find(|(key, _)| *key == "--accent") {
            *raw = "#ff8800".to_string();
        }
        let custom = state.build(&app.library.settings.custom_themes).unwrap();
        app.save_custom_theme(custom).unwrap();
        assert_eq!(app.library.settings.theme, "custom:mon-theme");
        assert_eq!(app.library.settings.custom_themes.len(), 1);
        assert_eq!(theme::color_to_hex(app.theme().accent), "#ff8800");

        // Modification : l'identifiant est conservé et le cache de thème suit.
        app.open_theme_editor_edit("custom:mon-theme");
        let Some(Modal::ThemeEditor(mut edit)) = app.modal.take() else {
            panic!("l'éditeur doit s'ouvrir sur un thème personnalisé");
        };
        assert_eq!(edit.editing.as_deref(), Some("custom:mon-theme"));
        edit.label = "Mon thème renommé".to_string();
        let updated = edit.build(&app.library.settings.custom_themes).unwrap();
        app.save_custom_theme(updated).unwrap();
        assert_eq!(app.library.settings.custom_themes.len(), 1);
        assert_eq!(
            app.library.settings.custom_themes[0].label,
            "Mon thème renommé"
        );
        assert_eq!(app.library.settings.theme, "custom:mon-theme");

        // La suppression du thème actif rebascule sur sa base.
        assert!(app.delete_custom_theme("custom:mon-theme"));
        assert!(app.library.settings.custom_themes.is_empty());
        assert_eq!(app.library.settings.theme, "nord");
        assert_eq!(app.theme().id, "nord");
        assert!(!app.delete_custom_theme("custom:absent"));
    }

    #[test]
    fn la_suppression_d_un_theme_personnalise_demande_confirmation() {
        let (mut app, _rx) = demo_app();
        app.open_theme_editor_new();
        let Some(Modal::ThemeEditor(mut state)) = app.modal.take() else {
            panic!("l'éditeur de thème doit s'ouvrir");
        };
        state.label = "À garder".to_string();
        let custom = state.build(&app.library.settings.custom_themes).unwrap();
        app.save_custom_theme(custom).unwrap();
        assert_eq!(app.library.settings.theme, "custom:a-garder");

        // Annuler la confirmation laisse le thème en place.
        app.request_delete_theme("custom:a-garder");
        assert!(matches!(app.modal, Some(Modal::Confirm(_))));
        app.modal = None;
        assert_eq!(app.library.settings.custom_themes.len(), 1);

        // Confirmer supprime le thème actif et rebascule sur sa base.
        app.request_delete_theme("custom:a-garder");
        let Some(Modal::Confirm(confirm)) = &app.modal else {
            panic!("confirmation attendue");
        };
        assert!(confirm.danger);
        app.confirm_action();
        assert!(app.library.settings.custom_themes.is_empty());
        assert_eq!(app.library.settings.theme, "amoled");
    }

    #[test]
    fn un_identifiant_de_theme_inconnu_est_refuse_et_un_theme_personnalise_accepte() {
        let (mut app, _rx) = demo_app();
        app.change_theme("dracula");
        app.change_theme("theme-inconnu");
        assert_eq!(app.library.settings.theme, "dracula");
        let custom = quark::config::CustomTheme {
            id: "custom:perso".to_string(),
            label: "Perso".to_string(),
            base: "dracula".to_string(),
            colors: [("--accent".to_string(), "#112233".to_string())].into(),
            ..quark::config::CustomTheme::default()
        };
        app.library.settings.custom_themes.push(custom);
        app.change_theme("custom:perso");
        assert_eq!(app.library.settings.theme, "custom:perso");
        assert_eq!(app.theme().id, "custom:perso");
        // Un identifiant personnalisé absent retombe sur AMOLED.
        app.library.settings.theme = "custom:absent".to_string();
        assert_eq!(app.theme().id, "amoled");
    }

    #[test]
    fn la_galerie_de_themes_et_l_editeur_se_dessinent_sans_panique() {
        let (mut app, _rx) = demo_app();
        app.open_settings_tab(SettingsTab::General);
        app.library
            .settings
            .custom_themes
            .push(quark::config::CustomTheme {
                id: "custom:demo".to_string(),
                label: "Démo".to_string(),
                base: "nord".to_string(),
                colors: [("--accent".to_string(), "#ff8800".to_string())].into(),
                ..quark::config::CustomTheme::default()
            });
        app.library.settings.theme = "custom:demo".to_string();
        let theme = app.theme();
        let mut ui = crate::ui::Ui::new(theme, 1440, 900, None);
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        let button = ui
            .focusable("settings.theme.new")
            .expect("bouton Créer un thème visible")
            .rect;
        ui.queue_click_at(button.center_x(), button.center_y());
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert!(matches!(app.modal, Some(Modal::ThemeEditor(_))));
        // Deuxième image : la modale se dessine avec ses champs et curseurs.
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        let cancel = ui
            .focusable("theme.editor.cancel")
            .expect("bouton Annuler visible")
            .rect;
        ui.queue_click_at(cancel.center_x(), cancel.center_y());
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert!(app.modal.is_none());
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

    #[test]
    fn wine_sync_trois_interrupteurs_aller_retour() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal_at(&game_id, GameSettingsTab::Graphics);
        if let Some(Modal::Edit(form)) = app.modal.as_mut() {
            assert_eq!(form.wine_sync, quark::config::WineSync::none());
            form.wine_sync.esync = true;
            form.wine_sync.fsync = true;
            form.wine_sync.ntsync = true;
        } else {
            panic!("modale des réglages attendue");
        }
        app.submit_edit();
        let stored = app.library.get(&game_id).unwrap().launch.wine_sync;
        assert!(stored.esync && stored.fsync && stored.ntsync);
        assert!(app.modal.is_none());

        // Réouverture : les trois interrupteurs sont relus indépendamment.
        app.open_edit_modal_at(&game_id, GameSettingsTab::Graphics);
        if let Some(Modal::Edit(form)) = app.modal.as_mut() {
            assert!(form.wine_sync.esync && form.wine_sync.fsync && form.wine_sync.ntsync);
            form.wine_sync.esync = false;
        } else {
            panic!("modale des réglages attendue");
        }
        app.submit_edit();
        let stored = app.library.get(&game_id).unwrap().launch.wine_sync;
        assert!(!stored.esync && stored.fsync && stored.ntsync);
    }

    #[test]
    fn l_engrenage_ouvre_les_reglages_meme_sans_onglet_lancement() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        if let Some(game) = app.library.get_mut(&game_id) {
            game.tabs.retain(|tab| *tab != DetailTab::Launch);
        }
        app.open_detail(&game_id);
        let theme = app.theme();
        let mut ui = crate::ui::Ui::new(theme, 1440, 900, None);
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        let rect = ui
            .focusable("detail.settings")
            .expect("bouton engrenage visible")
            .rect;
        ui.queue_click_at(rect.center_x(), rect.center_y());
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert!(
            matches!(app.modal, Some(Modal::Edit(ref form)) if form.game_id == game_id),
            "l'engrenage doit ouvrir les réglages du jeu"
        );
        // La fiche n'a pas gagné l'onglet Lancement pour autant.
        assert!(
            !app.library
                .get(&game_id)
                .unwrap()
                .tabs
                .contains(&DetailTab::Launch)
        );

        // Fermeture puis crayon : la modale « Personnaliser » s'ouvre.
        app.modal = None;
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        let rect = ui
            .focusable("detail.customize")
            .expect("bouton Personnaliser visible")
            .rect;
        ui.queue_click_at(rect.center_x(), rect.center_y());
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert!(
            matches!(app.modal, Some(Modal::Customize(ref form)) if form.game_id == game_id),
            "le crayon doit ouvrir Personnaliser"
        );
    }

    #[test]
    fn la_tuile_gamemode_bascule_le_formulaire_dans_l_onglet_compatibilite() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal_at(&game_id, GameSettingsTab::Compatibility);
        let before = match app.modal.as_mut() {
            Some(Modal::Edit(form)) => {
                form.search = "gamemode".to_string();
                form.gamemode
            }
            _ => panic!("modale des réglages attendue"),
        };
        let theme = app.theme();
        let mut ui = crate::ui::Ui::new(theme, 1440, 900, None);
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        // Avec la recherche « gamemode », la carte « Performances et
        // optimisation » est la seule visible : sa première tuile occupe
        // x ∈ [496, 715] et y ∈ [177, 259] dans la modale 980×810 centrée.
        ui.queue_click_at(605.0, 218.0);
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        let after = match app.modal.as_ref() {
            Some(Modal::Edit(form)) => form.gamemode,
            _ => panic!("la modale doit rester ouverte"),
        };
        assert_ne!(
            before, after,
            "la tuile GameMode doit basculer l'interrupteur"
        );
    }

    // -----------------------------------------------------------------------
    // Bibliothèque alignée Tauri : normalisation, filtres, tris, groupes,
    // debounce, palette, menu contextuel, lot et clavier.
    // -----------------------------------------------------------------------

    fn custom_game(base: &Game, id: &str, name: &str) -> Game {
        let mut game = base.clone();
        game.id = id.to_string();
        game.name = name.to_string();
        game.developer.clear();
        game.genres.clear();
        game.tags.clear();
        game.released.clear();
        game.status = GameStatus::None;
        game.favorite = false;
        game.last_played = None;
        game.added_at = 0;
        game.playtime_secs = 0;
        game.installations.clear();
        game.active_installation = None;
        game.exe.clear();
        game.prefix = None;
        game.steam_app_id = None;
        game
    }

    fn library_app() -> (App, Receiver<BackendEvent>) {
        let (mut app, rx) = demo_app();
        let base = app.library.games[0].clone();
        app.library.provider_library.games.clear();
        app.library.games.clear();
        let mut alpha = custom_game(&base, "alpha", "Ébène");
        alpha.developer = "Studio Alpha".into();
        alpha.genres = vec!["Action".into(), "RPG".into()];
        alpha.tags = vec!["coop".into()];
        alpha.status = GameStatus::Playing;
        alpha.favorite = false;
        alpha.last_played = Some(100);
        alpha.added_at = 50;
        alpha.playtime_secs = 3600;
        alpha.released = "2021-03-04".into();
        let mut beta = custom_game(&base, "beta", "beta");
        beta.developer = "Studio Beta".into();
        beta.genres = vec!["RPG".into()];
        beta.tags = vec!["solo".into()];
        beta.status = GameStatus::Backlog;
        beta.favorite = true;
        beta.last_played = Some(300);
        beta.added_at = 10;
        beta.playtime_secs = 7200;
        beta.released = "2023".into();
        let mut gamma = custom_game(&base, "gamma", "Pokémon Légende");
        gamma.developer = "Game Freak".into();
        gamma.genres = vec!["Aventure".into()];
        gamma.tags = vec!["coop".into()];
        gamma.status = GameStatus::None;
        gamma.favorite = false;
        gamma.last_played = None;
        gamma.added_at = 90;
        gamma.playtime_secs = 0;
        gamma.released.clear();
        let mut delta = custom_game(&base, "delta", "Delta");
        delta.genres = vec!["Action".into()];
        delta.status = GameStatus::Finished;
        delta.favorite = true;
        delta.last_played = Some(200);
        delta.added_at = 20;
        delta.playtime_secs = 1800;
        delta.released = "2019-11-01".into();
        app.library.games.extend([alpha, beta, gamma, delta]);
        app.library.settings.library_sort = LibrarySort::Name;
        app.library.settings.group_by = GroupBy::Status;
        (app, rx)
    }

    fn ids(app: &App) -> Vec<String> {
        app.filtered_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect()
    }

    #[test]
    fn duree_courte_identique_a_hm_de_tauri() {
        assert_eq!(playtime_hm(0), "0 min");
        assert_eq!(playtime_hm(59), "0 min");
        assert_eq!(playtime_hm(125), "2 min");
        assert_eq!(playtime_hm(3600), "1 h");
        assert_eq!(playtime_hm(42 * 3600 + 48 * 60), "42.8 h");
        assert_eq!(human_secs(0), "0 s");
    }

    #[test]
    fn normalisation_recherche_identique_a_tauri() {
        assert_eq!(normalize_search("Pokémon"), normalize_search("pokemon"));
        assert_eq!(normalize_search("É"), "e");
        assert_eq!(normalize_search("Cœur"), "cœur");
        assert_ne!(normalize_search("cœur"), "coeur");
        assert_eq!(normalize_search("Légende"), "legende");
        assert_eq!(normalize_search("  DÉJÀ  "), "  deja  ");
    }

    #[test]
    fn filtres_combines_et_recherche_normalisee() {
        let (mut app, _rx) = library_app();
        app.lib_filters.status = Some(GameStatus::None);
        assert_eq!(ids(&app), vec!["gamma"]);
        app.lib_filters = LibFilters {
            status: None,
            genre: "RPG".into(),
            tag: String::new(),
            fav: true,
        };
        assert_eq!(ids(&app), vec!["beta"]);
        app.lib_filters = LibFilters {
            status: Some(GameStatus::Playing),
            genre: String::new(),
            tag: "coop".into(),
            fav: false,
        };
        assert_eq!(ids(&app), vec!["alpha"]);
        app.lib_filters.reset();
        app.lib_query_applied = "pokemon".into();
        assert_eq!(ids(&app), vec!["gamma"]);
        // La recherche couvre aussi développeur, genres et tags.
        app.lib_query_applied = "freak".into();
        assert_eq!(ids(&app), vec!["gamma"]);
        app.lib_query_applied = "action".into();
        let mut found = ids(&app);
        found.sort();
        assert_eq!(found, vec!["alpha", "delta"]);
        app.lib_query_applied = "inconnu".into();
        assert!(ids(&app).is_empty());
    }

    #[test]
    fn les_cinq_tris_correspondent_a_tauri() {
        let (mut app, _rx) = library_app();
        app.set_library_sort(LibrarySort::Name);
        assert_eq!(ids(&app), vec!["beta", "delta", "alpha", "gamma"]);
        app.set_library_sort(LibrarySort::Recent);
        assert_eq!(ids(&app), vec!["beta", "delta", "alpha", "gamma"]);
        app.set_library_sort(LibrarySort::Added);
        assert_eq!(ids(&app), vec!["gamma", "alpha", "delta", "beta"]);
        app.set_library_sort(LibrarySort::Playtime);
        assert_eq!(ids(&app), vec!["beta", "alpha", "delta", "gamma"]);
        app.set_library_sort(LibrarySort::Favorites);
        assert_eq!(ids(&app), vec!["beta", "delta", "alpha", "gamma"]);
        // Le tri par nom est insensible à la casse et aux accents.
        assert_eq!(locale_compare("Ébène", "Eden"), std::cmp::Ordering::Less);
        assert_eq!(app.library.settings.library_sort, LibrarySort::Favorites);
    }

    #[test]
    fn les_cinq_groupements_et_le_repli_sont_conformes() {
        let (mut app, _rx) = library_app();
        app.set_library_sort(LibrarySort::Name);
        app.set_group_by(GroupBy::Status);
        let entries = app.library_entries();
        let groups: Vec<(String, usize)> = entries
            .iter()
            .filter_map(|entry| match entry {
                LibEntry::Group { label, count, .. } => Some((label.clone(), *count)),
                _ => None,
            })
            .collect();
        let labels: Vec<&str> = groups.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels.len(), 4);
        assert_eq!(labels[0], tr("status.playing"));
        assert_eq!(labels[1], tr("status.backlog"));
        assert_eq!(labels[2], tr("status.finished"));
        assert_eq!(labels[3], tr("status.none"));
        assert_eq!(groups[0].1, 1);
        // Repli d'un groupe : seules ses lignes disparaissent.
        app.lib_collapsed.insert("backlog".into());
        let after = app.library_entries();
        assert!(
            !after
                .iter()
                .any(|entry| matches!(entry, LibEntry::Row { game_id } if game_id == "beta"))
        );
        assert!(
            after
                .iter()
                .any(|entry| matches!(entry, LibEntry::Row { game_id } if game_id == "alpha"))
        );
        app.lib_collapsed.clear();
        // Année : décroissante, « — » pour une date vide.
        app.set_group_by(GroupBy::Year);
        let years: Vec<String> = app
            .library_entries()
            .into_iter()
            .filter_map(|entry| match entry {
                LibEntry::Group { key, .. } => Some(key),
                _ => None,
            })
            .collect();
        // Tauri trie les clés d'année par ordre lexical puis inverse : « — »
        // (U+2014) passe donc avant les années.
        assert_eq!(years, vec!["—", "2023", "2021", "2019"]);
        // Genre : premier genre, groupes triés par collation.
        app.set_group_by(GroupBy::Genre);
        let genres: Vec<String> = app
            .library_entries()
            .into_iter()
            .filter_map(|entry| match entry {
                LibEntry::Group { label, .. } => Some(label),
                _ => None,
            })
            .collect();
        assert_eq!(genres, vec!["Action", "Aventure", "RPG"]);
        // Source : libellé localisé « Locale » pour une installation locale.
        app.set_group_by(GroupBy::Store);
        let stores: Vec<String> = app
            .library_entries()
            .into_iter()
            .filter_map(|entry| match entry {
                LibEntry::Group { label, .. } => Some(label),
                _ => None,
            })
            .collect();
        assert_eq!(stores, vec![tr("source.local").to_string()]);
        // Aucun : uniquement des lignes.
        app.set_group_by(GroupBy::None);
        assert!(
            app.library_entries()
                .iter()
                .all(|entry| matches!(entry, LibEntry::Row { .. }))
        );
        assert_eq!(app.library.settings.group_by, GroupBy::None);
        // Libellé du sélecteur de groupe : « Statut · Grouper » en français.
        let label = lib_group_label(GroupBy::Status);
        assert!(label.starts_with(tr("status.label")));
        assert!(label.ends_with(tr("x.groupBy")));
        assert!(label.contains(" · "));
    }

    #[test]
    fn les_caches_de_rendu_suivent_la_revision_de_la_bibliotheque() {
        let (mut app, _rx) = library_app();
        app.set_group_by(GroupBy::Status);
        // Deux lectures sans changement partagent le même résultat mémorisé.
        let first = app.library_entries_rc();
        let second = app.library_entries_rc();
        assert!(std::rc::Rc::ptr_eq(&first, &second));
        let rails = app.home_rails_rc();
        let rails_again = app.home_rails_rc();
        assert!(std::rc::Rc::ptr_eq(&rails, &rails_again));
        assert!(rails.hero_ids.len() <= 6);
        // Un changement de la bibliothèque suivi de `mark_dirty` invalide
        // les signatures O(1) et les caches qui en dépendent.
        app.toggle_favorite("alpha");
        let after = app.library_entries_rc();
        assert!(!std::rc::Rc::ptr_eq(&first, &after));
        let rails_after = app.home_rails_rc();
        assert!(!std::rc::Rc::ptr_eq(&rails, &rails_after));
        assert!(rails_after.favorites.iter().any(|id| id == "alpha"));
        // Un changement de groupement sans changement de bibliothèque aussi.
        app.set_group_by(GroupBy::Genre);
        let grouped = app.library_entries_rc();
        assert!(!std::rc::Rc::ptr_eq(&after, &grouped));
        // La recherche et les filtres restent dans la clé : modifier le
        // filtre des favoris change la liste même sans toucher aux fiches.
        app.lib_filters.fav = true;
        let filtered = app.library_entries_rc();
        assert!(filtered.len() <= grouped.len());
    }

    #[test]
    fn la_recherche_bibliotheque_est_debouncee_de_90ms() {
        let (mut app, _rx) = library_app();
        app.lib_query = "pokemon".into();
        app.on_lib_query_changed();
        assert!(app.lib_query_due.is_some());
        assert!(app.next_deadline().is_some());
        // La liste reste sur l'ancien texte tant que l'échéance n'est pas due.
        assert_eq!(ids(&app).len(), 4);
        app.apply_lib_query();
        assert!(app.lib_query_due.is_none());
        assert_eq!(ids(&app), vec!["gamma"]);
        app.clear_library_search();
        assert!(app.lib_query.is_empty());
        assert!(app.lib_query_applied.is_empty());
        assert_eq!(ids(&app).len(), 4);
    }

    #[test]
    fn palette_triee_limitee_et_actions() {
        let (mut app, _rx) = library_app();
        // 10 jeux pour vérifier la limite de 8, triés par dernière session.
        let base = app.library.games[0].clone();
        for index in 0..10 {
            let mut game = custom_game(&base, &format!("extra-{index}"), &format!("Jeu {index}"));
            game.last_played = Some(1000 + index as i64);
            app.library.games.push(game);
        }
        let mut base_record = quark::providers::model::ProviderGame::default();
        base_record.key.provider = Provider::Epic;
        app.library.provider_library.games.clear();
        for index in 0..8 {
            let mut record = base_record.clone();
            record.key.product_id = format!("p{index}");
            record.title = format!("Boutique {index}");
            app.library.provider_library.games.push(record);
        }
        let empty = app.palette_items("");
        let games: Vec<&PaletteItem> = empty
            .iter()
            .filter(|item| item.icon == PaletteIcon::Game)
            .collect();
        assert_eq!(games.len(), 8);
        assert_eq!(games[0].label, "Jeu 9");
        assert_eq!(games[0].hint, relative_time(1009));
        let provider_count = empty
            .iter()
            .filter(|item| item.icon == PaletteIcon::Provider)
            .count();
        assert_eq!(provider_count, 6);
        // Aucun résultat « Réglages · section » sans requête (seule l'action
        // fixe « Paramètres » utilise l'icône Settings).
        assert!(
            !empty
                .iter()
                .any(|item| item.hint == tr("palette.openSetting"))
        );
        // Recherche normalisée sur les accents.
        app.library.games.push({
            let mut game = custom_game(&base, "pkmn", "Pokémon");
            game.last_played = Some(5000);
            game
        });
        let hits = app.palette_items("pokemon");
        assert_eq!(hits[0].label, "Pokémon");
        assert!(matches!(hits[0].action, PaletteAction::OpenGame { .. }));
        // Réglages : requête d'au moins un caractère, accents ignorés.
        let settings = app.palette_items("demarrage");
        assert!(
            settings.iter().any(|item| matches!(
                item.action,
                PaletteAction::OpenSettings(SettingsTab::General)
            )),
            "la section Démarrage doit être trouvée"
        );
        // Recherche web seulement à partir de 2 caractères.
        assert!(
            !app.palette_items("a")
                .iter()
                .any(|item| item.icon == PaletteIcon::Web)
        );
        // L'action web est filtrée sur son libellé comme les autres actions.
        let web = app.palette_items("jeu");
        assert!(web.iter().any(|item| matches!(
            &item.action,
            PaletteAction::WebSearch { query } if query == "jeu"
        )));
        assert!(
            !app.palette_items("zelda")
                .iter()
                .any(|item| item.icon == PaletteIcon::Web)
        );
        // Actions fixes présentes sans requête.
        for expected in [
            "add.title",
            "settings.title",
            "pv.transfers",
            "x.home",
            "nav.library",
        ] {
            assert!(
                empty.iter().any(|item| item.label == tr(expected)),
                "action {expected} absente"
            );
        }
    }

    #[test]
    fn clavier_priorites_echap_et_raccourcis_bibliotheque() {
        let (mut app, _rx) = library_app();
        app.view = View::Library;
        let press = |key: Key| crate::ui::KeyPress {
            key,
            ctrl: false,
            alt: false,
            shift: false,
        };
        let slash = press(Key::Char('/'));
        // « / » en saisie ne fait rien ; hors saisie ouvre la palette.
        app.handle_global_keys(&[slash], true);
        assert!(app.palette.is_none());
        app.handle_global_keys(&[slash], false);
        assert!(app.palette.is_some());
        // Échap ferme la palette, pas plus.
        app.handle_global_keys(&[press(Key::Escape)], false);
        assert!(app.palette.is_none());
        // « / » avec fiche ouverte ouvre aussi la palette.
        app.open_detail("alpha");
        app.handle_global_keys(&[slash], false);
        assert!(app.palette.is_some());
        // Échap : palette d'abord, puis recherche, puis fiche.
        app.lib_query = "beta".into();
        app.lib_query_applied = "beta".into();
        app.handle_global_keys(&[press(Key::Escape)], false);
        assert!(app.palette.is_none());
        assert_eq!(app.lib_query, "beta");
        app.handle_global_keys(&[press(Key::Escape)], false);
        assert!(app.lib_query.is_empty());
        assert!(app.lib_query_applied.is_empty());
        assert!(app.detail.is_some());
        app.handle_global_keys(&[press(Key::Escape)], false);
        assert!(app.detail.is_none());
        // Menu contextuel prioritaire : Échap ferme le sous-menu puis le menu.
        app.open_context_menu("alpha", 100.0, 100.0);
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.as_str()),
            Some("alpha")
        );
        app.ctx_menu.as_mut().unwrap().sub_open = true;
        app.handle_global_keys(&[press(Key::Escape)], false);
        assert!(app.ctx_menu.is_some());
        assert!(!app.ctx_menu.as_ref().unwrap().sub_open);
        app.handle_global_keys(&[press(Key::Escape)], false);
        assert!(app.ctx_menu.is_none());
        assert!(
            app.detail.is_some(),
            "Échap sur le menu ne ferme pas la fiche"
        );
        // Ctrl+F et Ctrl+K ouvrent la palette.
        for key in [Key::Char('f'), Key::Char('k')] {
            app.handle_global_keys(
                &[crate::ui::KeyPress {
                    key,
                    ctrl: true,
                    alt: false,
                    shift: false,
                }],
                false,
            );
            assert!(app.palette.is_some());
            app.handle_global_keys(&[press(Key::Escape)], false);
        }
        // Flèches : jeu suivant dans la liste (pas de fiche ouverte d'abord).
        app.close_detail();
        app.lib_query.clear();
        app.lib_query_applied.clear();
        app.library.settings.library_sort = LibrarySort::Name;
        app.library.settings.group_by = GroupBy::None;
        app.handle_global_keys(&[press(Key::Down)], false);
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.as_str()),
            Some("beta")
        );
        app.handle_global_keys(&[press(Key::Down)], false);
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.as_str()),
            Some("delta")
        );
        app.handle_global_keys(&[press(Key::Up)], false);
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.as_str()),
            Some("beta")
        );
        // Ctrl+A marque tous les jeux filtrés.
        app.lib_filters.fav = true;
        app.handle_global_keys(
            &[crate::ui::KeyPress {
                key: Key::Char('a'),
                ctrl: true,
                alt: false,
                shift: false,
            }],
            false,
        );
        assert_eq!(app.lib_marked.len(), 2);
        assert!(app.lib_marked.contains("beta"));
        assert!(app.lib_marked.contains("delta"));
    }

    #[test]
    fn lot_favori_statut_et_retrait_gardent_les_jeux_en_cours() {
        let (mut app, _rx) = library_app();
        app.lib_marked = ["alpha".to_string(), "beta".into()].into_iter().collect();
        app.batch_favorite();
        assert!(app.lib_marked.is_empty());
        assert!(app.library.get("alpha").unwrap().favorite);
        assert!(app.library.get("beta").unwrap().favorite);
        assert!(!app.library.get("gamma").unwrap().favorite);
        // Statut en lot : modale puis application.
        app.lib_marked = ["alpha".to_string(), "gamma".into()].into_iter().collect();
        app.open_batch_status_modal();
        assert!(matches!(app.modal, Some(Modal::BatchStatus(_))));
        app.batch_set_status(GameStatus::Dropped);
        assert_eq!(
            app.library.get("alpha").unwrap().status,
            GameStatus::Dropped
        );
        assert_eq!(
            app.library.get("gamma").unwrap().status,
            GameStatus::Dropped
        );
        assert!(app.lib_marked.is_empty());
        // Clic droit : sélection, marquage conservé si déjà marqué.
        app.lib_marked = ["beta".to_string(), "delta".into()].into_iter().collect();
        app.open_context_menu("beta", 50.0, 50.0);
        assert_eq!(app.lib_marked.len(), 2);
        app.open_context_menu("alpha", 50.0, 50.0);
        // Hors sélection, le clic droit vide la sélection (comme Tauri).
        assert!(app.lib_marked.is_empty());
        // Actions du menu contextuel.
        app.apply_context_action(CtxAction::Status(GameStatus::Backlog));
        assert_eq!(
            app.library.get("alpha").unwrap().status,
            GameStatus::Backlog
        );
        assert!(app.ctx_menu.is_none());
        app.open_context_menu("alpha", 50.0, 50.0);
        let before = app.library.get("alpha").unwrap().favorite;
        app.apply_context_action(CtxAction::ToggleFavorite);
        assert_ne!(app.library.get("alpha").unwrap().favorite, before);
        // Retrait en lot : le jeu en cours est conservé.
        let mut record = quark::providers::model::ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Epic,
                product_id: "x".into(),
            },
            title: "Lien".into(),
            owned: true,
            quark_game_id: Some("gamma".into()),
            ..Default::default()
        };
        record.title = "Lien".into();
        app.library.provider_library.games.push(record);
        app.running.insert(
            "beta".into(),
            RunningInfo {
                started_ts: 0,
                secs: 0,
                stopping: false,
                handle: None,
                steam_app_id: None,
                name: "beta".into(),
            },
        );
        app.open_detail("gamma");
        app.lib_marked = ["beta".to_string(), "gamma".into()].into_iter().collect();
        app.open_batch_remove_confirm();
        match app.modal.as_ref() {
            Some(Modal::Confirm(confirm)) => {
                assert!(matches!(confirm.action, ConfirmAction::RemoveGames(_)))
            }
            _ => panic!("confirmation attendue"),
        }
        app.confirm_action();
        assert!(app.modal.is_none());
        assert!(app.library.get("beta").is_some(), "jeu en cours conservé");
        assert!(app.library.get("gamma").is_none());
        assert!(app.lib_marked.is_empty());
        assert!(app.detail.is_none());
        assert!(
            app.library
                .provider_library
                .games
                .iter()
                .all(|record| record.quark_game_id.is_none())
        );
    }

    #[test]
    fn menu_contextuel_filtre_les_boutiques_desinstallables() {
        let (mut app, _rx) = library_app();
        // Un jeu lié à une fiche Steam ne propose pas « Désinstaller ».
        let mut steam = quark::providers::model::ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Steam,
                product_id: "123".into(),
            },
            title: "Lien Steam".into(),
            quark_game_id: Some("alpha".into()),
            ..Default::default()
        };
        let title = steam.title.clone();
        steam.title = title;
        app.library.provider_library.games.push(steam);
        assert!(app.context_provider_key("alpha").is_none());
        // Un jeu Epic avec identifiant produit le propose, avec confirmation.
        let mut epic = quark::providers::model::ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Epic,
                product_id: "e1".into(),
            },
            title: "Lien Epic".into(),
            quark_game_id: Some("beta".into()),
            ..Default::default()
        };
        epic.title = "Lien Epic".into();
        app.library.provider_library.games.push(epic);
        let key = app.context_provider_key("beta").expect("clé Epic");
        assert_eq!(key.provider, Provider::Epic);
        app.open_context_menu("beta", 10.0, 10.0);
        app.apply_context_action(CtxAction::UninstallProvider(key));
        match app.modal.as_ref() {
            Some(Modal::Confirm(confirm)) => {
                assert!(matches!(
                    confirm.action,
                    ConfirmAction::UninstallProvider(_)
                ));
                assert!(confirm.danger);
            }
            _ => panic!("confirmation de désinstallation attendue"),
        }
        // L'action n'a pas encore supprimé : c'est la confirmation qui agit.
        assert!(app.library.get("beta").is_some());
    }

    #[test]
    fn la_palette_efface_la_recherche_de_reglages_avant_d_ouvrir_un_onglet() {
        let (mut app, _rx) = library_app();
        app.settings_search = "sauvegardes".into();
        app.run_palette_action(PaletteAction::OpenSettings(SettingsTab::General), false);
        assert!(app.settings_search.is_empty());
        assert_eq!(app.view, View::Settings);
        assert_eq!(app.settings_tab, SettingsTab::General);
    }

    #[test]
    fn echap_ferme_le_picker_et_le_popover_avant_la_recherche() {
        let (mut app, _rx) = library_app();
        app.view = View::Library;
        app.lib_query = "beta".into();
        app.lib_query_applied = "beta".into();
        app.lib_picker = Some(LibPicker::Sort);
        let esc = crate::ui::KeyPress {
            key: Key::Escape,
            ctrl: false,
            alt: false,
            shift: false,
        };
        app.handle_global_keys(&[esc], false);
        assert!(app.lib_picker.is_none());
        assert_eq!(app.lib_query, "beta");
        app.lib_filter_open = true;
        app.handle_global_keys(&[esc], false);
        assert!(!app.lib_filter_open);
        assert_eq!(app.lib_query, "beta");
        app.handle_global_keys(&[esc], false);
        assert!(app.lib_query.is_empty());
    }

    #[test]
    fn selecteurs_glisser_relacher_et_clavier_comme_tauri() {
        let (mut app, _rx) = library_app();
        app.navigate(View::Library);
        app.scroll_library = 80.0;
        // Un appui ouvre le menu et surligne l'option courante.
        let initial_sort = app.lib_picker_current(LibPicker::Sort);
        assert!(app.press_lib_picker(LibPicker::Sort, 20.0, 600.0));
        assert_eq!(app.lib_picker, Some(LibPicker::Sort));
        assert_eq!(app.lib_picker_hot, Some(initial_sort));
        // Simple clic (relâché sur le bouton) : le menu reste ouvert.
        app.move_lib_picker(22.0, 601.0, None);
        assert!(!app.lib_picker_moved);
        assert!(!app.release_lib_picker(None));
        assert_eq!(app.lib_picker, Some(LibPicker::Sort));
        // Second appui sur le même bouton : ferme.
        assert!(!app.press_lib_picker(LibPicker::Sort, 20.0, 600.0));
        assert_eq!(app.lib_picker, None);
        // Appui, glisser sur une option, relâcher : choisit l'option.
        assert!(app.press_lib_picker(LibPicker::Sort, 20.0, 600.0));
        app.move_lib_picker(20.0, 560.0, Some(1));
        assert!(app.lib_picker_moved);
        assert_eq!(app.lib_picker_hot, Some(1));
        assert!(app.release_lib_picker(Some(1)));
        assert_eq!(app.library.settings.library_sort, LibrarySort::Name);
        assert_eq!(app.lib_picker, None);
        // Tauri ne remet pas le défilement de la liste à zéro.
        assert_eq!(app.scroll_library, 80.0);
        // Glisser puis relâcher hors option : ferme sans choisir.
        let before_group = app.library.settings.group_by;
        assert!(app.press_lib_picker(LibPicker::Group, 20.0, 600.0));
        app.move_lib_picker(80.0, 600.0, None);
        assert!(!app.release_lib_picker(None));
        assert_eq!(app.lib_picker, None);
        assert_eq!(app.library.settings.group_by, before_group);
        // Clavier : flèches en boucle, Début/Fin, Entrée valide.
        assert!(app.press_lib_picker(LibPicker::Sort, 20.0, 600.0));
        assert!(app.lib_picker_key(Key::Down));
        assert_eq!(app.lib_picker_hot, Some(2));
        assert!(app.lib_picker_key(Key::End));
        assert_eq!(app.lib_picker_hot, Some(4));
        assert!(app.lib_picker_key(Key::Up));
        assert_eq!(app.lib_picker_hot, Some(3));
        assert!(app.lib_picker_key(Key::Enter));
        assert_eq!(app.library.settings.library_sort, LibrarySort::Added);
        assert_eq!(app.lib_picker, None);
        // Espace valide, Tab referme sans choisir.
        assert!(app.press_lib_picker(LibPicker::Group, 20.0, 600.0));
        assert!(app.lib_picker_key(Key::Home));
        assert!(app.lib_picker_key(Key::Char(' ')));
        assert_eq!(app.library.settings.group_by, GroupBy::Status);
        assert!(app.press_lib_picker(LibPicker::Group, 20.0, 600.0));
        assert!(app.lib_picker_key(Key::Tab));
        assert_eq!(app.lib_picker, None);
        assert!(!app.lib_picker_held);
        assert_eq!(app.lib_picker_hot, None);
        // Ouvrir un sélecteur ferme le popover de filtres.
        app.lib_filter_open = true;
        assert!(app.press_lib_picker(LibPicker::Sort, 20.0, 600.0));
        assert!(!app.lib_filter_open);
        // Échap ferme le sélecteur et efface l'état d'appui.
        let esc = crate::ui::KeyPress {
            key: Key::Escape,
            ctrl: false,
            alt: false,
            shift: false,
        };
        app.handle_global_keys(&[esc], false);
        assert_eq!(app.lib_picker, None);
        assert!(!app.lib_picker_held);
        assert_eq!(app.lib_picker_hot, None);
        // Via le gestionnaire global, Entrée valide sans lancer le jeu.
        app.lib_picker = Some(LibPicker::Sort);
        app.lib_picker_hot = Some(3);
        let enter = crate::ui::KeyPress {
            key: Key::Enter,
            ctrl: false,
            alt: false,
            shift: false,
        };
        app.handle_global_keys(&[enter], false);
        assert_eq!(app.lib_picker, None);
        assert_eq!(app.library.settings.library_sort, LibrarySort::Added);
        assert!(app.modal.is_none());
        // Flèche bas dans un sélecteur ouvert ne change pas la fiche.
        let selected = app.detail.as_ref().map(|detail| detail.game_id.clone());
        app.lib_picker = Some(LibPicker::Group);
        app.lib_picker_hot = Some(0);
        let down = crate::ui::KeyPress {
            key: Key::Down,
            ctrl: false,
            alt: false,
            shift: false,
        };
        app.handle_global_keys(&[down], false);
        assert_eq!(app.lib_picker_hot, Some(1));
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.clone()),
            selected
        );
    }

    #[test]
    fn filtres_et_recherche_conservent_le_defilement_de_la_liste() {
        let (mut app, _rx) = library_app();
        app.navigate(View::Library);
        app.scroll_library = 120.0;
        app.lib_filters.fav = true;
        app.reset_library_filters();
        assert_eq!(app.scroll_library, 120.0);
        app.lib_query = "beta".into();
        app.apply_lib_query();
        assert_eq!(app.lib_query_applied, "beta");
        assert_eq!(app.scroll_library, 120.0);
        app.clear_library_search();
        assert_eq!(app.scroll_library, 120.0);
        // Le clic droit ferme aussi sélecteur et popover.
        app.lib_filter_open = true;
        app.lib_picker = Some(LibPicker::Group);
        app.open_context_menu("alpha", 10.0, 10.0);
        assert_eq!(app.lib_picker, None);
        assert!(!app.lib_filter_open);
    }

    #[test]
    fn clic_simple_en_grille_ouvre_la_fiche_immediatement() {
        let (mut app, _rx) = library_app();
        app.navigate(View::Library);
        app.library.settings.view = quark::config::ViewMode::Grid;
        app.detail = None;
        app.library_item_clicked("alpha", false, false);
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.as_str()),
            Some("alpha")
        );
        assert_eq!(app.view, View::Library);
        // Ctrl+clic marque sans changer la fiche ouverte.
        app.library_item_clicked("beta", true, false);
        assert!(app.lib_marked.contains("beta"));
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.as_str()),
            Some("alpha")
        );
    }

    #[test]
    fn ctrl_et_maj_clic_selectionnent_une_plage_et_gardent_l_ancre() {
        let (mut app, _rx) = library_app();
        app.navigate(View::Library);
        app.library.settings.group_by = GroupBy::None;
        app.library.settings.view = quark::config::ViewMode::List;
        let order = ids(&app);
        assert_eq!(order.len(), 4);
        // Clic simple : ouvre la fiche et fixe l'ancre.
        app.library_item_clicked(&order[1], false, false);
        assert_eq!(app.lib_select_anchor.as_deref(), Some(order[1].as_str()));
        // Maj+clic : sélectionne toute la plage dans l'ordre filtré.
        app.library_item_clicked(&order[3], false, true);
        assert_eq!(app.lib_marked.len(), 3);
        for id in &order[1..=3] {
            assert!(app.lib_marked.contains(id), "{id} manquant");
        }
        assert!(!app.lib_marked.contains(&order[0]));
        // Ctrl+Maj+clic ajoute une plage à la sélection existante.
        app.library_item_clicked(&order[0], true, false);
        assert!(app.lib_marked.contains(&order[0]));
        assert_eq!(app.lib_select_anchor.as_deref(), Some(order[0].as_str()));
        app.library_item_clicked(&order[2], true, true);
        assert_eq!(app.lib_marked.len(), 4);
        // Maj+clic sans Ctrl remplace la sélection.
        app.library_item_clicked(&order[1], false, true);
        assert_eq!(app.lib_marked.len(), 2);
        assert!(app.lib_marked.contains(&order[0]));
        assert!(app.lib_marked.contains(&order[1]));
        // Ctrl+clic bascule le jeu et déplace l'ancre.
        app.library_item_clicked(&order[1], true, false);
        assert!(!app.lib_marked.contains(&order[1]));
        assert_eq!(app.lib_select_anchor.as_deref(), Some(order[1].as_str()));
        // Une ancre disparue (filtre) ne fait pas échouer la plage.
        app.lib_select_anchor = Some("absent".to_string());
        app.library_item_clicked(&order[2], false, true);
        assert_eq!(app.lib_marked.len(), 1);
        assert!(app.lib_marked.contains(&order[2]));
        app.clear_marked();
        assert!(app.lib_select_anchor.is_none());
    }

    #[test]
    fn ctrl_a_marque_tous_les_jeux_filtres_meme_groupes_replies() {
        let (mut app, _rx) = library_app();
        app.library.settings.group_by = GroupBy::Status;
        let filtered = app.filtered_games().len();
        app.lib_collapsed
            .insert(status_key(GameStatus::Playing).to_string());
        app.mark_all_filtered();
        assert_eq!(filtered, 4);
        assert_eq!(app.lib_marked.len(), filtered);
        for game in &app.library.games {
            assert!(app.lib_marked.contains(&game.id));
        }
    }

    #[test]
    fn clic_exterieur_ferme_une_modale_fermable() {
        let (mut app, _rx) = library_app();
        app.open_add_modal();
        assert!(matches!(app.modal, Some(Modal::Add(_))));
        assert!(app.handle_modal_outside_click());
        assert!(app.modal.is_none());
    }

    #[test]
    fn la_synchronisation_des_boutiques_ne_programme_pas_d_import_steam() {
        use quark::providers::credentials::Credentials;
        let (tx, _rx) = mpsc::channel();
        // `Jobs` en mode démo : le compteur s'incrémente sans lancer de vrai fil
        // de lecture des bibliothèques Steam ni réseau.
        let jobs = Jobs::new(tx, Arc::new(|| {}), true);
        let mut app = App::new(true, false, jobs);
        // Hors démo, comme le vrai lanceur : l'ancien code lançait ici
        // `steam_import_manual(false)` même avec l'option coupée.
        app.demo = false;
        app.begin_provider_sync(
            [
                (Provider::Epic, false),
                (Provider::Gog, false),
                (Provider::Itch, false),
            ],
            Credentials::default(),
        );
        assert_eq!(app.jobs.steam_import_requests(), 0);
        assert!(!app.syncing);
        // Contrôle du compteur : une demande explicite est bien comptée.
        app.jobs.steam_import_manual(true);
        assert_eq!(app.jobs.steam_import_requests(), 1);
    }

    #[test]
    fn la_vignette_de_la_liste_prend_l_icone_puis_la_jaquette() {
        let mut game = crate::fixtures::demo_library(true, 0)
            .games
            .into_iter()
            .next()
            .expect("jeu de démo");
        let cover = std::path::PathBuf::from("/tmp/quark-cover.png");
        let hero = std::path::PathBuf::from("/tmp/quark-hero.jpg");
        let icon = std::path::PathBuf::from("/tmp/quark-icon.ico");
        game.artwork = quark::config::Artwork {
            cover: Some(cover.clone()),
            hero: Some(hero.clone()),
            ..Default::default()
        };
        assert_eq!(
            game_list_art_source(&game),
            Some(cover.display().to_string()),
            "sans icône, la jaquette est utilisée"
        );
        game.artwork.icon = Some(icon.clone());
        assert_eq!(
            game_list_art_source(&game),
            Some(icon.display().to_string()),
            "l'icône prime sur la jaquette, comme la version Tauri"
        );
        game.artwork.icon = None;
        game.artwork.cover = None;
        assert_eq!(
            game_list_art_source(&game),
            Some(hero.display().to_string()),
            "sans icône ni jaquette, la bannière sert de repli"
        );
    }

    #[test]
    fn maj_clic_suit_l_ordre_affiche_des_groupes() {
        use quark::config::ViewMode;
        let (mut app, _rx) = library_app();
        app.navigate(View::Library);
        app.library.settings.view = ViewMode::List;
        app.library.settings.group_by = GroupBy::Status;
        let entries: Vec<String> = app
            .library_entries()
            .into_iter()
            .filter_map(|entry| match entry {
                LibEntry::Row { game_id } => Some(game_id),
                LibEntry::Group { .. } => None,
            })
            .collect();
        assert_eq!(entries.len(), 4);
        // La plage suit l'ordre visible de la liste groupée, pas le tri global.
        app.library_item_clicked(&entries[0], false, false);
        app.library_item_clicked(&entries[2], false, true);
        assert_eq!(app.lib_marked.len(), 3);
        for id in &entries[..=2] {
            assert!(app.lib_marked.contains(id), "{id} manquant");
        }
        assert!(!app.lib_marked.contains(&entries[3]));
        // En grille (non groupée), la plage suit le tri filtré.
        app.library.settings.view = ViewMode::Grid;
        let grid: Vec<String> = app
            .filtered_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect();
        app.library_item_clicked(&grid[0], false, false);
        app.library_item_clicked(&grid[1], false, true);
        assert_eq!(app.lib_marked.len(), 2);
        assert!(app.lib_marked.contains(&grid[0]));
        assert!(app.lib_marked.contains(&grid[1]));
    }

    #[test]
    fn decouverte_et_ouverture_d_un_jeu_de_boutique() {
        let (mut app, _rx) = demo_app();
        assert!(!app.library.provider_library.games.is_empty());
        let discover = app.discover_games();
        assert!(discover.len() <= 8);
        assert!(
            discover
                .iter()
                .all(|record| record.key.provider != Provider::Steam)
        );
        // Le pool est stable pendant la session, puis change au shuffle.
        let first: Vec<ProviderGameKey> =
            discover.iter().map(|record| record.key.clone()).collect();
        let again: Vec<ProviderGameKey> = app
            .discover_games()
            .iter()
            .map(|record| record.key.clone())
            .collect();
        assert_eq!(first, again);
        app.shuffle_discover();
        assert!(app.home_discover.is_none());
        // Clic sur un jeu non lié : Mes jeux avec la recherche préremplie.
        let mut record = discover[0].clone();
        record.quark_game_id = None;
        record.title = "Titre Découverte".into();
        app.open_discover_game(&record);
        assert_eq!(app.view, View::MyGames);
        assert_eq!(app.mygames_query, "Titre Découverte");
    }

    #[test]
    fn le_lecteur_s_arrete_des_que_l_onglet_medias_disparait() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.library.settings.detail_tab = DetailTab::Media;
        app.open_detail(&game_id);
        app.set_detail_tab(GameTab::Media);
        // Flux non lisible : le lecteur garde l'URL sans lancer GStreamer.
        let url = "ftp://exemple.invalide/bande-annonce.mp4";
        app.play_trailer(url, 640, 360);
        assert_eq!(
            app.media_player.state_for(url),
            Some(crate::media::MediaState::Failed)
        );
        // Fiche ouverte sur Médias : le lecteur est conservé.
        app.stop_media_if_hidden();
        assert!(app.media_player.state_for(url).is_some());
        // L'engrenage ouvre les réglages : la fiche et son onglet disparaissent.
        app.open_settings_tab(SettingsTab::General);
        app.stop_media_if_hidden();
        assert!(app.media_player.state_for(url).is_none());
        // Retour sur Médias : le lecteur repart, puis s'arrête en Big Picture.
        app.open_detail(&game_id);
        app.set_detail_tab(GameTab::Media);
        app.play_trailer(url, 640, 360);
        app.stop_media_if_hidden();
        assert!(app.media_player.state_for(url).is_some());
        app.view = View::BigPicture;
        app.stop_media_if_hidden();
        assert!(app.media_player.state_for(url).is_none());
        // Autre onglet de la fiche : le lecteur s'arrête aussi.
        app.view = View::Library;
        app.set_detail_tab(GameTab::Media);
        app.play_trailer(url, 640, 360);
        app.set_detail_tab(GameTab::Overview);
        app.stop_media_if_hidden();
        assert!(app.media_player.state_for(url).is_none());
    }

    #[test]
    fn le_menu_deck_ouvre_la_modale_des_transferts() {
        let (mut app, _rx) = demo_app();
        app.view = View::Home;
        app.detail = None;
        app.run_deck_menu_action("transfers");
        assert!(matches!(app.modal, Some(Modal::Transfers(_))));
        assert_eq!(app.view, View::Home);
        // Le bouton Fermer de la modale revient à l'état sans modale.
        app.dismiss_modal();
        assert!(app.modal.is_none());
        // Tuile Big Picture : même modale, la vue ne change pas non plus.
        app.view = View::Library;
        app.bp_nav_action("transfers");
        assert!(matches!(app.modal, Some(Modal::Transfers(_))));
        assert_eq!(app.view, View::Library);
    }

    #[test]
    fn la_bibliotheque_liste_ouvre_le_premier_jeu_comme_tauri() {
        use quark::config::ViewMode;
        let (mut app, _rx) = library_app();
        app.library.settings.view = ViewMode::List;
        app.navigate(View::Library);
        let first = app
            .filtered_games()
            .first()
            .map(|game| game.id.clone())
            .expect("jeu filtré");
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.clone()),
            Some(first.clone())
        );
        // Grille : aucun jeu ouvert automatiquement.
        app.navigate(View::Home);
        app.library.settings.view = ViewMode::Grid;
        app.detail = None;
        app.navigate(View::Library);
        assert!(app.detail.is_none());
        // Retour en liste par la bascule de vue : premier jeu resélectionné.
        app.toggle_library_view();
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.clone()),
            Some(first.clone())
        );
        // Bascule vers la grille : la fiche se ferme, puis se rouvre en liste.
        app.toggle_library_view();
        assert!(app.detail.is_none());
        app.toggle_library_view();
        assert_eq!(
            app.detail.as_ref().map(|detail| detail.game_id.clone()),
            Some(first)
        );
        // Fermeture explicite (Échap) : la fiche ne se rouvre pas seule.
        app.close_detail();
        assert!(app.detail.is_none());
        app.ensure_library_selection(None);
        assert!(app.detail.is_none());
        // Une nouvelle navigation vers la bibliothèque la resélectionne.
        app.navigate(View::Home);
        app.navigate(View::Library);
        assert!(app.detail.is_some());
    }

    #[test]
    fn les_fichiers_deposes_ouvrent_un_jeu_ou_ajoutent_un_executable() {
        let (mut app, _rx) = library_app();
        let game_id = app.library.games[0].id.clone();
        app.open_detail(&game_id);
        let dir = std::env::temp_dir().join(format!("quark-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dossier");
        let image = dir.join("jaquette.png");
        std::fs::write(&image, b"png").expect("image");
        let executable = dir.join("jeu.exe");
        std::fs::write(&executable, b"MZ").expect("exécutable");
        assert!(app.handle_dropped_files(&[image]));
        let game = app.library.get(&game_id).expect("jeu");
        assert!(
            game.artwork.get(AssetKind::Cover).is_some(),
            "l'image déposée devient la jaquette du jeu ouvert"
        );
        assert!(app.handle_dropped_files(std::slice::from_ref(&executable)));
        match app.modal.as_ref() {
            Some(Modal::Add(form)) => {
                assert_eq!(form.exe, executable.display().to_string());
                assert_eq!(form.name, "jeu");
            }
            _ => panic!("la modale d'ajout doit s'ouvrir pour un exécutable"),
        }
        // Une image sans fiche ouverte ne panique pas et prévient l'utilisateur.
        app.modal = None;
        app.detail = None;
        let other = dir.join("autre.jpg");
        std::fs::write(&other, b"jpg").expect("image");
        assert!(app.handle_dropped_files(&[other]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_profils_de_lancement_se_modifient_et_s_appliquent() {
        use quark::config::{AnticheatMode, EnvVar, LaunchProfile, ProtonMode};
        let (mut app, _rx) = library_app();
        app.library.settings.launch_profiles.clear();
        let profile = LaunchProfile {
            name: "Compétition".into(),
            args: "-dx11".into(),
            env: vec![EnvVar::new("DXVK_HUD", "fps")],
            proton: Some("GE-Proton9-20".into()),
            umu: true,
            proton_log: true,
            anticheat: AnticheatMode::BattlEye,
            launch: quark::config::LaunchOptions {
                gamemode: true,
                mangohud: true,
                gamescope: true,
                gamescope_width: 1280,
                gamescope_height: 720,
                gamescope_fps: 60,
                prime: true,
                wrapper: "gamescope %command%".into(),
                pre_launch_script: "setxkbmap fr".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let profile_id = profile.id.clone();
        let rev = app.library_rev;
        app.save_launch_profile(profile).expect("profil enregistré");
        assert_eq!(app.library_rev, rev.wrapping_add(1));
        assert_eq!(app.library.settings.launch_profiles.len(), 1);
        // Nom vide et doublon refusés sans modifier la liste.
        let empty = LaunchProfile {
            name: "  ".into(),
            ..Default::default()
        };
        assert!(app.save_launch_profile(empty).is_err());
        let duplicate = LaunchProfile {
            name: "compétition".into(),
            ..Default::default()
        };
        assert!(app.save_launch_profile(duplicate).is_err());
        assert_eq!(app.library.settings.launch_profiles.len(), 1);
        // Modification : même identifiant, nouveau nom et nouveaux arguments.
        let mut edited = app
            .library
            .settings
            .profile(&profile_id)
            .cloned()
            .expect("profil");
        edited.name = "Tournoi".into();
        edited.args = "-vulkan".into();
        app.save_launch_profile(edited).expect("profil modifié");
        assert_eq!(app.library.settings.launch_profiles.len(), 1);
        assert_eq!(app.library.settings.launch_profiles[0].name, "Tournoi");
        assert_eq!(app.library.settings.launch_profiles[0].args, "-vulkan");
        // Application à un jeu : tous les champs du profil sont copiés.
        assert!(app.apply_launch_profile(&profile_id, "alpha"));
        let game = app.library.get("alpha").expect("jeu");
        assert_eq!(game.args, "-vulkan");
        assert_eq!(game.env.len(), 1);
        assert_eq!(game.env[0].name, "DXVK_HUD");
        assert_eq!(game.env[0].value, "fps");
        assert_eq!(game.proton, ProtonMode::Runtime("GE-Proton9-20".into()));
        assert!(game.umu);
        assert!(game.proton_log);
        assert_eq!(game.anticheat, AnticheatMode::BattlEye);
        assert!(game.launch.gamemode);
        assert!(game.launch.mangohud);
        assert!(game.launch.gamescope);
        assert_eq!(game.launch.gamescope_width, 1280);
        assert_eq!(game.launch.gamescope_height, 720);
        assert_eq!(game.launch.gamescope_fps, 60);
        assert!(game.launch.prime);
        assert_eq!(game.launch.wrapper, "gamescope %command%");
        assert_eq!(game.launch.pre_launch_script, "setxkbmap fr");
        assert!(!app.apply_launch_profile("inconnu", "alpha"));
        assert!(!app.apply_launch_profile(&profile_id, "inconnu"));
        // Ouverture de la modale : le jeu de la fiche est proposé par défaut.
        app.open_detail("beta");
        app.open_launch_profiles();
        match &app.modal {
            Some(Modal::LaunchProfiles(state)) => {
                assert_eq!(state.apply_game_id, "beta");
            }
            _ => panic!("modale des profils attendue"),
        }
        // Suppression.
        assert!(app.delete_launch_profile(&profile_id));
        assert!(app.library.settings.launch_profiles.is_empty());
        assert!(!app.delete_launch_profile(&profile_id));
    }

    #[test]
    fn crash_doctor_ignore_les_sessions_steam_et_le_mode_demo() {
        let local = Game::new("Local", "/bin/true");
        assert!(should_capture_crash(false, &local));
        assert!(!should_capture_crash(true, &local));
        let mut steam = Game::new("Steam", "/bin/true");
        steam.installations = vec![quark::config::Installation {
            id: "steam:10".into(),
            provider: Some(quark::providers::Provider::Steam),
            product_id: Some("10".into()),
            label: "Steam".into(),
            exe: "/bin/true".into(),
            ..quark::config::Installation::default()
        }];
        steam.active_installation = Some("steam:10".into());
        assert!(steam.launches_via_steam());
        assert!(!should_capture_crash(false, &steam));

        // En démonstration, l'onglet Crash ne lit pas le vrai dossier de données.
        let (mut app, _rx) = demo_app();
        app.crash_ensure();
        assert!(app.crash_state.refreshed);
        assert!(app.crash_state.known_games.is_empty());
        assert!(app.crash_state.history.entries.is_empty());
        assert!(app.crash_state.history.fixes.is_empty());
    }

    #[test]
    fn les_recherches_de_la_bibliotheque_et_des_reglages_recoivent_la_saisie() {
        let (mut app, _rx) = library_app();
        app.navigate(View::Library);
        let theme = app.theme();
        let mut ui = crate::ui::Ui::new(theme, 1440, 900, None);
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        let rect = ui.focusable("lib.search").expect("champ lib.search").rect;
        ui.queue_click_at(rect.center_x(), rect.center_y());
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert_eq!(ui.focus_id(), Some("lib.search"));
        // Même séquence que X11/Wayland : touche caractère puis texte.
        ui.queue_event(crate::ui::InputEvent::Key(crate::ui::KeyPress {
            key: crate::ui::Key::Char('a'),
            ctrl: false,
            alt: false,
            shift: false,
        }));
        ui.queue_text("alpha");
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert_eq!(app.lib_query, "alpha");
        app.apply_lib_query();
        let filtered: Vec<String> = app
            .filtered_games()
            .into_iter()
            .map(|game| game.id.clone())
            .collect();
        assert_eq!(filtered, vec!["alpha"]);

        app.navigate(View::Settings);
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert_eq!(ui.focus_id(), None);
        let rect = ui
            .focusable("settings.search")
            .expect("champ settings.search")
            .rect;
        ui.queue_click_at(rect.center_x(), rect.center_y());
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert_eq!(ui.focus_id(), Some("settings.search"));
        ui.queue_text("theme");
        let _ = crate::views::draw(&mut ui, &mut app, 1440, 900);
        assert_eq!(app.settings_search, "theme");
    }

    #[test]
    fn un_rapport_de_stockage_perime_est_ignore_et_un_rescan_est_rejoue() {
        let (mut app, _rx) = demo_app();
        let report = || StorageReport {
            disks: Vec::new(),
            games: Vec::new(),
            suggestions: Vec::new(),
            threshold_bytes: 0,
            archives: Vec::new(),
        };
        app.storage_scan_gen = 5;
        app.storage_loading = true;
        app.on_maintenance_event(MaintenanceEvent::StorageReport {
            generation: 4,
            report: report(),
        });
        assert!(app.storage.is_none(), "rapport périmé ignoré");
        assert!(app.storage_loading);
        app.on_maintenance_event(MaintenanceEvent::StorageReport {
            generation: 5,
            report: report(),
        });
        assert!(app.storage.is_some());
        assert_eq!(app.storage_revision, 1);
        assert!(!app.storage_loading);
        // Un rescan demandé pendant un scan est rejoué une seule fois à la fin.
        app.storage_loading = true;
        app.storage_scan_gen = 6;
        app.rescan_disk();
        app.rescan_disk();
        assert!(app.storage_rescan_queued);
        app.on_maintenance_event(MaintenanceEvent::StorageReport {
            generation: 6,
            report: report(),
        });
        assert!(!app.storage_rescan_queued);
        assert_eq!(app.storage_revision, 2);
        assert!(app.storage_loading, "le scan différé a démarré");
        assert_eq!(app.storage_scan_gen, 7);
    }

    fn crash_record_demo(game_id: &str, id: &str) -> quark::crash::CrashRecord {
        quark::crash::CrashRecord {
            id: id.to_string(),
            game_id: game_id.to_string(),
            at: 10,
            exit_code: Some(1),
            signal: None,
            secs: 2,
            stopped_by_user: false,
            recipe_id: "missing_dll".to_string(),
            category: "dll".to_string(),
            confidence: "low".to_string(),
            excerpt: "err: test".to_string(),
            line_number: 1,
            dll: None,
            log_path: String::new(),
        }
    }

    #[test]
    fn le_crash_doctor_applique_un_historique_charge_hors_fil_ui() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        let history = CrashHistory {
            version: 1,
            game_id: game_id.clone(),
            entries: vec![crash_record_demo(&game_id, "c1")],
            fixes: Vec::new(),
        };
        let diagnosis = Diagnosis {
            recipe_id: "missing_dll".to_string(),
            category: "dll".to_string(),
            confidence: quark::crash::Confidence::Low,
            excerpt: "err: test".to_string(),
            line_number: 1,
            dll: None,
            advice: vec!["dllManual".to_string()],
            recipe_version: 1,
        };
        app.crash_load_seq = 3;
        app.crash_loading = true;
        // Réponse périmée : ignorée.
        app.on_maintenance_event(MaintenanceEvent::CrashHistoryLoaded {
            generation: 2,
            game_id: game_id.clone(),
            selected: Some("c1".to_string()),
            history: history.clone(),
            diagnosis: Some(diagnosis.clone()),
            proposals: Vec::new(),
        });
        assert!(app.crash_loading);
        assert!(app.crash_state.history.entries.is_empty());
        // Réponse courante : état rempli.
        app.on_maintenance_event(MaintenanceEvent::CrashHistoryLoaded {
            generation: 3,
            game_id: game_id.clone(),
            selected: Some("c1".to_string()),
            history,
            diagnosis: Some(diagnosis),
            proposals: Vec::new(),
        });
        assert!(!app.crash_loading);
        assert_eq!(app.crash_state.game_id.as_deref(), Some(game_id.as_str()));
        assert_eq!(app.crash_state.selected_crash.as_deref(), Some("c1"));
        assert_eq!(app.crash_state.history.entries.len(), 1);
        assert!(app.crash_state.diagnosis.is_some());
    }

    #[test]
    fn les_generations_crash_ignorent_les_reponses_perimees() {
        let (mut app, _rx) = demo_app();
        app.crash_state.refreshed = true;
        app.crash_known_gen = 2;
        app.crash_known_loading = true;
        app.on_maintenance_event(MaintenanceEvent::CrashKnownGames {
            generation: 1,
            games: vec![("vieux".to_string(), "Vieux".to_string())],
        });
        assert!(app.crash_state.known_games.is_empty());
        assert!(app.crash_known_loading);
        let game_id = app.library.games[0].id.clone();
        app.on_maintenance_event(MaintenanceEvent::CrashKnownGames {
            generation: 2,
            games: vec![(game_id.clone(), "Jeu".to_string())],
        });
        assert!(!app.crash_known_loading);
        assert_eq!(app.crash_state.known_games.len(), 1);
        assert_eq!(app.crash_state.game_id.as_deref(), Some(game_id.as_str()));
    }

    #[test]
    fn un_crash_de_fin_de_session_ouvre_la_modale_par_evenement() {
        let (mut app, _rx) = demo_app();
        let game_id = app.library.games[0].id.clone();
        let mut record = crash_record_demo(&game_id, "crash-session");
        record.confidence = "high".to_string();
        app.on_maintenance_event(MaintenanceEvent::CrashSessionRecorded {
            game_id: game_id.clone(),
            record: Some(record),
        });
        assert_eq!(app.crash_state.game_id.as_deref(), Some(game_id.as_str()));
        assert!(matches!(app.modal, Some(Modal::CrashDoctor)));
    }

    fn confirm_state(action: ConfirmAction) -> ConfirmState {
        ConfirmState {
            title: String::new(),
            body: String::new(),
            confirm_label: String::new(),
            danger: false,
            action,
        }
    }

    fn derniere_erreur(app: &App) -> Option<&str> {
        app.toasts
            .last()
            .filter(|toast| toast.error)
            .map(|toast| toast.message.as_str())
    }

    #[test]
    fn un_job_de_prefixe_bloque_les_actions_sur_le_meme_jeu_sans_dependre_de_la_selection() {
        let (mut app, _rx) = library_app();
        let token = app
            .start_prefix_job("alpha", PrefixJobKind::CrashFix, "fix-1".to_string())
            .expect("verrou libre");
        assert!(app.crash_job_for("alpha"));
        assert!(!app.crash_job_for("beta"));
        assert!(app.prefix_job_for("alpha"));
        assert!(app.game_job_busy("alpha"));
        assert!(!app.game_job_busy("beta"));
        // Un second job sur le même préfixe est refusé ; un autre jeu reste libre.
        assert!(
            app.start_prefix_job("alpha", PrefixJobKind::Winetricks, "wt".into())
                .is_none()
        );
        let token_beta = app
            .start_prefix_job("beta", PrefixJobKind::CrashUndo, "fix-2".into())
            .expect("autre jeu libre");

        // Changer de sélection n'efface jamais le verrou d'un jeu.
        app.crash_open_for("alpha", None);
        assert_eq!(app.crash_state.busy.as_deref(), Some("fix-1"));
        app.crash_open_for("beta", None);
        assert_eq!(app.crash_state.busy.as_deref(), Some("fix-2"));
        assert!(
            app.crash_job_for("alpha"),
            "le verrou d'alpha survit à la sélection"
        );
        app.crash_open_for("alpha", None);
        assert_eq!(app.crash_state.busy.as_deref(), Some("fix-1"));

        // Re-corriger ou annuler sur alpha : refusé, aucune confirmation.
        app.modal = None;
        app.crash_state.selected_crash = Some("c1".to_string());
        let proposal = FixProposal {
            id: "p1".to_string(),
            action: FixAction::DllOverride {
                dll: "d3d9".to_string(),
            },
            destructive: false,
        };
        app.crash_request_apply(&proposal);
        assert!(
            app.modal.is_none(),
            "aucune confirmation pour un jeu occupé"
        );
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));
        app.crash_request_undo("fix-1");
        assert!(app.modal.is_none());

        // Lancer le jeu : bloqué par le verrou, sans lancement.
        app.demo = false;
        app.play_game("alpha");
        assert!(!app.launching.contains("alpha"));
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));
        app.demo = true;

        // Archiver : bloqué, aucun job de stockage n'est posé.
        app.request_confirm(confirm_state(ConfirmAction::StorageArchive {
            game_id: "alpha".into(),
        }));
        app.confirm_action();
        assert!(app.storage_busy.is_none());
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));

        // Suppression, fusion de fiche et vidage de cache : bloqués.
        let before = app.library.games.len();
        app.request_confirm(confirm_state(ConfirmAction::RemoveGame("alpha".into())));
        app.confirm_action();
        assert_eq!(app.library.games.len(), before);
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));
        app.request_confirm(confirm_state(ConfirmAction::RemoveGames(vec![
            "alpha".into(),
            "gamma".into(),
        ])));
        app.confirm_action();
        assert_eq!(app.library.games.len(), before);
        app.merge_duplicates("alpha", "beta");
        assert_eq!(app.library.games.len(), before);
        assert!(app.library.get("alpha").is_some());
        assert!(app.library.get("beta").is_some());
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));
        app.clear_game_cache("alpha");
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));

        // Suppression globale d'un préfixe orphelin : bloquée tant qu'un job tourne.
        app.remove_orphan_prefix("/tmp/prefixe-orphelin-test");
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));

        // Winetricks manuel : bloqué par le même verrou.
        app.modal = Some(Modal::Proton(Box::new(ProtonModalState {
            game_id: "alpha".to_string(),
            verbs: [true; WINETRICKS_VERBS.len()],
            ..Default::default()
        })));
        app.run_winetricks_modal();
        match app.modal.as_ref() {
            Some(Modal::Proton(state)) => assert!(!state.winetricks_busy),
            _ => panic!("modale Proton attendue"),
        }
        assert_eq!(derniere_erreur(&app), Some(tr("common.gameBusy")));

        // Les événements de fin ne libèrent que le jeu concerné.
        assert!(app.finish_prefix_job("alpha", token));
        assert!(!app.crash_job_for("alpha"));
        assert!(app.crash_job_for("beta"));
        assert!(app.finish_prefix_job("beta", token_beta));
        app.crash_open_for("beta", None);
        assert_eq!(app.crash_state.busy, None);
    }

    #[test]
    fn un_evenement_de_fin_perime_ne_libere_pas_le_verrou() {
        let (mut app, _rx) = library_app();
        let token = app
            .start_prefix_job("alpha", PrefixJobKind::CrashFix, "fix-1".to_string())
            .unwrap();
        app.crash_open_for("alpha", None);
        // Mauvais jeton : ignoré, le verrou et l'état restent intacts.
        app.on_maintenance_event(MaintenanceEvent::CrashFixDone {
            game_id: "alpha".to_string(),
            job: token + 100,
            result: Err("événement périmé".to_string()),
        });
        assert!(app.crash_job_for("alpha"));
        assert_eq!(app.crash_state.busy.as_deref(), Some("fix-1"));
        assert!(app.crash_state.error.is_none());
        // Bon jeton : le verrou tombe et l'erreur est signalée.
        app.on_maintenance_event(MaintenanceEvent::CrashFixDone {
            game_id: "alpha".to_string(),
            job: token,
            result: Err("échec simulé".to_string()),
        });
        assert!(!app.crash_job_for("alpha"));
        assert_eq!(app.crash_state.busy, None);
        assert_eq!(app.crash_state.error.as_deref(), Some("échec simulé"));
    }

    #[test]
    fn winetricks_manuel_libere_son_jeton_et_remplit_la_modale() {
        let (mut app, _rx) = library_app();
        let token = app
            .start_prefix_job("alpha", PrefixJobKind::Winetricks, "winetricks".to_string())
            .unwrap();
        app.modal = Some(Modal::Proton(Box::new(ProtonModalState {
            game_id: "alpha".to_string(),
            winetricks_busy: true,
            ..Default::default()
        })));
        app.on_maintenance_event(MaintenanceEvent::WinetricksRun {
            game_id: "alpha".to_string(),
            job: token + 50,
            result: Ok("sortie".to_string()),
        });
        assert!(app.winetricks_job_for("alpha"));
        match app.modal.as_ref() {
            Some(Modal::Proton(state)) => {
                assert!(state.winetricks_busy && state.winetricks_out.is_none());
            }
            _ => panic!("modale Proton attendue"),
        }
        app.on_maintenance_event(MaintenanceEvent::WinetricksRun {
            game_id: "alpha".to_string(),
            job: token,
            result: Ok("sortie".to_string()),
        });
        assert!(!app.winetricks_job_for("alpha"));
        match app.modal.as_ref() {
            Some(Modal::Proton(state)) => {
                assert!(!state.winetricks_busy);
                assert_eq!(state.winetricks_out, Some(Ok("sortie".to_string())));
            }
            _ => panic!("modale Proton attendue"),
        }
    }
}
