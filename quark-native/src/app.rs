//! État de l'application et actions (hors rendu des vues).

use crate::backend::{self, BackendEvent, Jobs, ModAction, SessionHandle};
use crate::fixtures;
use crate::i18n::{self, tf, tr};
use crate::shots::Shot;
use crate::theme::Theme;
use quark::config::{self, AssetKind, Game, GameStatus, Library, ProtonMode, UiLanguage};
use quark::diagnostics::DoctorReport;
use quark::disk::DiskReport;
use quark::ludusavi::BackupEntry;
use quark::maintenance::Check;
use quark::news::NewsItem;
use quark::proton;
use quark::proton_manager::{ChannelStatus, InstallProgress};
use quark::providers::{
    self, covers, credentials, epic_bridge, gog,
    model::{InstallState, Provider, ProviderGameKey},
    tools as provider_tools,
};
use quark::steam_store::{StoreItem, StoreSnapshot};
use quark::{session, steamlib, update};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameTab {
    Overview,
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
    pub const ALL: [GameTab; 10] = [
        GameTab::Overview,
        GameTab::Activity,
        GameTab::Notes,
        GameTab::Launch,
        GameTab::Log,
        GameTab::News,
        GameTab::Saves,
        GameTab::Achievements,
        GameTab::Shots,
        GameTab::Mods,
    ];

    pub fn label(self) -> &'static str {
        tr(match self {
            GameTab::Overview => "tab.overview",
            GameTab::Activity => "tab.activity",
            GameTab::Notes => "tab.notes",
            GameTab::Launch => "tab.launch",
            GameTab::Log => "tab.log",
            GameTab::News => "news.title",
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

// ---------------------------------------------------------------------------
// Modales et formulaires
// ---------------------------------------------------------------------------

pub struct AddGameForm {
    pub name: String,
    pub exe: String,
    pub args: String,
    pub error: Option<String>,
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
    pub gamescope: bool,
    pub gamescope_width: String,
    pub gamescope_height: String,
    pub prime: bool,
    pub wrapper: String,
    pub pre_launch: String,
    pub thunderstore: String,
    pub gamebanana: String,
    pub nexus: String,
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

pub enum PickTarget {
    AddExe,
    EditExe,
    EditPrefix,
    SettingsSaveRoot,
    ProfileImport,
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

pub enum ConfirmAction {
    RemoveGame(String),
    StopGame(String),
    RemoveProvider(ProviderGameKey),
    ProtonRemove { channel: String, label: String },
    RestoreBackup { game_id: String, backup_id: String },
    DisconnectProvider(Provider),
    UninstallMod { game_id: String, mod_id: String },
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

pub enum Modal {
    Add(AddGameForm),
    Edit(Box<EditGameForm>),
    Confirm(ConfirmState),
    PickFile(FilePicker),
    Wrapped(WrappedState),
    LaunchHelp(LaunchHelpState),
    ProviderLogin(ProviderLoginForm),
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
    pub mod_updates: Option<Result<quark::mods::ModUpdateReport, String>>,
    pub mod_updates_loading: bool,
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
            mod_updates: None,
            mod_updates_loading: false,
        }
    }
}

pub struct RunningInfo {
    pub label: String,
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
    pub scroll_edit_modal: f32,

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

    // Mes jeux
    pub mygames_filter: MyGamesFilter,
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
    pub disk: Option<DiskReport>,
    pub disk_error: Option<String>,
    pub disk_loading: bool,

    // Sessions
    pub running: HashMap<String, RunningInfo>,
    pub launching: HashSet<String>,

    // Réglages temporaires
    pub lib_runtimes: Vec<proton::ProtonRuntime>,
    pub steam_import_done: bool,

    // Mises à jour, extensions, illustrations
    pub settings_search: String,
    pub update_installing: bool,
    pub extension_cache: quark::extensions::ExtensionCache,
    pub extension_url: String,
    pub extension_busy: bool,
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
            scroll_edit_modal: 0.0,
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
            mygames_filter: MyGamesFilter::All,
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
            disk: None,
            disk_error: None,
            disk_loading: false,
            running: HashMap::new(),
            launching: HashSet::new(),
            lib_runtimes: Vec::new(),
            steam_import_done: false,
            settings_search: String::new(),
            update_installing: false,
            extension_cache,
            extension_url: String::new(),
            extension_busy: false,
        };
        if demo && app.library.load_error.is_none() {
            // La démo n'écrit rien : rien à sauvegarder.
        }
        // Les sessions actives laissées par une fermeture brutale sont
        // récupérées par le cœur au chargement.
        if !demo {
            let logs_root = config::data_dir().join("logs");
            let recovered = session::recover_stale_sessions_in(&logs_root, &mut app.library);
            if recovered > 0 {
                let _ = app.save_now();
            }
        }
        app
    }

    pub fn theme(&self) -> Theme {
        Theme::from_id(&self.library.settings.theme)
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
        next
    }

    pub fn toast(&mut self, message: impl Into<String>, error: bool) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast {
            id,
            message: message.into(),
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
            self.jobs.store_load();
        }
    }

    pub fn refresh_store(&mut self) {
        if self.store_refreshing {
            return;
        }
        self.store_refreshing = true;
        self.jobs.store_refresh();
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
        let detail = self.detail.as_mut().expect("détail");
        detail.tab = match self.library.settings.detail_tab {
            quark::config::DetailTab::Notes => GameTab::Notes,
            quark::config::DetailTab::Launch => GameTab::Launch,
            quark::config::DetailTab::Log => GameTab::Log,
            quark::config::DetailTab::News => GameTab::News,
            quark::config::DetailTab::History => GameTab::Activity,
            _ => GameTab::Overview,
        };
        self.load_detail_for_tab();
    }

    pub fn close_detail(&mut self) {
        if let Some(detail) = self.detail.take() {
            self.view = detail.from;
            self.scroll_reset();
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
        self.load_detail_for_tab();
    }

    fn load_detail_for_tab(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let game_id = detail.game_id.clone();
        let tab = detail.tab;
        match tab {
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
            GameTab::Saves => {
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
                if !already && let Some(detail) = self.detail.as_mut() {
                    detail.shots_loading = true;
                    self.jobs.list_shots(game_id);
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

    pub fn extension_remove(&mut self, url: &str) {
        let before = self.library.settings.extension_sources.len();
        self.library
            .settings
            .extension_sources
            .retain(|source| source != url);
        if self.library.settings.extension_sources.len() != before {
            self.mark_dirty();
            let sources = self.library.settings.extension_sources.clone();
            self.extension_cache = if self.demo {
                quark::extensions::ExtensionCache::default()
            } else {
                quark::extensions::load_cache(&sources)
            };
            self.toast(tr("ext.removed"), false);
        }
    }

    pub fn extension_toggle_site(&mut self, uid: &str, enabled: bool) {
        let disabled = &mut self.library.settings.disabled_sites;
        if enabled {
            disabled.retain(|site| site != uid);
        } else if !disabled.iter().any(|site| site == uid) {
            disabled.push(uid.to_string());
        }
        self.mark_dirty();
    }

    pub fn export_profile(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let directory = config::data_dir().join("profiles");
        if let Err(error) = std::fs::create_dir_all(&directory) {
            self.toast(format!("{} : {error}", tr("toast.error")), true);
            return;
        }
        let path = directory.join(format!("quark-profile-{}.json", config::now_ts()));
        let profile = quark::profile::Profile::from_library(&self.library);
        match profile.write(&path) {
            Ok(()) => {
                let message = tf("profile.exported", &[("path", &path.display().to_string())]);
                self.toast(message, false);
            }
            Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
        }
    }

    pub fn open_profile_import_picker(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let directory = config::data_dir().join("profiles");
        let _ = std::fs::create_dir_all(&directory);
        let start = directory.is_dir().then_some(directory);
        self.open_pick_file(PickPurpose::Exe(PickTarget::ProfileImport), start);
    }

    pub fn import_profile(&mut self, path: &Path) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let profile = match quark::profile::Profile::load(path) {
            Ok(profile) => profile,
            Err(error) => {
                self.toast(format!("{} : {error}", tr("toast.error")), true);
                return;
            }
        };
        let mut library = self.library.clone();
        let report = match profile.apply(
            &mut library,
            quark::profile::ImportMode::Merge,
            quark::profile::ImportCategories::default(),
        ) {
            Ok(report) => report,
            Err(error) => {
                self.toast(format!("{} : {error}", tr("toast.error")), true);
                return;
            }
        };
        let previous = std::mem::replace(&mut self.library, library);
        i18n::set_language(self.library.settings.ui_language);
        self.mark_dirty();
        if let Err(error) = self.save_now() {
            self.library = previous;
            i18n::set_language(self.library.settings.ui_language);
            self.toast(format!("{} : {error}", tr("toast.error")), true);
            return;
        }
        let message = tf("profile.imported", &[("n", &report.matched.to_string())]);
        self.toast(message, false);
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

    pub fn take_screenshot(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(detail) = self.detail.as_mut() else {
            return;
        };
        if detail.shots_capturing {
            return;
        }
        detail.shots_capturing = true;
        let game_id = detail.game_id.clone();
        self.jobs.capture_shot(game_id);
    }

    pub fn open_shot(&self, shot: &Shot) {
        open_external(&shot.path.display().to_string());
    }

    pub fn open_shot_folder(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let dir = crate::shots::game_dir(&detail.game_id);
        let _ = std::fs::create_dir_all(&dir);
        open_external(&dir.display().to_string());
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
            gamescope: game.launch.gamescope,
            gamescope_width: game.launch.gamescope_width.to_string(),
            gamescope_height: game.launch.gamescope_height.to_string(),
            prime: game.launch.prime,
            wrapper: game.launch.wrapper.clone(),
            pre_launch: game.launch.pre_launch_script.clone(),
            thunderstore: game.mod_sources.thunderstore.clone(),
            gamebanana: game.mod_sources.gamebanana.clone(),
            nexus: game.mod_sources.nexus.clone(),
            error: None,
        };
        self.modal = Some(Modal::Edit(Box::new(form)));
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
        let mut game = Game::new(name, exe);
        game.args = args;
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
        let id = game.id.clone();
        self.library.games.push(game);
        self.modal = None;
        self.mark_dirty();
        self.toast(tr("toast.added"), false);
        self.open_detail(&id);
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
            gamescope: form.gamescope,
            gamescope_width: form.gamescope_width.clone(),
            gamescope_height: form.gamescope_height.clone(),
            prime: form.prime,
            wrapper: form.wrapper.clone(),
            pre_launch: form.pre_launch.clone(),
            thunderstore: form.thunderstore.clone(),
            gamebanana: form.gamebanana.clone(),
            nexus: form.nexus.clone(),
            error: form.error.clone(),
        };
        if form_data.name.trim().is_empty() {
            if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                form.error = Some(tr("add.nameRequired").to_string());
            }
            return;
        }
        let settings = self.library.settings.clone();
        let Some(game) = self.library.get_mut(&form_data.game_id) else {
            self.modal = None;
            return;
        };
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
        game.refresh_inherited_touched(&settings, &[]);
        self.modal = None;
        self.mark_dirty();
        self.toast(tr("toast.saved"), false);
    }

    pub fn request_confirm(&mut self, confirm: ConfirmState) {
        self.modal = Some(Modal::Confirm(confirm));
    }

    pub fn confirm_action(&mut self) {
        let Some(Modal::Confirm(confirm)) = self.modal.take() else {
            return;
        };
        match confirm.action {
            ConfirmAction::RemoveGame(id) => {
                if self.running.contains_key(&id) || self.launching.contains(&id) {
                    self.toast(tr("detail.playingNow"), true);
                    return;
                }
                let before = self.library.games.len();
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
                    self.mark_dirty();
                    self.toast(tr("toast.removed"), false);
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
                if self.proton_busy.contains(&channel) {
                    return;
                }
                self.proton_busy.insert(channel.clone());
                let message = tf("proton.removing", &[("name", &label)]);
                self.toast(message, false);
                self.jobs.proton_remove(channel);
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
        if matches!(self.modal, Some(Modal::Add(_)) | Some(Modal::Edit(_)))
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
            PickPurpose::Exe(target) => PickPurpose::Exe(match target {
                PickTarget::AddExe => PickTarget::AddExe,
                PickTarget::ProfileImport => PickTarget::ProfileImport,
                _ => PickTarget::EditExe,
            }),
            PickPurpose::Folder(target) => PickPurpose::Folder(match target {
                PickTarget::EditPrefix => PickTarget::EditPrefix,
                _ => PickTarget::SettingsSaveRoot,
            }),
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
                    if report.added > 0 || report.updated > 0 {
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
        if query.is_empty() {
            self.store_results = None;
            self.store_searching = false;
            self.store_query_sent.clear();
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
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            BackendEvent::ProtonRemoved { channel, result } => {
                self.proton_busy.remove(&channel);
                self.proton_progress.remove(&channel);
                self.proton_loaded = false;
                self.jobs.proton_status();
                match result {
                    Ok(()) => self.toast(tr("proton.removed"), false),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
                }
            }
            BackendEvent::ProtonRepaired { channel, result } => {
                self.proton_busy.remove(&channel);
                self.proton_loaded = false;
                self.jobs.proton_status();
                match result {
                    Ok(message) => self.toast(message, false),
                    Err(error) => self.toast(format!("{} : {error}", tr("toast.error")), true),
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
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.backups_loading = false;
                    detail.backups = Some(result);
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
                if created && !error && !self.demo && self.library.settings.notify_save_done {
                    let _ = crate::notify::notify("Quark", &message);
                }
                self.toast(message, error);
            }
            BackendEvent::SteamLaunched {
                game_id,
                label,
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
                        label,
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
                label,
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
                        label,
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
                    match result {
                        Ok(shot) => {
                            let list = detail.shots.get_or_insert_with(Vec::new);
                            list.retain(|existing| existing.path != shot.path);
                            list.insert(0, shot);
                            self.toast(tr("shots.saved"), false);
                        }
                        Err(error) => {
                            self.toast(format!("{} : {}", tr("toast.error"), error), true);
                        }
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
            BackendEvent::ModUpdates { game_id, result } => {
                if let Some(detail) = self.detail.as_mut()
                    && detail.game_id == game_id
                {
                    detail.mod_updates_loading = false;
                    detail.mod_updates = Some(result);
                }
            }
            BackendEvent::Toast { message, error } => self.toast(message, error),
        }
    }

    /// Travail périodique : sauvegarde différée, carrousel, recherche, etc.
    pub fn tick(&mut self) {
        self.flush_if_due();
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
        if !self.steam_import_done && !self.demo {
            self.steam_import_done = true;
            if self.library.settings.steam_auto_import
                && let Ok(report) = backend::import_steam_installed(&mut self.library)
                && (report.added > 0 || report.updated > 0)
            {
                self.mark_dirty();
            }
        }
        if let Some(due) = self.store_search_due
            && Instant::now() >= due
        {
            self.store_search_due = None;
            if self.store_query.trim() != self.store_query_sent {
                self.store_search_now();
            }
        }
    }

    pub fn on_store_query_changed(&mut self) {
        let query = self.store_query.trim().to_string();
        if query.is_empty() {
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
        games.sort_by(|a, b| {
            let a_has = a.last_played.unwrap_or(0);
            let b_has = b.last_played.unwrap_or(0);
            b.favorite
                .cmp(&a.favorite)
                .then(b_has.cmp(&a_has))
                .then(b.playtime_secs.cmp(&a.playtime_secs))
        });
        games.truncate(5);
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
                } else if self.modal.is_some() {
                    // Une confirmation ou un formulaire se ferme avec Échap.
                    self.modal = None;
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
            if press.key == Key::F12 && self.detail.is_some() {
                self.take_screenshot();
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
