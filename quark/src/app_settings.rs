//! Réglages d'un jeu (modale à sept onglets) et modale « Personnaliser ».
//!
//! État local et actions repris de l'ancienne interface Tauri
//! (`ui/game-settings.js`, `ui/dialogs.js`, `src/features/settings.rs`) :
//! instantané des modifications en attente, valeurs par défaut globales,
//! préréglages gamescope/MangoHud, sauvegardes Ludusavi et cloud, DLL,
//! métadonnées et sources de mods.

use crate::app::{
    App, ConfirmAction, ConfirmState, MetadataSearchKind, Modal, PickPurpose, PickTarget,
};
use crate::extra_cloud;
use crate::extra_metadata::{self, ArtworkCandidates};
use crate::i18n::tr;
use crate::icons::Icon;
use quark::config::{
    self, AnticheatMode, AssetKind, DetailTab, DllOverride, EnvVar, Game, LaunchOptions,
    MangoHudOptions, ModSources, ProtonMode, Settings, WineSync,
};
use quark::gog_saves::{self, SaveCandidate};
use quark::ludusavi::BackupEntry;
use quark::proton;
use std::path::{Path, PathBuf};

/// Interrupteurs MangoHud, dans l'ordre de `MangoHudOptions` et de l'ancienne
/// interface Tauri (`MANGO_TOGGLES`).
pub const MANGO_TOGGLE_COUNT: usize = 20;

/// Clés des interrupteurs MangoHud, dans l'ordre de `MangoHudForm::flags`.
pub const MANGO_FLAG_KEYS: [&str; MANGO_TOGGLE_COUNT] = [
    "fps",
    "frame_time",
    "gpu_stats",
    "cpu_stats",
    "gpu_temp",
    "cpu_temp",
    "gpu_load",
    "cpu_load",
    "ram",
    "vram",
    "battery",
    "network",
    "fan",
    "resolution",
    "engine",
    "api",
    "refresh_rate",
    "gpu_name",
    "vulkan_driver",
    "wine",
];

/// Champs texte du formulaire MangoHud. Les nombres restent des chaînes pour
/// laisser l'utilisateur taper librement ; ils sont bornés à l'enregistrement,
/// comme dans le cœur.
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
    pub fn from_options(options: &MangoHudOptions) -> Self {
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

    pub fn to_options(&self) -> MangoHudOptions {
        let defaults = MangoHudOptions::default();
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
        let mut options = MangoHudOptions {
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

    /// Réinitialise un champ (ou un interrupteur) sur les valeurs par défaut.
    pub fn reset_field(&mut self, field: &str, options: &MangoHudOptions) {
        let defaults = MangoHudForm::from_options(options);
        match field {
            "position" => self.position = defaults.position,
            "font_size" => self.font_size = defaults.font_size,
            "background_alpha" => self.background_alpha = defaults.background_alpha,
            "toggle_key" => self.toggle_key = defaults.toggle_key,
            "fps_limit" => self.fps_limit = defaults.fps_limit,
            "fps_color" => self.fps_color = defaults.fps_color,
            _ => {
                if let Some(index) = MANGO_FLAG_KEYS.iter().position(|key| *key == field) {
                    self.flags[index] = defaults.flags[index];
                }
            }
        }
    }

    pub fn preview_text(&self) -> String {
        self.config_preview()
            .unwrap_or_else(|| tr("edit.mangoDefaults").to_string())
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

/// Choix de Proton dans le formulaire d'édition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtonEdit {
    Default,
    Native,
    Runtime(String),
}

impl ProtonEdit {
    /// Valeur de la liste déroulante Tauri : `default`, `native` ou la clé du
    /// runtime telle quelle.
    pub fn choice(&self) -> String {
        match self {
            ProtonEdit::Default => "default".to_string(),
            ProtonEdit::Native => "native".to_string(),
            ProtonEdit::Runtime(key) => key.clone(),
        }
    }

    pub fn from_choice(value: &str) -> Self {
        match value {
            "default" | "" => ProtonEdit::Default,
            "native" => ProtonEdit::Native,
            other => ProtonEdit::Runtime(other.to_string()),
        }
    }

    pub fn from_mode(mode: &ProtonMode) -> Self {
        match mode {
            ProtonMode::Default => ProtonEdit::Default,
            ProtonMode::Native => ProtonEdit::Native,
            ProtonMode::Runtime(key) => ProtonEdit::Runtime(key.clone()),
        }
    }

    pub fn to_mode(&self) -> ProtonMode {
        match self {
            ProtonEdit::Default => ProtonMode::Default,
            ProtonEdit::Native => ProtonMode::Native,
            ProtonEdit::Runtime(key) => ProtonMode::Runtime(key.clone()),
        }
    }

    /// Libellé lisible pour le badge de compatibilité, comme `protonLabel`.
    pub fn label(&self, selected: Option<&str>, runtimes: &[proton::ProtonRuntime]) -> String {
        if *self == ProtonEdit::Default && selected.is_none() {
            return tr("gs.protonAuto").to_string();
        }
        match self {
            ProtonEdit::Default => "Auto".to_string(),
            ProtonEdit::Native => tr("launch.native").to_string(),
            ProtonEdit::Runtime(key) => proton::resolve_runtime(key, runtimes)
                .map(|runtime| runtime.name.clone())
                .unwrap_or_else(|| key.clone()),
        }
    }
}

/// Onglets de la modale des réglages d'un jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameSettingsTab {
    Compatibility,
    Graphics,
    MangoHud,
    Launch,
    Saves,
    Data,
    Dll,
}

impl GameSettingsTab {
    pub const ALL: [GameSettingsTab; 7] = [
        GameSettingsTab::Compatibility,
        GameSettingsTab::Graphics,
        GameSettingsTab::MangoHud,
        GameSettingsTab::Launch,
        GameSettingsTab::Saves,
        GameSettingsTab::Data,
        GameSettingsTab::Dll,
    ];

    pub fn id(self) -> &'static str {
        match self {
            GameSettingsTab::Compatibility => "compatibility",
            GameSettingsTab::Graphics => "graphics",
            GameSettingsTab::MangoHud => "mangohud",
            GameSettingsTab::Launch => "launch",
            GameSettingsTab::Saves => "saves",
            GameSettingsTab::Data => "data",
            GameSettingsTab::Dll => "dll",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GameSettingsTab::Compatibility => tr("gs.tabCompatibility"),
            GameSettingsTab::Graphics => tr("gs.tabGraphics"),
            GameSettingsTab::MangoHud => "MangoHud",
            GameSettingsTab::Launch => tr("gs.tabLaunch"),
            GameSettingsTab::Saves => tr("gs.savesTab"),
            GameSettingsTab::Data => tr("gs.tabData"),
            GameSettingsTab::Dll => tr("x.dll"),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            GameSettingsTab::Compatibility => Icon::Wine,
            GameSettingsTab::Graphics => Icon::Scaling,
            GameSettingsTab::MangoHud => Icon::Activity,
            GameSettingsTab::Launch => Icon::Play,
            GameSettingsTab::Saves => Icon::Database,
            GameSettingsTab::Data => Icon::Database,
            GameSettingsTab::Dll => Icon::Settings,
        }
    }
}

/// Valeurs par défaut globales proposées par le bouton « Par défaut » de
/// chaque réglage (`game_defaults` dans Tauri).
#[derive(Clone, Debug)]
pub struct GameSettingsDefaults {
    pub args: String,
    pub proton: ProtonEdit,
    pub prefix: Option<String>,
    pub anticheat: AnticheatMode,
    pub launch: LaunchOptions,
    pub umu: bool,
    pub proton_log: bool,
    pub env: Vec<EnvVar>,
    pub tabs: Vec<DetailTab>,
}

impl GameSettingsDefaults {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            args: settings.default_args.clone(),
            proton: settings
                .default_proton
                .as_ref()
                .map(|key| ProtonEdit::Runtime(key.clone()))
                .unwrap_or(ProtonEdit::Default),
            prefix: settings.default_prefix.clone(),
            anticheat: settings.default_anticheat,
            launch: settings.default_launch.clone(),
            umu: settings.default_umu,
            proton_log: settings.default_proton_log,
            env: settings.default_env.clone(),
            tabs: if settings.default_tabs.is_empty() {
                DetailTab::ALL.to_vec()
            } else {
                settings.default_tabs.clone()
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSnapshot {
    pub gamemode: bool,
    pub mangohud: bool,
    pub gamescope: bool,
    pub gamescope_width: i64,
    pub gamescope_height: i64,
    pub gamescope_fsr: bool,
    pub gamescope_hdr: bool,
    pub gamescope_vrr: bool,
    pub gamescope_fps: i64,
    pub prime: bool,
    pub wrapper: String,
    pub pre_launch_script: String,
    pub wine_sync: WineSync,
    pub mangohud_options: MangoHudOptions,
}

/// Instantané comparable des champs enregistrés par la modale. Équivalent de
/// `JSON.stringify(patch())` dans Tauri : les champs sont normalisés comme à
/// l'enregistrement pour que « Modifications non enregistrées » n'apparaisse
/// que sur une vraie différence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSettingsSnapshot {
    pub name: String,
    pub exe: String,
    pub args: String,
    pub proton: ProtonEdit,
    pub prefix: Option<String>,
    pub anticheat: AnticheatMode,
    pub umu: bool,
    pub umu_game_id: String,
    pub proton_log: bool,
    pub launch: LaunchSnapshot,
    pub env: Vec<(String, String)>,
    pub steam_app_id: Option<i64>,
    pub sgdb_id: Option<i64>,
    pub rawg_id: Option<i64>,
    pub igdb_id: Option<i64>,
    pub dll_source: Option<String>,
    /// Overrides DLL sérialisés (nom=modes) : toute modification dans l'onglet
    /// DLL marque ainsi la modale comme non enregistrée.
    pub dll_overrides: String,
    pub tabs: Vec<DetailTab>,
    pub mod_sources: (String, String, String),
}

/// État de l'onglet Sauvegardes de la modale des réglages.
#[derive(Clone, Debug, Default)]
pub struct SettingsSavesState {
    /// `None` = pas encore chargé (« Charger »), `Some(Err)` = erreur Ludusavi.
    pub entries: Option<Result<Vec<BackupEntry>, String>>,
    pub busy: bool,
    pub preview: String,
    pub candidates: Option<Vec<SaveCandidate>>,
    pub conflict: String,
}

/// Formulaire de la modale des réglages d'un jeu (`Modal::Edit`).
pub struct EditGameForm {
    pub game_id: String,
    pub tab: GameSettingsTab,
    pub search: String,
    pub name: String,
    pub exe: String,
    pub args: String,
    pub proton: ProtonEdit,
    pub prefix: String,
    pub umu: bool,
    pub umu_game_id: String,
    pub proton_log: bool,
    pub anticheat: AnticheatMode,
    pub gamemode: bool,
    pub mangohud: bool,
    pub mangohud_options: MangoHudForm,
    pub gamescope: bool,
    pub gamescope_width: String,
    pub gamescope_height: String,
    pub gamescope_fsr: bool,
    pub gamescope_hdr: bool,
    pub gamescope_vrr: bool,
    pub gamescope_fps: String,
    pub prime: bool,
    pub wrapper: String,
    pub pre_launch: String,
    pub wine_sync: WineSync,
    pub env: Vec<EnvVar>,
    pub dll_source: String,
    pub dll_overrides: Vec<DllOverride>,
    pub dll_input: String,
    pub dlls: Option<Result<Vec<crate::extra_maintenance::DllCandidate>, String>>,
    pub dlls_loading: bool,
    pub meta: EditMetaState,
    pub steam_app_id: String,
    pub rawg_id: String,
    pub igdb_id: String,
    pub sgdb_id: String,
    pub tabs: Vec<DetailTab>,
    pub thunderstore: String,
    pub gamebanana: String,
    pub nexus: String,
    // --- état local de la modale, non enregistré ---
    pub ratio_locked: bool,
    pub ratio: f32,
    pub confirm_discard: bool,
    pub dirty: bool,
    pub original: GameSettingsSnapshot,
    pub defaults: GameSettingsDefaults,
    pub initial_proton: String,
    pub compat_selected: Option<String>,
    pub compat_url: Option<String>,
    pub inherited: Vec<String>,
    pub saves: SettingsSavesState,
}

/// Identifiant numérique facultatif du formulaire.
fn parse_optional_id<T: std::str::FromStr>(value: &str) -> Result<Option<T>, ()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed.parse::<T>().map(Some).map_err(|_| ())
}

fn snapshot_number(value: &str) -> Option<i64> {
    value.trim().parse::<i64>().ok()
}

fn gamescope_dim(value: &str, fallback: i64) -> i64 {
    match snapshot_number(value) {
        Some(0) | None => fallback,
        Some(number) => number,
    }
}

fn gamescope_fps_value(value: &str) -> i64 {
    snapshot_number(value).unwrap_or(0)
}

/// `DLL_OVERRIDES_VAR` sans tenir compte de la casse.
fn is_dll_var(name: &str) -> bool {
    name.eq_ignore_ascii_case(config::DLL_OVERRIDES_VAR)
}

impl EditGameForm {
    pub fn from_game(
        settings: &Settings,
        game: &Game,
        tab: GameSettingsTab,
        runtimes: &[proton::ProtonRuntime],
    ) -> Self {
        let defaults = GameSettingsDefaults::from_settings(settings);
        // Les clés héritées (nom du dossier Proton de l'interface Tauri) sont
        // ramenées vers le runtime détecté correspondant ; une clé inconnue
        // reste affichée telle quelle pour ne rien perdre.
        let proton = match ProtonEdit::from_mode(&game.proton) {
            ProtonEdit::Runtime(key) => {
                ProtonEdit::Runtime(proton::normalize_runtime_key(&key, runtimes))
            }
            other => other,
        };
        let initial_proton = proton.choice();
        let compat_selected = match &proton {
            ProtonEdit::Runtime(key) => Some(
                proton::resolve_runtime(key, runtimes)
                    .map(|runtime| runtime.name.clone())
                    .unwrap_or_else(|| key.clone()),
            ),
            _ => None,
        };
        let compat_url = game
            .steam_app_id
            .map(|app_id| format!("https://www.protondb.com/app/{app_id}"));
        let mut form = Self {
            game_id: game.id.clone(),
            tab,
            search: String::new(),
            name: game.name.clone(),
            exe: game.exe.clone(),
            args: game.args.clone(),
            proton,
            prefix: game.prefix.clone().unwrap_or_default(),
            umu: game.umu,
            umu_game_id: game.umu_game_id.clone(),
            proton_log: game.proton_log,
            anticheat: game.anticheat,
            gamemode: game.launch.gamemode,
            mangohud: game.launch.mangohud,
            mangohud_options: MangoHudForm::from_options(&game.launch.mangohud_options),
            gamescope: game.launch.gamescope,
            gamescope_width: game.launch.gamescope_width.to_string(),
            gamescope_height: game.launch.gamescope_height.to_string(),
            gamescope_fsr: game.launch.gamescope_fsr,
            gamescope_hdr: game.launch.gamescope_hdr,
            gamescope_vrr: game.launch.gamescope_vrr,
            gamescope_fps: game.launch.gamescope_fps.to_string(),
            prime: game.launch.prime,
            wrapper: game.launch.wrapper.clone(),
            pre_launch: game.launch.pre_launch_script.clone(),
            wine_sync: game.launch.wine_sync,
            env: game
                .env
                .iter()
                .filter(|variable| !is_dll_var(&variable.name))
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
            thunderstore: game.mod_sources.thunderstore.clone(),
            gamebanana: game.mod_sources.gamebanana.clone(),
            nexus: game.mod_sources.nexus.clone(),
            ratio_locked: false,
            ratio: 16.0 / 9.0,
            confirm_discard: false,
            dirty: false,
            original: GameSettingsSnapshot {
                name: String::new(),
                exe: String::new(),
                args: String::new(),
                proton: ProtonEdit::Default,
                prefix: None,
                anticheat: AnticheatMode::None,
                umu: false,
                umu_game_id: String::new(),
                proton_log: false,
                launch: LaunchSnapshot {
                    gamemode: false,
                    mangohud: false,
                    gamescope: false,
                    gamescope_width: 1920,
                    gamescope_height: 1080,
                    gamescope_fsr: false,
                    gamescope_hdr: false,
                    gamescope_vrr: false,
                    gamescope_fps: 0,
                    prime: false,
                    wrapper: String::new(),
                    pre_launch_script: String::new(),
                    wine_sync: WineSync::none(),
                    mangohud_options: MangoHudOptions::default(),
                },
                env: Vec::new(),
                steam_app_id: None,
                sgdb_id: None,
                rawg_id: None,
                igdb_id: None,
                dll_source: None,
                dll_overrides: String::new(),
                tabs: Vec::new(),
                mod_sources: (String::new(), String::new(), String::new()),
            },
            defaults,
            initial_proton,
            compat_selected,
            compat_url,
            inherited: game.matches_defaults(settings),
            saves: SettingsSavesState::default(),
        };
        form.original = form.snapshot();
        form
    }

    /// Copie normalisée des champs, comme `patch()` dans Tauri.
    pub fn snapshot(&self) -> GameSettingsSnapshot {
        let prefix = self.prefix.trim();
        let dll_source = self.dll_source.trim();
        GameSettingsSnapshot {
            name: self.name.trim().to_string(),
            exe: self.exe.trim().to_string(),
            args: self.args.clone(),
            proton: self.proton.clone(),
            prefix: (!prefix.is_empty()).then(|| prefix.to_string()),
            anticheat: self.anticheat,
            umu: self.umu,
            umu_game_id: self.umu_game_id.clone(),
            proton_log: self.proton_log,
            launch: LaunchSnapshot {
                gamemode: self.gamemode,
                mangohud: self.mangohud,
                gamescope: self.gamescope,
                gamescope_width: gamescope_dim(&self.gamescope_width, 1920),
                gamescope_height: gamescope_dim(&self.gamescope_height, 1080),
                gamescope_fsr: self.gamescope_fsr,
                gamescope_hdr: self.gamescope_hdr,
                gamescope_vrr: self.gamescope_vrr,
                gamescope_fps: gamescope_fps_value(&self.gamescope_fps),
                prime: self.prime,
                wrapper: self.wrapper.clone(),
                pre_launch_script: self.pre_launch.clone(),
                wine_sync: self.wine_sync,
                mangohud_options: self.mangohud_options.to_options(),
            },
            env: self
                .env
                .iter()
                .filter(|variable| {
                    let name = variable.name.trim();
                    !name.is_empty() && !is_dll_var(name)
                })
                .map(|variable| {
                    (
                        variable.name.trim().to_string(),
                        variable.value.trim().to_string(),
                    )
                })
                .collect(),
            steam_app_id: snapshot_number(&self.steam_app_id),
            sgdb_id: snapshot_number(&self.sgdb_id),
            rawg_id: snapshot_number(&self.rawg_id),
            igdb_id: snapshot_number(&self.igdb_id),
            dll_source: (!dll_source.is_empty()).then(|| dll_source.to_string()),
            dll_overrides: config::dll_overrides_value(&self.dll_overrides),
            tabs: DetailTab::ALL
                .iter()
                .copied()
                .filter(|tab| self.tabs.contains(tab))
                .collect(),
            mod_sources: (
                self.thunderstore.clone(),
                self.gamebanana.clone(),
                self.nexus.clone(),
            ),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.snapshot() != self.original
    }

    pub fn refresh_dirty(&mut self) {
        self.dirty = self.is_dirty();
    }

    /// Chemin possède-t-il une valeur par défaut globale (bouton « Par
    /// défaut ») ? Comme `hasDefault(path)` dans Tauri.
    pub fn has_default(&self, path: &str) -> bool {
        match path {
            "args" | "proton" | "prefix" | "anticheat" | "umu" | "proton_log" | "env" | "tabs" => {
                true
            }
            "launch.gamemode"
            | "launch.mangohud"
            | "launch.gamescope"
            | "launch.gamescope_width"
            | "launch.gamescope_height"
            | "launch.gamescope_fsr"
            | "launch.gamescope_hdr"
            | "launch.gamescope_vrr"
            | "launch.gamescope_fps"
            | "launch.prime"
            | "launch.wrapper"
            | "launch.pre_launch_script"
            | "launch.wine_sync"
            | "launch.wine_sync.esync"
            | "launch.wine_sync.fsync"
            | "launch.wine_sync.ntsync" => true,
            other => other
                .strip_prefix("launch.mangohud_options.")
                .is_some_and(|field| {
                    matches!(
                        field,
                        "position"
                            | "font_size"
                            | "background_alpha"
                            | "toggle_key"
                            | "fps_limit"
                            | "fps_color"
                    ) || MANGO_FLAG_KEYS.contains(&field)
                }),
        }
    }

    /// Réinitialise un réglage sur la valeur par défaut globale.
    pub fn apply_default(&mut self, path: &str) {
        let defaults = self.defaults.clone();
        match path {
            "args" => self.args = defaults.args,
            "proton" => self.proton = defaults.proton,
            "prefix" => self.prefix = defaults.prefix.unwrap_or_default(),
            "anticheat" => self.anticheat = defaults.anticheat,
            "umu" => self.umu = defaults.umu,
            "proton_log" => self.proton_log = defaults.proton_log,
            "env" => {
                // Le menu DLL overrides fait partie des valeurs par défaut :
                // il est réalimenté depuis WINEDLLOVERRIDES de `default_env`.
                self.dll_overrides = config::dll_overrides_from_env(&defaults.env);
                self.env = defaults
                    .env
                    .into_iter()
                    .filter(|variable| !is_dll_var(&variable.name))
                    .collect();
            }
            "tabs" => self.tabs = defaults.tabs,
            "launch.gamemode" => self.gamemode = defaults.launch.gamemode,
            "launch.mangohud" => self.mangohud = defaults.launch.mangohud,
            "launch.gamescope" => self.gamescope = defaults.launch.gamescope,
            "launch.gamescope_width" => {
                self.gamescope_width = defaults.launch.gamescope_width.to_string()
            }
            "launch.gamescope_height" => {
                self.gamescope_height = defaults.launch.gamescope_height.to_string()
            }
            "launch.gamescope_fsr" => self.gamescope_fsr = defaults.launch.gamescope_fsr,
            "launch.gamescope_hdr" => self.gamescope_hdr = defaults.launch.gamescope_hdr,
            "launch.gamescope_vrr" => self.gamescope_vrr = defaults.launch.gamescope_vrr,
            "launch.gamescope_fps" => {
                self.gamescope_fps = defaults.launch.gamescope_fps.to_string()
            }
            "launch.prime" => self.prime = defaults.launch.prime,
            "launch.wrapper" => self.wrapper = defaults.launch.wrapper,
            "launch.pre_launch_script" => self.pre_launch = defaults.launch.pre_launch_script,
            "launch.wine_sync" => self.wine_sync = defaults.launch.wine_sync,
            "launch.wine_sync.esync" => self.wine_sync.esync = defaults.launch.wine_sync.esync,
            "launch.wine_sync.fsync" => self.wine_sync.fsync = defaults.launch.wine_sync.fsync,
            "launch.wine_sync.ntsync" => self.wine_sync.ntsync = defaults.launch.wine_sync.ntsync,
            other => {
                if let Some(field) = other.strip_prefix("launch.mangohud_options.") {
                    self.mangohud_options
                        .reset_field(field, &defaults.launch.mangohud_options);
                }
            }
        }
    }

    /// Préréglages rapides gamescope (`applyPreset` dans Tauri).
    pub fn apply_gamescope_preset(&mut self, name: &str) {
        self.gamescope = true;
        match name {
            "deck" => {
                self.gamescope_width = "1280".to_string();
                self.gamescope_height = "800".to_string();
            }
            "40" | "90" => self.gamescope_fps = name.to_string(),
            "hdr" => self.gamescope_hdr = true,
            "vrr" => self.gamescope_vrr = true,
            _ => {}
        }
    }

    /// Préréglages MangoHud : active le HUD et applique les interrupteurs.
    pub fn apply_mango_preset(&mut self, preset: MangoPreset) {
        self.mangohud = true;
        self.mangohud_options.apply_preset(preset);
    }

    /// Verrouille ou déverrouille le ratio courant de gamescope.
    pub fn toggle_ratio_lock(&mut self) {
        if self.ratio_locked {
            self.ratio_locked = false;
        } else {
            let width = gamescope_dim(&self.gamescope_width, 1920);
            let height = gamescope_dim(&self.gamescope_height, 1080);
            self.ratio = if width > 0 && height > 0 {
                width as f32 / height as f32
            } else {
                16.0 / 9.0
            };
            self.ratio_locked = true;
        }
    }

    /// Recale la hauteur quand la largeur change et que le ratio est verrouillé.
    pub fn width_changed(&mut self) {
        if !self.ratio_locked {
            return;
        }
        let width = snapshot_number(&self.gamescope_width).unwrap_or(0) as f32;
        let ratio = if self.ratio > 0.0 {
            self.ratio
        } else {
            16.0 / 9.0
        };
        let height = ((width / ratio).round() as i64).max(1);
        self.gamescope_height = height.to_string();
    }

    /// Libellé du choix de Proton affiché dans le badge de compatibilité.
    pub fn proton_label(&self, runtimes: &[proton::ProtonRuntime]) -> String {
        if let ProtonEdit::Runtime(_) = &self.proton
            && let Some(selected) = self.compat_selected.as_deref()
            && self.initial_proton == self.proton.choice()
        {
            return selected.to_string();
        }
        self.proton.label(None, runtimes)
    }

    /// Bascule un onglet de fiche ; refuses de retirer le dernier onglet.
    /// Renvoie `false` si l'onglet n'a pas pu être décoché.
    pub fn toggle_tab(&mut self, tab: DetailTab) -> bool {
        if self.tabs.contains(&tab) {
            if self.tabs.len() <= 1 {
                return false;
            }
            self.tabs.retain(|current| *current != tab);
        } else {
            self.tabs.push(tab);
            self.tabs = DetailTab::ALL
                .iter()
                .copied()
                .filter(|current| self.tabs.contains(current))
                .collect();
        }
        true
    }

    pub fn override_active(&self, name: &str) -> bool {
        self.dll_overrides
            .iter()
            .any(|item| config::dll_name_eq(&item.name, name))
    }

    /// Coche ou décoche une DLL trouvée (`data-gs-dll`).
    pub fn set_dll_found(&mut self, name: &str, on: bool) {
        let index = self
            .dll_overrides
            .iter()
            .position(|item| config::dll_name_eq(&item.name, name));
        match (on, index) {
            (true, None) => self.dll_overrides.push(DllOverride {
                name: name.to_string(),
                native: true,
                builtin: true,
            }),
            (false, Some(index)) => {
                self.dll_overrides.remove(index);
            }
            _ => {}
        }
    }

    /// Ajoute des noms de DLL saisis (« winmm, d3d11 »).
    pub fn add_dll_names(&mut self, raw: &str) {
        for name in raw
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            if !self.override_active(name) {
                self.dll_overrides.push(DllOverride {
                    name: name.to_string(),
                    native: true,
                    builtin: true,
                });
            }
        }
    }
}

/// Onglets de la modale « Personnaliser ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomizeTab {
    Meta,
    Images,
}

/// Formulaire de la modale « Personnaliser » (`customizeModal` dans Tauri).
pub struct CustomizeForm {
    pub game_id: String,
    pub tab: CustomizeTab,
    pub name: String,
    pub developer: String,
    pub released: String,
    pub genres: String,
    pub tags: String,
    pub description: String,
    pub notes: String,
    pub art_query: String,
    /// Type d'illustration recherché (`None` = tous).
    pub art_kind: Option<AssetKind>,
    pub candidates: Option<Result<ArtworkCandidates, String>>,
    pub candidates_loading: bool,
    pub request_id: u64,
    pub auto_busy: bool,
}

impl CustomizeForm {
    pub fn from_game(game: &Game) -> Self {
        Self {
            game_id: game.id.clone(),
            tab: CustomizeTab::Images,
            name: game.name.clone(),
            developer: game.developer.clone(),
            released: game.released.clone(),
            genres: game.genres.join(", "),
            tags: game.tags.join(", "),
            description: game.description.clone(),
            notes: game.notes.clone(),
            art_query: game.name.clone(),
            art_kind: None,
            candidates: None,
            candidates_loading: false,
            request_id: 0,
            auto_busy: false,
        }
    }
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

impl App {
    // -----------------------------------------------------------------------
    // Ouverture et fermeture de la modale des réglages
    // -----------------------------------------------------------------------

    pub fn open_edit_modal(&mut self, game_id: &str) {
        self.open_edit_modal_at(game_id, GameSettingsTab::Compatibility);
    }

    pub fn open_edit_modal_at(&mut self, game_id: &str, tab: GameSettingsTab) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        self.lib_runtimes = proton::detect_runtimes();
        self.runtimes_loaded = true;
        self.scroll_edit_modal = 0.0;
        self.scroll_edit_content = 0.0;
        let form = EditGameForm::from_game(&self.library.settings, &game, tab, &self.lib_runtimes);
        self.modal = Some(Modal::Edit(Box::new(form)));
        self.edit_enter_tab(tab);
    }

    pub fn open_customize_modal(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id) else {
            return;
        };
        let form = CustomizeForm::from_game(game);
        self.modal = Some(Modal::Customize(Box::new(form)));
    }

    /// Charge les données paresseuses d'un onglet (sauvegardes, DLL), comme
    /// `showTab` dans Tauri.
    pub fn edit_enter_tab(&mut self, tab: GameSettingsTab) {
        let (needs_dll, needs_saves, root_set) = match self.modal.as_ref() {
            Some(Modal::Edit(form)) => {
                let needs_dll = tab == GameSettingsTab::Dll
                    && form.dlls.is_none()
                    && !form.dlls_loading
                    && !self.demo;
                let needs_saves = tab == GameSettingsTab::Saves
                    && form.saves.entries.is_none()
                    && !form.saves.busy;
                let root_set = self
                    .library
                    .settings
                    .save_root
                    .as_deref()
                    .is_some_and(|root| !root.trim().is_empty());
                (needs_dll, needs_saves, root_set)
            }
            _ => return,
        };
        if needs_saves && !root_set {
            if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                form.saves.entries = Some(Ok(Vec::new()));
            }
            return;
        }
        if needs_dll {
            self.edit_scan_dlls();
        }
        if needs_saves {
            self.edit_refresh_saves();
        }
    }

    /// Échap, croix, annuler ou clic sur le fond : demande confirmation si
    /// des modifications ne sont pas enregistrées.
    pub fn edit_request_close(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.as_mut() else {
            return;
        };
        form.refresh_dirty();
        if form.dirty {
            form.confirm_discard = !form.confirm_discard;
        } else {
            self.modal = None;
        }
    }

    /// Abandonne les modifications en cours (bouton « Fermer sans
    /// enregistrer »).
    pub fn edit_discard(&mut self) {
        self.modal = None;
    }

    // -----------------------------------------------------------------------
    // Enregistrement
    // -----------------------------------------------------------------------

    pub fn submit_edit(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.take() else {
            return;
        };
        let fail = |app: &mut App, form: Box<EditGameForm>, message: String| {
            app.toast(message, true);
            app.modal = Some(Modal::Edit(form));
        };
        let tabs: Vec<DetailTab> = DetailTab::ALL
            .iter()
            .copied()
            .filter(|tab| form.tabs.contains(tab))
            .collect();
        if tabs.is_empty() {
            return fail(self, form, tr("gs.keepTab").to_string());
        }
        let steam_app_id = match parse_optional_id::<u32>(&form.steam_app_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => return fail(self, form, tr("edit.invalidId").to_string()),
        };
        let rawg_id = match parse_optional_id::<u64>(&form.rawg_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => return fail(self, form, tr("edit.invalidId").to_string()),
        };
        let igdb_id = match parse_optional_id::<u64>(&form.igdb_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => return fail(self, form, tr("edit.invalidId").to_string()),
        };
        let sgdb_id = match parse_optional_id::<u64>(&form.sgdb_id) {
            Ok(value) => value.filter(|id| *id > 0),
            Err(()) => return fail(self, form, tr("edit.invalidId").to_string()),
        };
        if form.name.trim().is_empty() {
            return fail(self, form, tr("add.nameRequired").to_string());
        }
        let settings = self.library.settings.clone();
        let Some(game) = self.library.get_mut(&form.game_id) else {
            return;
        };
        let before = game.clone();
        let old_exe = game.exe.clone();
        game.name = form.name.trim().to_string();
        game.exe = form.exe.trim().to_string();
        if old_exe != game.exe {
            for installation in &mut game.installations {
                if installation.exe == old_exe {
                    installation.exe = game.exe.clone();
                }
            }
        }
        game.args = form.args.trim().to_string();
        if game.steam_launch_app_id().is_none() {
            game.proton = form.proton.to_mode();
        }
        game.prefix = if form.prefix.trim().is_empty() {
            None
        } else {
            Some(form.prefix.trim().to_string())
        };
        game.umu = form.umu;
        game.umu_game_id = form.umu_game_id.trim().to_string();
        game.proton_log = form.proton_log;
        game.anticheat = form.anticheat;
        game.launch.gamemode = form.gamemode;
        game.launch.mangohud = form.mangohud;
        game.launch.mangohud_options = form.mangohud_options.to_options();
        game.launch.gamescope = form.gamescope;
        game.launch.gamescope_width =
            gamescope_dim(&form.gamescope_width, 1920).clamp(320, 7680) as u32;
        game.launch.gamescope_height =
            gamescope_dim(&form.gamescope_height, 1080).clamp(200, 4320) as u32;
        game.launch.gamescope_fsr = form.gamescope_fsr;
        game.launch.gamescope_hdr = form.gamescope_hdr;
        game.launch.gamescope_vrr = form.gamescope_vrr;
        game.launch.gamescope_fps = gamescope_fps_value(&form.gamescope_fps).clamp(0, 1000) as u32;
        game.launch.prime = form.prime;
        game.launch.wrapper = form.wrapper.trim().to_string();
        game.launch.pre_launch_script = form.pre_launch.trim().to_string();
        game.launch.wine_sync = form.wine_sync;
        game.mod_sources = ModSources {
            thunderstore: form.thunderstore.trim().to_string(),
            gamebanana: form.gamebanana.trim().to_string(),
            nexus: form.nexus.trim().to_string(),
        };
        // Les overrides DLL (WINEDLLOVERRIDES) restent gérés par leur propre
        // éditeur : on les conserve tels quels pendant l'édition des variables.
        let mut env: Vec<EnvVar> = before
            .env
            .iter()
            .filter(|variable| is_dll_var(&variable.name))
            .cloned()
            .collect();
        for variable in &form.env {
            let name = variable.name.trim();
            if name.is_empty() || is_dll_var(name) {
                continue;
            }
            let value = variable.value.trim().to_string();
            if let Some(existing) = env
                .iter_mut()
                .find(|current| current.name.eq_ignore_ascii_case(name))
            {
                existing.value = value;
            } else {
                env.push(EnvVar::new(name, value));
            }
        }
        config::set_dll_overrides(&mut env, &form.dll_overrides);
        game.env = env;
        game.dll_source = if form.dll_source.trim().is_empty() {
            None
        } else {
            Some(form.dll_source.trim().to_string())
        };
        game.steam_app_id = steam_app_id;
        game.rawg_id = rawg_id;
        game.igdb_id = igdb_id;
        game.sgdb_id = sgdb_id;
        game.tabs = tabs;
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
        self.mark_dirty();
        self.save_background();
        self.toast(tr("toast.saved"), false);
    }

    // -----------------------------------------------------------------------
    // Onglet Sauvegardes (Ludusavi et cloud)
    // -----------------------------------------------------------------------

    /// Charge la liste des sauvegardes locales du jeu.
    pub fn edit_refresh_saves(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        if form.saves.busy {
            return;
        }
        let game_id = form.game_id.clone();
        let root_set = self
            .library
            .settings
            .save_root
            .as_deref()
            .is_some_and(|root| !root.trim().is_empty());
        if self.demo {
            if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                form.saves.entries = Some(Err(tr("toast.demoDisabled").to_string()));
            }
            return;
        }
        if !root_set {
            if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                form.saves.entries = Some(Ok(Vec::new()));
            }
            return;
        }
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.busy = true;
        }
        self.jobs
            .list_backups(game_id, game, self.library.settings.clone());
    }

    /// Crée une sauvegarde Ludusavi immédiate (`gs.savesBackupNow`).
    pub fn edit_backup_now(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        if form.saves.busy {
            return;
        }
        let root_set = self
            .library
            .settings
            .save_root
            .as_deref()
            .is_some_and(|root| !root.trim().is_empty());
        if quark::ludusavi::installed().is_none() || !root_set {
            return;
        }
        let game_id = form.game_id.clone();
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.busy = true;
        }
        self.jobs
            .backup_now(game_id, game, self.library.settings.clone());
    }

    /// Affiche l'aperçu des fichiers touchés par une sauvegarde.
    pub fn edit_preview_backup(&mut self, backup_id: &str) {
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        let game_id = form.game_id.clone();
        if self.demo {
            if let Some(Modal::Edit(form)) = self.modal.as_mut() {
                form.saves.preview = tr("toast.demoDisabled").to_string();
            }
            return;
        }
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.busy = true;
        }
        self.jobs.preview_restore(
            game_id,
            game,
            self.library.settings.clone(),
            backup_id.to_string(),
        );
    }

    /// Demande confirmation puis restaure une sauvegarde sans perdre la modale.
    pub fn edit_request_restore(&mut self, backup_id: &str) {
        let Some(Modal::Edit(form)) = self.modal.take() else {
            return;
        };
        let game_id = form.game_id.clone();
        self.return_modal = Some(Box::new(Modal::Edit(form)));
        self.modal = Some(Modal::Confirm(ConfirmState {
            title: tr("saves.restoreTitle").to_string(),
            body: tr("saves.restoreConfirm").to_string(),
            confirm_label: tr("saves.restore").to_string(),
            danger: true,
            action: ConfirmAction::RestoreBackup {
                game_id,
                backup_id: backup_id.to_string(),
            },
        }));
    }

    /// Choisit un dossier de destination puis exporte la sauvegarde.
    pub fn edit_begin_export(&mut self, backup_id: &str) {
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        let game_id = form.game_id.clone();
        self.restore_game_id = game_id;
        self.restore_export_id = Some(backup_id.to_string());
        let start = self
            .library
            .settings
            .save_root
            .as_deref()
            .map(str::trim)
            .filter(|root| !root.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_dir());
        self.open_pick_file(PickPurpose::Folder(PickTarget::LudusaviExportDir), start);
    }

    /// Détecte les dossiers de sauvegarde du jeu (souvenirs, presets, heuristique).
    pub fn edit_detect_saves(&mut self) {
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        let game_id = form.game_id.clone();
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(record) = self.active_provider_record(&game_id) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let Some(game) = self.library.get(&game_id).cloned() else {
            return;
        };
        let prefix = game.wine_prefix_path(&self.library.settings);
        if !prefix.join("drive_c").is_dir() {
            self.toast(tr("saves.prefixMissing"), true);
            return;
        }
        let current = quark::providers::cloud_saves::save_path_for(Some(&game), &record);
        let presets = gog_saves::load_presets(&config::config_dir().join("gog-save-presets.json"));
        let candidates = gog_saves::candidates(&game.name, &prefix, current.as_deref(), &presets);
        let empty = candidates.is_empty();
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.candidates = Some(candidates);
            form.saves.conflict.clear();
        }
        if empty {
            self.toast(tr("saves.detectNone"), true);
        }
    }

    /// Applique un dossier de sauvegarde à l'installation active, sans fermer
    /// la modale des réglages (`applySavePath` dans Tauri).
    pub fn edit_apply_save_path(&mut self, game_id: &str, raw: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let expanded = config::expand_tilde(raw.trim());
        let path = match quark::providers::cloud_saves::validate_save_path(Path::new(&expanded)) {
            Ok(path) => path,
            Err(error) => {
                self.toast(format!("{} : {error}", tr("toast.error")), true);
                return;
            }
        };
        let Some(key) = self
            .active_provider_record(game_id)
            .map(|record| record.key)
        else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let Some(installation) = self.library.installation_for_provider_mut(game_id, &key) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let previous = installation.save_path.replace(path.display().to_string());
        installation.save_sync_ts = None;
        if let Some(previous) = previous.map(PathBuf::from)
            && let Some(record) = self
                .library
                .provider_library
                .games
                .iter_mut()
                .find(|record| record.quark_game_id.as_deref() == Some(game_id))
        {
            record
                .custom_save_paths
                .retain(|candidate| candidate != &previous);
        }
        self.mark_dirty();
        self.save_background();
        if let Some(Modal::Edit(form)) = self.modal.as_mut()
            && form.game_id == game_id
        {
            form.saves.candidates = None;
            form.saves.conflict.clear();
        }
        self.toast(tr("toast.saved"), false);
    }

    /// Oublie le dossier de sauvegarde de l'installation active, sans fermer
    /// la modale des réglages (`save_clear_path` dans Tauri).
    pub fn edit_clear_save_path(&mut self, game_id: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(key) = self
            .active_provider_record(game_id)
            .map(|record| record.key)
        else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        let saved = self
            .library
            .installation_for_provider_mut(game_id, &key)
            .and_then(|installation| {
                // Nouveau dossier ensuite : l'horodatage de la dernière
                // synchro ne doit pas rester la base de comparaison cloud.
                installation.save_sync_ts = None;
                installation.save_path.take()
            })
            .map(PathBuf::from);
        if let Some(saved) = &saved
            && let Some(record) = self
                .library
                .provider_library
                .games
                .iter_mut()
                .find(|record| record.quark_game_id.as_deref() == Some(game_id))
        {
            record.custom_save_paths.retain(|path| path != saved);
        }
        self.mark_dirty();
        self.save_background();
        if let Some(Modal::Edit(form)) = self.modal.as_mut()
            && form.game_id == game_id
        {
            form.saves.candidates = None;
            form.saves.conflict.clear();
        }
        self.toast(tr("toast.saved"), false);
    }

    /// Synchronisation cloud manuelle depuis l'onglet Sauvegardes.
    pub fn edit_cloud_sync(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        if form.saves.busy {
            return;
        }
        let game_id = form.game_id.clone();
        let Some(job) = extra_cloud::cloud_job(&self.library, &game_id) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        self.cloud_jobs.insert(game_id.clone(), job.clone());
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.busy = true;
            form.saves.conflict.clear();
        }
        self.jobs.cloud_sync(game_id, job);
    }

    /// Résout un conflit cloud directement dans l'onglet Sauvegardes.
    pub fn edit_resolve_conflict(&mut self, choice: &str) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(Modal::Edit(form)) = self.modal.as_ref() else {
            return;
        };
        let game_id = form.game_id.clone();
        let Some(job) = extra_cloud::cloud_job(&self.library, &game_id) else {
            self.toast(tr("cloud.unavailable"), true);
            return;
        };
        self.cloud_jobs.insert(game_id.clone(), job.clone());
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.busy = true;
        }
        self.jobs
            .cloud_conflict_resolve(game_id, job, choice.to_string());
    }

    /// Après un changement du dossier global des sauvegardes depuis la modale :
    /// recharge la liste et vide l'aperçu.
    pub fn edit_on_save_root_changed(&mut self) {
        if let Some(Modal::Edit(form)) = self.modal.as_mut() {
            form.saves.entries = None;
            form.saves.preview.clear();
            form.saves.candidates = None;
            form.saves.conflict.clear();
        }
        self.toast(tr("toast.saved"), false);
        self.edit_refresh_saves();
    }

    // -----------------------------------------------------------------------
    // Modale « Personnaliser »
    // -----------------------------------------------------------------------

    pub fn customize_search_candidates(&mut self) {
        let Some(Modal::Customize(form)) = self.modal.as_mut() else {
            return;
        };
        let Some(game) = self.library.get(&form.game_id).cloned() else {
            return;
        };
        let query = form.art_query.trim().to_string();
        self.artwork_seq += 1;
        let request_id = self.artwork_seq;
        form.request_id = request_id;
        form.candidates_loading = true;
        form.candidates = None;
        let query = if query.is_empty() { None } else { Some(query) };
        let kind = form.art_kind;
        self.jobs.artwork_candidates(
            request_id,
            form.game_id.clone(),
            game.name,
            query,
            kind,
            self.library.settings.clone(),
        );
    }

    /// Recherche automatique d'illustrations (`art.auto`).
    pub fn customize_fetch_artwork(&mut self) {
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        let Some(Modal::Customize(form)) = self.modal.as_mut() else {
            return;
        };
        if form.auto_busy {
            return;
        }
        let Some(game) = self.library.get(&form.game_id).cloned() else {
            return;
        };
        let query = form.art_query.trim().to_string();
        form.auto_busy = true;
        let query = if query.is_empty() { None } else { Some(query) };
        self.jobs.artwork_fetch(
            form.game_id.clone(),
            game,
            self.library.settings.clone(),
            query,
        );
    }

    /// Choisit une proposition d'illustration sans fermer « Personnaliser ».
    pub fn customize_pick_candidate(&mut self, kind: &str, url: &str) {
        let Some(Modal::Customize(form)) = self.modal.as_ref() else {
            return;
        };
        let Some(kind) = AssetKind::ALL
            .into_iter()
            .find(|candidate| candidate.stem() == kind.trim().to_lowercase())
        else {
            return;
        };
        if self.demo {
            self.toast(tr("toast.demoDisabled"), false);
            return;
        }
        self.jobs
            .artwork_choose(form.game_id.clone(), kind, url.to_string());
    }

    /// Enregistre les métadonnées de la modale « Personnaliser ».
    pub fn customize_submit(&mut self) {
        let Some(Modal::Customize(form)) = self.modal.take() else {
            return;
        };
        let Some(game) = self.library.get_mut(&form.game_id) else {
            return;
        };
        let name = form.name.trim();
        if !name.is_empty() {
            game.name = name.to_string();
        }
        game.developer = form.developer.trim().to_string();
        game.released = form.released.trim().to_string();
        game.genres = split_list(&form.genres);
        game.tags = split_list(&form.tags);
        game.description = form.description;
        game.notes = form.notes;
        self.mark_dirty();
        self.save_background();
        self.toast(tr("toast.saved"), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_app() -> App {
        use crate::backend::{BackendEvent, Jobs};
        use std::sync::Arc;
        use std::sync::mpsc;
        let (tx, _rx) = mpsc::channel::<BackendEvent>();
        let jobs = Jobs::new(tx, Arc::new(|| {}), true);
        App::new(true, false, jobs)
    }

    #[test]
    fn préréglage_mangohud_active_le_hud_et_les_interrupteurs() {
        let mut app = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal(&game_id);
        let Some(Modal::Edit(form)) = app.modal.as_mut() else {
            panic!("modale des réglages attendue");
        };
        form.mangohud = false;
        form.apply_mango_preset(MangoPreset::Minimal);
        assert!(form.mangohud);
        assert!(form.mangohud_options.flags[0]);
        assert!(form.mangohud_options.flags[2]);
        assert!(!form.mangohud_options.flags[1]);
        form.apply_default("launch.mangohud");
        assert!(!form.mangohud);
    }

    #[test]
    fn ratio_verrouille_recalcule_la_hauteur() {
        let mut app = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal(&game_id);
        let Some(Modal::Edit(form)) = app.modal.as_mut() else {
            panic!("modale des réglages attendue");
        };
        form.gamescope_width = "1920".to_string();
        form.gamescope_height = "1080".to_string();
        form.toggle_ratio_lock();
        assert!(form.ratio_locked);
        form.gamescope_width = "2560".to_string();
        form.width_changed();
        assert_eq!(form.gamescope_height, "1440");
    }

    #[test]
    fn la_modale_personnaliser_ouvre_les_images_par_defaut() {
        let mut app = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_customize_modal(&game_id);
        let Some(Modal::Customize(form)) = app.modal.as_ref() else {
            panic!("modale Personnaliser attendue");
        };
        assert_eq!(form.tab, CustomizeTab::Images);
        assert!(form.art_kind.is_none());
    }

    #[test]
    fn onglets_gardent_au_moins_un_onglet() {
        let mut app = demo_app();
        let game_id = app.library.games[0].id.clone();
        app.open_edit_modal(&game_id);
        let Some(Modal::Edit(form)) = app.modal.as_mut() else {
            panic!("modale des réglages attendue");
        };
        form.tabs = vec![DetailTab::Overview];
        assert!(!form.toggle_tab(DetailTab::Overview));
        assert_eq!(form.tabs, vec![DetailTab::Overview]);
    }
}
