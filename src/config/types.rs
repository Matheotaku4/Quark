//! Types sérialisés de la configuration : artworks, variables
//! d'environnement, onglets, tris et statuts.

use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Artworks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Cover,
    Hero,
    Logo,
    Icon,
}

impl AssetKind {
    pub const ALL: [AssetKind; 4] = [
        AssetKind::Cover,
        AssetKind::Hero,
        AssetKind::Logo,
        AssetKind::Icon,
    ];

    /// Nom de fichier (sans extension) dans le dossier d'artworks du jeu.
    pub fn stem(self) -> &'static str {
        match self {
            AssetKind::Cover => "cover",
            AssetKind::Hero => "hero",
            AssetKind::Logo => "logo",
            AssetKind::Icon => "icon",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            AssetKind::Cover => "couverture",
            AssetKind::Hero => "bannière",
            AssetKind::Logo => "logo",
            AssetKind::Icon => "icône",
        })
    }
}

/// chemins locaux des artworks d'un jeu (None = absent -> rendu de secours).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artwork {
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub icon: Option<PathBuf>,
}

impl Artwork {
    pub fn get(&self, kind: AssetKind) -> Option<&PathBuf> {
        match kind {
            AssetKind::Cover => self.cover.as_ref(),
            AssetKind::Hero => self.hero.as_ref(),
            AssetKind::Logo => self.logo.as_ref(),
            AssetKind::Icon => self.icon.as_ref(),
        }
    }

    pub fn set(&mut self, kind: AssetKind, path: PathBuf) {
        match kind {
            AssetKind::Cover => self.cover = Some(path),
            AssetKind::Hero => self.hero = Some(path),
            AssetKind::Logo => self.logo = Some(path),
            AssetKind::Icon => self.icon = Some(path),
        }
    }

    /// Aucune illustration disponible : la récupération a échoué ou n'a rien
    /// trouvé, il ne faut alors rien remplacer.
    pub fn is_empty(&self) -> bool {
        self.cover.is_none() && self.hero.is_none() && self.logo.is_none() && self.icon.is_none()
    }

    /// Retire l'artwork de ce type : le rendu de secours reprend sa place.
    pub fn clear(&mut self, kind: AssetKind) {
        match kind {
            AssetKind::Cover => self.cover = None,
            AssetKind::Hero => self.hero = None,
            AssetKind::Logo => self.logo = None,
            AssetKind::Icon => self.icon = None,
        }
    }
}

// ---------------------------------------------------------------------------
// Variables d'environnement
// ---------------------------------------------------------------------------

/// Variable d'environnement passée au jeu (ou à tous les jeux, depuis les
/// réglages généraux).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
}

impl EnvVar {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    /// « WINEDLLOVERRIDES=winmm=n,b;steam_api64 » -> nom + valeur (premier `=`).
    /// Renvoie `None` si la ligne ne contient pas de nom exploitable.
    pub fn parse(line: &str) -> Option<Self> {
        let (name, value) = line.split_once('=')?;
        let name = name.trim();
        if !valid_env_name(name) {
            return None;
        }
        Some(Self {
            name: name.to_string(),
            value: value.trim().to_string(),
        })
    }

    /// Nom utilisable par `Command::env` (sinon la variable est ignorée).
    pub fn is_valid(&self) -> bool {
        valid_env_name(self.name.trim())
    }
}

/// Un nom de variable ne doit contenir ni blanc, ni `=`, ni octet NUL :
/// `Command::spawn` refuse ensuite le lancement entier avec « nul byte found».
fn valid_env_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(char::is_whitespace)
        && !name.contains('=')
        && !name.contains('\0')
}

/// Variable Wine qui porte les overrides de DLL d'un jeu.
pub const DLL_OVERRIDES_VAR: &str = "WINEDLLOVERRIDES";

/// Une DLL surchargée dans `WINEDLLOVERRIDES`.
///
/// `native` correspond à `n` (DLL fournie avec le jeu), `builtin` à `b`
/// (DLL de Wine). Les deux peuvent être actifs : Wine essaie alors `n` puis `b`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DllOverride {
    pub name: String,
    pub native: bool,
    pub builtin: bool,
}

impl DllOverride {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            native: true,
            builtin: false,
        }
    }

    /// Ordre demandé à Wine, au format `WINEDLLOVERRIDES`.
    pub fn modes(&self) -> &'static str {
        match (self.native, self.builtin) {
            (true, true) => "n,b",
            (true, false) => "n",
            (false, true) => "b",
            (false, false) => "n,b",
        }
    }
}

/// Compare deux noms de DLL en ignorant la casse et le suffixe `.dll`, que
/// Wine accepte mais que le dossier source affiche naturellement.
pub fn dll_name_eq(left: &str, right: &str) -> bool {
    fn stem(name: &str) -> &str {
        let name = name.trim();
        name.strip_suffix(".dll")
            .or_else(|| name.strip_suffix(".DLL"))
            .unwrap_or(name)
    }
    stem(left).eq_ignore_ascii_case(stem(right))
}

/// Lit `WINEDLLOVERRIDES` (dernière valeur gagnante, comme au lancement).
/// Une entrée sans `=`, comme `steam_api64`, reprend l'ordre par défaut `n,b`.
pub fn parse_dll_overrides(value: &str) -> Vec<DllOverride> {
    let mut out: Vec<DllOverride> = Vec::new();
    for raw in value.split(';') {
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let (name, modes) = raw.split_once('=').unwrap_or((raw, "n,b"));
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let mut native = false;
        let mut builtin = false;
        for mode in modes.split(',').map(str::trim) {
            match mode.to_ascii_lowercase().as_str() {
                "n" | "native" => native = true,
                "b" | "builtin" => builtin = true,
                _ => {}
            }
        }
        if !native && !builtin {
            native = true;
            builtin = true;
        }
        let entry = DllOverride {
            name: name.to_string(),
            native,
            builtin,
        };
        if let Some(existing) = out.iter_mut().find(|row| dll_name_eq(&row.name, name)) {
            *existing = entry;
        } else {
            out.push(entry);
        }
    }
    out
}

/// Overrides déjà enregistrés dans les variables d'environnement du jeu.
pub fn dll_overrides_from_env(env: &[EnvVar]) -> Vec<DllOverride> {
    env.iter()
        .rev()
        .find(|var| var.name.eq_ignore_ascii_case(DLL_OVERRIDES_VAR))
        .map(|var| parse_dll_overrides(&var.value))
        .unwrap_or_default()
}

/// Sérialise les overrides dans l'ordre affiché, en ignorant les lignes vides.
pub fn dll_overrides_value(overrides: &[DllOverride]) -> String {
    overrides
        .iter()
        .filter_map(|row| {
            let name = row.name.trim();
            (!name.is_empty()).then(|| format!("{name}={}", row.modes()))
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Remplace `WINEDLLOVERRIDES` sans toucher aux autres variables. Une liste
/// vide retire la variable, ce qui rend à Wine son comportement par défaut.
pub fn set_dll_overrides(env: &mut Vec<EnvVar>, overrides: &[DllOverride]) {
    let value = dll_overrides_value(overrides);
    if value.is_empty() {
        env.retain(|var| !var.name.eq_ignore_ascii_case(DLL_OVERRIDES_VAR));
        return;
    }
    let mut inserted = false;
    env.retain(|var| {
        if !var.name.eq_ignore_ascii_case(DLL_OVERRIDES_VAR) {
            return true;
        }
        if inserted {
            return false;
        }
        inserted = true;
        true
    });
    if let Some(var) = env
        .iter_mut()
        .find(|var| var.name.eq_ignore_ascii_case(DLL_OVERRIDES_VAR))
    {
        var.value = value;
    } else {
        env.push(EnvVar::new(DLL_OVERRIDES_VAR, value));
    }
}

// ---------------------------------------------------------------------------
// Réglages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ViewMode {
    #[default]
    List,
    Grid,
}

impl ViewMode {
    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            ViewMode::List => "Liste",
            ViewMode::Grid => "Grille",
        })
    }
}

pub fn default_theme() -> String {
    "amoled".to_string()
}

pub(super) fn deserialize_theme_id<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    let id = match value.trim().to_ascii_lowercase().as_str() {
        "graphite" => "graphite",
        "catppuccin_mocha" | "catppuccin-mocha" => "catppuccin_mocha",
        "catppuccin_macchiato" | "catppuccin-macchiato" => "catppuccin_macchiato",
        "catppuccin_frappe" | "catppuccin-frappe" | "catppuccin_frappé" => "catppuccin_frappe",
        "dracula" => "dracula",
        "nord" => "nord",
        "gruvbox_dark" | "gruvbox-dark" => "gruvbox_dark",
        "tokyo_night" | "tokyo-night" => "tokyo_night",
        "rose_pine" | "rose-pine" => "rose_pine",
        "everforest" => "everforest",
        "one_dark" | "one-dark" => "one_dark",
        "kanagawa" => "kanagawa",
        other if other.starts_with("ext:") || other.starts_with("custom:") => value.trim(),
        _ => "amoled",
    };
    Ok(id.to_string())
}

/// Langue de l'interface. Elle est distincte de `Settings.language`, qui est
/// la langue demandée aux API Steam pour les fiches de boutique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    French,
    English,
    Spanish,
    German,
    Portuguese,
    Russian,
}

/// Langue choisie au premier lancement d'après la locale du bureau.
///
/// Une configuration existante garde toujours sa langue : cette détection ne
/// s'applique qu'à la création d'une bibliothèque.
pub fn detect_ui_language() -> UiLanguage {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key)
            && let Some(language) = ui_language_from_locale(&value)
        {
            return language;
        }
    }
    UiLanguage::French
}

fn ui_language_from_locale(value: &str) -> Option<UiLanguage> {
    let language = value
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .split(['_', '-'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match language.as_str() {
        "fr" => Some(UiLanguage::French),
        "en" => Some(UiLanguage::English),
        "es" => Some(UiLanguage::Spanish),
        "de" => Some(UiLanguage::German),
        "pt" => Some(UiLanguage::Portuguese),
        "ru" => Some(UiLanguage::Russian),
        _ => None,
    }
}

impl UiLanguage {
    pub const ALL: [UiLanguage; 6] = [
        UiLanguage::French,
        UiLanguage::English,
        UiLanguage::Spanish,
        UiLanguage::German,
        UiLanguage::Portuguese,
        UiLanguage::Russian,
    ];

    /// Nom affiché dans le sélecteur, dans sa propre langue.
    pub fn label(self) -> String {
        match self {
            UiLanguage::French => "Français",
            UiLanguage::English => "English",
            UiLanguage::Spanish => "Español",
            UiLanguage::German => "Deutsch",
            UiLanguage::Portuguese => "Português",
            UiLanguage::Russian => "Русский",
        }
        .to_string()
    }

    pub fn short(self) -> &'static str {
        match self {
            UiLanguage::French => "FR",
            UiLanguage::English => "EN",
            UiLanguage::Spanish => "ES",
            UiLanguage::German => "DE",
            UiLanguage::Portuguese => "PT",
            UiLanguage::Russian => "RU",
        }
    }
}

/// Onglet ouvert par défaut dans la fiche d'un jeu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DetailTab {
    #[default]
    #[serde(rename = "overview")]
    Overview,
    #[serde(rename = "media")]
    Media,
    #[serde(rename = "shots")]
    Screenshots,
    #[serde(rename = "ach")]
    Achievements,
    #[serde(rename = "news")]
    News,
    #[serde(rename = "hist")]
    History,
    #[serde(rename = "notes")]
    Notes,
    #[serde(rename = "launch")]
    Launch,
    #[serde(rename = "log")]
    Log,
    #[serde(rename = "mods")]
    Mods,
}

pub fn all_detail_tabs() -> Vec<DetailTab> {
    DetailTab::ALL.to_vec()
}

impl DetailTab {
    pub const ALL: [DetailTab; 10] = [
        DetailTab::Overview,
        DetailTab::Media,
        DetailTab::Screenshots,
        DetailTab::Achievements,
        DetailTab::News,
        DetailTab::History,
        DetailTab::Notes,
        DetailTab::Launch,
        DetailTab::Log,
        DetailTab::Mods,
    ];

    pub fn id(self) -> &'static str {
        match self {
            DetailTab::Overview => "overview",
            DetailTab::Media => "media",
            DetailTab::Screenshots => "shots",
            DetailTab::Achievements => "ach",
            DetailTab::News => "news",
            DetailTab::History => "hist",
            DetailTab::Notes => "notes",
            DetailTab::Launch => "launch",
            DetailTab::Log => "log",
            DetailTab::Mods => "mods",
        }
    }
}

/// Tri des jeux sur la page d'accueil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HomeSort {
    /// Dernière session la plus récente d'abord.
    #[default]
    Recent,
    /// Date d'ajout à la bibliothèque, la plus récente d'abord.
    Added,
    /// Nombre d'heures jouées, le plus élevé d'abord.
    Playtime,
    /// Favoris d'abord, puis dernière session.
    Favorites,
}

impl HomeSort {
    pub const ALL: [HomeSort; 4] = [
        HomeSort::Recent,
        HomeSort::Added,
        HomeSort::Playtime,
        HomeSort::Favorites,
    ];

    /// Nombre de jeux montrés dans le carrousel de l'accueil.
    pub const CAROUSEL: usize = 6;

    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            HomeSort::Recent => "Joués récemment",
            HomeSort::Added => "Ajoutés récemment",
            HomeSort::Playtime => "Plus joués",
            HomeSort::Favorites => "Favoris d'abord",
        })
    }
}

/// Page affichée au lancement de Quark.
///
/// L'accueil reste la valeur par défaut, y compris pour les configurations
/// existantes qui ne connaissent pas encore ce champ. Une valeur inconnue
/// écrite à la main retombe sur l'accueil au lieu d'empêcher le chargement de
/// toute la bibliothèque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StartPage {
    #[default]
    Home,
    Library,
    Store,
    MyGames,
}

impl StartPage {
    pub const ALL: [StartPage; 4] = [
        StartPage::Home,
        StartPage::Library,
        StartPage::Store,
        StartPage::MyGames,
    ];

    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            StartPage::Home => "Accueil",
            StartPage::Library => "Bibliothèque",
            StartPage::Store => "Boutique",
            StartPage::MyGames => "Mes jeux",
        })
    }

    fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "library" | "bibliotheque" | "bibliothèque" => StartPage::Library,
            "store" | "boutique" => StartPage::Store,
            "my_games" | "my-games" | "mes_jeux" | "mes-jeux" => StartPage::MyGames,
            _ => StartPage::Home,
        }
    }
}

pub(super) fn deserialize_start_page<'de, D>(deserializer: D) -> Result<StartPage, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    Ok(StartPage::from_key(&value))
}

/// Regroupement de la vue liste. `Status` reproduit les colonnes Steam
/// historiques de Quark ; `None` montre une liste continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    #[default]
    Status,
    Store,
    Genre,
    Year,
    None,
}

impl GroupBy {
    pub const ALL: [GroupBy; 5] = [
        GroupBy::Status,
        GroupBy::Store,
        GroupBy::Genre,
        GroupBy::Year,
        GroupBy::None,
    ];

    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            GroupBy::Status => "Statut",
            GroupBy::Store => "Boutique",
            GroupBy::Genre => "Genre",
            GroupBy::Year => "Année",
            GroupBy::None => "Aucun",
        })
    }

    fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "store" | "boutique" => GroupBy::Store,
            "genre" => GroupBy::Genre,
            "year" | "annee" | "année" => GroupBy::Year,
            "none" | "aucun" => GroupBy::None,
            _ => GroupBy::Status,
        }
    }
}

pub(super) fn deserialize_group_by<'de, D>(deserializer: D) -> Result<GroupBy, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    Ok(GroupBy::from_key(&value))
}

/// Ordre de la liste et de la grille de la bibliothèque. Le nom reste l'ordre
/// historique ; les autres choix sont enregistrés dans les vues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    #[default]
    Name,
    Recent,
    Added,
    Playtime,
    Favorites,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 5] = [
        LibrarySort::Name,
        LibrarySort::Recent,
        LibrarySort::Added,
        LibrarySort::Playtime,
        LibrarySort::Favorites,
    ];

    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            LibrarySort::Name => "Nom",
            LibrarySort::Recent => "Dernière session",
            LibrarySort::Added => "Ajout récent",
            LibrarySort::Playtime => "Temps joué",
            LibrarySort::Favorites => "Favoris d'abord",
        })
    }

    fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "recent" => LibrarySort::Recent,
            "added" => LibrarySort::Added,
            "playtime" => LibrarySort::Playtime,
            "favorites" | "favoris" => LibrarySort::Favorites,
            _ => LibrarySort::Name,
        }
    }
}

pub(super) fn deserialize_library_sort<'de, D>(deserializer: D) -> Result<LibrarySort, D::Error>
where
    D: Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    Ok(LibrarySort::from_key(&value))
}

/// Un groupe de la vue liste : un titre, une couleur éventuelle et les jeux
/// dans l'ordre déjà trié. Les vues sans regroupement ont un seul groupe au
/// titre vide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameGroup {
    pub key: String,
    pub label: String,
    pub color: Option<(u8, u8, u8)>,
    pub ids: Vec<String>,
    pub(super) rank: i32,
}

/// Emplacement des actions de la fiche d'un jeu (paramètres, personnaliser,
/// journal, suppression).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GameActionPlacement {
    /// En haut à droite de la bannière.
    #[default]
    TopRight,
    /// Dans la ligne du bouton Jouer, juste à sa droite.
    BesidePlay,
}

impl GameActionPlacement {
    pub const ALL: [GameActionPlacement; 2] = [
        GameActionPlacement::TopRight,
        GameActionPlacement::BesidePlay,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GameActionPlacement::TopRight => "En haut à droite",
            GameActionPlacement::BesidePlay => "À droite de Jouer",
        }
    }
}

/// Statut personnel d'un jeu, comme les colonnes de la bibliothèque Steam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    /// Aucun statut : le jeu n'est range dans aucune colonne.
    #[default]
    None,
    Backlog,
    Playing,
    Finished,
    Dropped,
}

impl GameStatus {
    pub const ALL: [GameStatus; 5] = [
        GameStatus::None,
        GameStatus::Backlog,
        GameStatus::Playing,
        GameStatus::Finished,
        GameStatus::Dropped,
    ];

    /// Ordre des sections de la vue liste, comme les colonnes Steam : ce qui
    /// est commencé d'abord, les jeux sans statut à la fin.
    pub const COLUMNS: [GameStatus; 5] = [
        GameStatus::Playing,
        GameStatus::Backlog,
        GameStatus::Finished,
        GameStatus::Dropped,
        GameStatus::None,
    ];

    pub fn label(self) -> String {
        crate::i18n::tr(match self {
            GameStatus::None => "Aucun",
            GameStatus::Backlog => "\u{c0} jouer",
            GameStatus::Playing => "En cours",
            GameStatus::Finished => "Termin\u{e9}",
            GameStatus::Dropped => "Abandonn\u{e9}",
        })
    }

    /// Titre de section : « Sans statut » plutôt que « Aucun ».
    pub fn column_label(self) -> String {
        match self {
            GameStatus::None => crate::i18n::tr("Sans statut"),
            other => other.label(),
        }
    }

    /// Couleur de la pastille de statut.
    pub fn color(self) -> (u8, u8, u8) {
        match self {
            GameStatus::None => (0x6A, 0x70, 0x76),
            GameStatus::Backlog => (0x5A, 0x8F, 0xD6),
            GameStatus::Playing => (0x4C, 0xB0, 0x6A),
            GameStatus::Finished => (0xB4, 0xC7, 0xDC),
            GameStatus::Dropped => (0xC9, 0x6A, 0x5A),
        }
    }
}

/// Une session de jeu termin\u{e9}e : son d\u{e9}but et sa dur\u{e9}e. C'est ce qui
/// permet les statistiques (heures par semaine, calendrier, s\u{e9}rie de jours).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaySession {
    /// D\u{e9}but de la session (epoch Unix).
    pub start: i64,
    /// Dur\u{e9}e en secondes.
    pub secs: u64,
    /// Moyenne des FPS relev\u{e9}e par l'overlay pendant la session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps_avg: Option<f32>,
}

/// Runtime anti-triche fourni par Steam (BattlEye / EasyAntiCheat).
///
/// C'est une option cochable par jeu, comme dans Heroic : elle ne change rien
/// tant qu'aucun runtime correspondant n'est installé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnticheatMode {
    #[default]
    None,
    BattlEye,
    EasyAntiCheat,
    /// Les deux runtimes : Heroic permet aussi de cocher les deux cases.
    Both,
}

impl AnticheatMode {
    pub fn battleye(self) -> bool {
        matches!(self, AnticheatMode::BattlEye | AnticheatMode::Both)
    }

    pub fn eac(self) -> bool {
        matches!(self, AnticheatMode::EasyAntiCheat | AnticheatMode::Both)
    }

    /// Même mode avec BattlEye coché ou non (les deux options sont
    /// indépendantes, comme dans Heroic).
    pub fn with_battleye(self, on: bool) -> Self {
        match (on, self.eac()) {
            (true, true) => AnticheatMode::Both,
            (true, false) => AnticheatMode::BattlEye,
            (false, true) => AnticheatMode::EasyAntiCheat,
            (false, false) => AnticheatMode::None,
        }
    }

    /// Même mode avec EasyAntiCheat coché ou non.
    pub fn with_eac(self, on: bool) -> Self {
        match (self.battleye(), on) {
            (true, true) => AnticheatMode::Both,
            (true, false) => AnticheatMode::BattlEye,
            (false, true) => AnticheatMode::EasyAntiCheat,
            (false, false) => AnticheatMode::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AnticheatMode::None => "aucun",
            AnticheatMode::BattlEye => "BattlEye",
            AnticheatMode::EasyAntiCheat => "EasyAntiCheat",
            AnticheatMode::Both => "BattlEye + EasyAntiCheat",
        }
    }

    /// Motifs cherchés dans les noms de dossiers installés par Steam.
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            AnticheatMode::None => &[],
            AnticheatMode::BattlEye => &["battleye"],
            AnticheatMode::EasyAntiCheat => &["easyanticheat", "eac_runt"],
            AnticheatMode::Both => &["battleye", "easyanticheat", "eac_runt"],
        }
    }
}

/// Comment lancer un jeu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case", tag = "mode", content = "runtime")]
pub enum ProtonMode {
    /// Automatique : Proton si l'exécutable est un .exe, sinon natif.
    #[default]
    Default,
    /// Toujours lancer directement (binaire Linux).
    Native,
    /// Toujours via ce runtime Proton (clé = dossier du runtime).
    Runtime(String),
}

impl ProtonMode {}

pub(super) fn default_snapshot_keep() -> u32 {
    20
}

pub(super) fn default_snapshot_max_age_days() -> u32 {
    30
}

pub(super) fn default_auto_backup_keep() -> u32 {
    3
}

pub(super) fn default_true() -> bool {
    true
}

/// Contenu d'une sauvegarde planifiée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupScope {
    #[default]
    Saves,
    Prefixes,
    Both,
}

/// Fréquence d'une sauvegarde planifiée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupFrequency {
    #[default]
    Daily,
    Weekly,
}

impl BackupFrequency {
    pub fn seconds(self) -> i64 {
        match self {
            Self::Daily => 24 * 3600,
            Self::Weekly => 7 * 24 * 3600,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DeckMode {
    /// Détection Steam Deck, gamescope ou première manette.
    #[default]
    Auto,
    /// Toujours actif.
    On,
    /// Toujours inactif.
    Off,
}
