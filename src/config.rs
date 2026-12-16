//! Configuration, bibliothèque de jeux et persistance de Quark.
//!
//! Tout vit dans deux dossiers :
//!   * `~/.config/quark/config.json`      -> réglages + jeux (lisible/éditable à la main)
//!   * `~/.local/share/quark/`            -> artworks mis en cache + préfixes Proton par défaut

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "Quark";

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Ramène une lettre accentuée à sa forme simple. Partagé par la recherche
/// de la bibliothèque et la palette : les deux doivent répondre à « parametres »
/// comme à « paramètres ».
pub fn fold_char(ch: char) -> char {
    match ch {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'œ' => 'o',
        'æ' => 'a',
        _ => ch,
    }
}

/// Forme comparable d'un texte : minuscules, sans accents. Les champs sont
/// comparés séparément par `Game::matches_query`, pour éviter qu'une recherche
/// se disperse entre le titre et les mots-clés.
pub fn normalized_search(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(fold_char)
        .collect()
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn config_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("QUARK_CONFIG_DIR") {
        return PathBuf::from(path);
    }
    dirs::config_dir()
        .unwrap_or_else(|| home_dir().join(".config"))
        .join("quark")
}

pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("QUARK_DATA_DIR") {
        return PathBuf::from(path);
    }
    dirs::data_dir()
        .unwrap_or_else(|| home_dir().join(".local/share"))
        .join("quark")
}

/// Mémoire résidente du processus, en mégaoctets, lue dans `/proc`.
///
/// Affichée dans « À propos » : c'est la mesure qui permet de vérifier que la
/// consommation ne grimpe plus quand on parcourt la bibliothèque.
pub fn resident_mb() -> Option<u64> {
    parse_vmrss(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// Extrait `VmRSS` (en Ko) d'un contenu de `/proc/self/status`, converti en Mo.
pub fn parse_vmrss(status: &str) -> Option<u64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024);
        }
    }
    None
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// Fichier séparé des identifiants boutiques (droits privés, non chiffré).
pub fn credentials_path() -> PathBuf {
    config_dir().join("credentials.json")
}

/// Dossier racine des artworks téléchargés.
pub fn artwork_root() -> PathBuf {
    data_dir().join("artwork")
}

/// Dossier racine des préfixes Proton créés par Quark.
pub fn prefix_root() -> PathBuf {
    data_dir().join("prefixes")
}

/// Dossier des journaux d'un jeu : un fichier par session, plus les journaux
/// Proton quand l'option est active.
pub fn log_dir(game_id: &str) -> PathBuf {
    data_dir().join("logs").join(game_id)
}

/// Journal de la dernière session (stdout + stderr du jeu et de Proton).
pub fn session_log(game_id: &str) -> PathBuf {
    log_dir(game_id).join("session.log")
}

/// Identifiant unique (suffisant pour une bibliothèque locale).
pub fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}{:x}{:x}", t.as_secs(), t.subsec_nanos(), n)
}

/// Développe un `~` en chemin réel.
pub fn expand_tilde(p: &str) -> String {
    let trimmed = p.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        home_dir().join(rest).display().to_string()
    } else if trimmed == "~" {
        home_dir().display().to_string()
    } else {
        trimmed.to_string()
    }
}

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
        if name.is_empty() || name.contains(char::is_whitespace) {
            return None;
        }
        Some(Self {
            name: name.to_string(),
            value: value.trim().to_string(),
        })
    }

    /// Nom utilisable par `Command::env` (sinon la variable est ignorée).
    pub fn is_valid(&self) -> bool {
        let name = self.name.trim();
        !name.is_empty() && !name.contains(char::is_whitespace)
    }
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

fn deserialize_theme_id<'de, D>(deserializer: D) -> Result<String, D::Error>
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
        other if other.starts_with("ext:") => value.trim(),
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
    pub const CAROUSEL: usize = 5;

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

fn deserialize_start_page<'de, D>(deserializer: D) -> Result<StartPage, D::Error>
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

fn deserialize_group_by<'de, D>(deserializer: D) -> Result<GroupBy, D::Error>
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

fn deserialize_library_sort<'de, D>(deserializer: D) -> Result<LibrarySort, D::Error>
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
    rank: i32,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaySession {
    /// D\u{e9}but de la session (epoch Unix).
    pub start: i64,
    /// Dur\u{e9}e en secondes.
    pub secs: u64,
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
            AnticheatMode::Both => &["battleye", "easyanticheat"],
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

fn default_auto_backup_keep() -> u32 {
    3
}

fn default_true() -> bool {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub view: ViewMode,
    /// Tri des jeux sur la page d'accueil.
    pub home_sort: HomeSort,
    #[serde(deserialize_with = "deserialize_theme_id")]
    pub theme: String,
    /// Langue de l'interface, indépendante de la langue des fiches Steam.
    pub ui_language: UiLanguage,
    /// Mode Deck / manette : auto, toujours ou désactivé.
    pub deck_mode: DeckMode,
    /// Mode console : démarre directement sur l'interface Big Picture, en
    /// plein écran, avec la navigation à la manette.
    #[serde(default)]
    pub console_mode: bool,
    /// Onglet affiché à l'ouverture d'une fiche de jeu.
    pub detail_tab: DetailTab,
    /// Onglets proposés par défaut dans la fiche d'un nouveau jeu.
    #[serde(default = "all_detail_tabs")]
    pub default_tabs: Vec<DetailTab>,
    /// Le parcours de bienvenue a été terminé. Les configurations existantes
    /// sont marquées comme déjà accueillies lors de la migration.
    pub onboarding_done: bool,
    /// Dernière version dont le résumé a été lu. Vide sur une installation
    /// neuve ou une configuration antérieure à 1.2.
    pub last_seen_version: String,
    /// « Mes jeux » en liste (une ligne par jeu, bouton d'action visible) au lieu
    /// de la grille de jaquettes. Vrai par défaut : la liste compacte.
    pub my_games_list: bool,
    /// Interface resserrée : moins de marges et d'espacement, sans toucher aux
    /// tailles de police. Vrai par défaut pour une fenêtre plus dense.
    pub ui_compact: bool,
    /// Position mémorisée du curseur de volume des bandes-annonces (0 à 1).
    pub media_volume: f32,
    /// Largeur de la colonne de gauche, en pixels logiques.
    pub sidebar_width: f32,
    /// Largeur visée d'une jaquette dans la vue grille. Elle détermine le
    /// nombre de colonnes ; les jaquettes se partagent ensuite la largeur.
    pub grid_tile_width: f32,
    /// Emplacement des actions de la fiche d'un jeu.
    pub game_actions: GameActionPlacement,
    /// Clé API SteamGridDB (https://www.steamgriddb.com/profile/preferences/api).
    #[serde(skip_serializing)]
    pub sgdb_api_key: String,
    /// Clé API RAWG facultative pour les médias et métadonnées des jeux non Steam.
    #[serde(skip_serializing)]
    pub rawg_api_key: String,
    /// Client ID Twitch/IGDB facultatif.
    pub igdb_client_id: String,
    /// Secret Twitch/IGDB facultatif. Jamais journalisé.
    #[serde(skip_serializing)]
    pub igdb_client_secret: String,
    /// Clé API personnelle Nexus Mods (facultative, pour l'onglet Mods).
    #[serde(skip_serializing)]
    pub nexus_api_key: String,
    /// Langue demandée à l'API Steam (storesearch).
    pub language: String,
    /// Pays demandé à l'API Steam (storesearch).
    pub country: String,
    /// Runtime Proton prérempli dans chaque jeu ajouté (None = meilleur
    /// détecté au lancement).
    pub default_proton: Option<String>,
    /// Préfixe Proton prérempli dans chaque jeu ajouté. Le dossier est utilisé
    /// tel quel : Quark n'y crée aucun sous-dossier.
    pub default_prefix: Option<String>,
    /// Dossier parent des installations Epic/GOG. Vide = `~/Games`.
    /// C'est le dossier proposé dans la confirmation d'installation ; il peut
    /// être changé pour une installation précise sans modifier ce réglage.
    pub default_install_dir: Option<String>,
    /// Arguments préremplis dans chaque jeu ajouté.
    pub default_args: String,
    /// Anti-triche prérempli dans chaque jeu ajouté.
    pub default_anticheat: AnticheatMode,
    /// Options de lancement (GameMode, MangoHud, gamescope, PRIME, wrapper)
    /// recopiées dans chaque jeu ajouté.
    pub default_launch: LaunchOptions,
    /// `PROTON_LOG=1` recopié dans chaque jeu ajouté.
    pub default_proton_log: bool,
    /// Lancement par umu-launcher recopié dans chaque jeu ajouté.
    pub default_umu: bool,
    /// Variables d'environnement recopiées dans chaque jeu ajouté.
    ///
    /// Ce ne sont **pas** des variables globales : chaque jeu en reçoit une
    /// copie à l'ajout, puis gère la sienne. Une variable ajoutée après coup
    /// ici ne touche donc aucun jeu existant.
    #[serde(alias = "env")]
    pub default_env: Vec<EnvVar>,
    /// Migration des anciennes variables globales : elles ont été recopiées
    /// une fois dans les jeux qui n'en avaient pas.
    pub defaults_migrated: bool,
    /// Migration du préfixe par défaut : il a été recopié une fois dans les
    /// jeux qui n'avaient encore ni préfixe propre ni préfixe d'installation.
    pub prefix_defaults_migrated: bool,
    /// Version du schéma de configuration. Sert aux migrations idempotentes.
    pub schema_version: u32,
    /// Vérifie et installe automatiquement les mises à jour au démarrage.
    /// Désactivable dans « À propos » ; les binaires de développement et les
    /// installations en lecture seule sont ignorés.
    pub auto_update: bool,
    /// Télécharge et installe les nouvelles versions de Proton au démarrage.
    /// Actif par défaut : comportement historique de Quark.
    pub proton_auto_update: bool,
    /// Garde Quark dans la zone de notification : la croix ne quitte plus
    /// l'application, elle la range dans l'icône.
    pub tray_icon: bool,
    /// Ouvre Quark à la connexion de l'utilisateur, avec l'icône de
    /// notification seulement. La fenêtre et sa WebView ne sont créées qu'au
    /// premier clic.
    pub start_at_login: bool,
    /// Migration 2.9 : l'onglet Captures a été ajouté une fois aux fiches et
    /// aux onglets par défaut qui utilisaient encore la liste complète de 2.8.
    /// Un utilisateur qui le décoche ensuite le garde décoché.
    pub screenshots_tab_added: bool,
    /// Touche de capture d'écran globale (F12 par défaut).
    pub screenshot_key: String,
    /// Notifie la fin d'une installation Epic/GOG.
    pub notify_install_done: bool,
    /// Notifie la fin d'une sauvegarde Ludusavi.
    pub notify_save_done: bool,
    /// Ancien dossier de sauvegarde, conservé pour la migration.
    /// Déprécié : utiliser `save_root`.
    pub save_backup_dir: Option<String>,
    /// Dossier racine central des sauvegardes Ludusavi.
    #[serde(default)]
    pub save_root: Option<String>,
    /// Dossiers supplémentaires analysés par Ludusavi pour chaque jeu.
    /// Chaque chemin est ajouté aux dossiers personnalisés du jeu.
    pub save_search_dirs: Vec<String>,
    /// Analyse les sauvegardes de tous les jeux au démarrage de Quark.
    pub save_backup_on_start: bool,
    /// Sauvegardes automatiques planifiées vers un dossier.
    #[serde(default)]
    pub auto_backup: bool,
    /// Contenu sauvegardé : sauvegardes, préfixes ou les deux.
    #[serde(default)]
    pub auto_backup_scope: BackupScope,
    /// Fréquence : quotidienne ou hebdomadaire.
    #[serde(default)]
    pub auto_backup_frequency: BackupFrequency,
    /// Dossier de destination. Vide = dossier de données de Quark.
    #[serde(default)]
    pub auto_backup_dir: Option<String>,
    /// Nombre de copies conservées (1 à 10).
    #[serde(default = "default_auto_backup_keep")]
    pub auto_backup_keep: u32,
    /// Horodatage de la dernière sauvegarde planifiée réussie.
    #[serde(default)]
    pub auto_backup_last: i64,
    /// Notifie la fin d'une session de jeu.
    pub notify_session_done: bool,
    /// Notifie un petit résumé de la sauvegarde à la fin d'une session.
    /// Désactivé par défaut : la sauvegarde elle-même reste automatique.
    pub notify_save_summary: bool,
    /// Synchronise les sauvegardes cloud Epic/GOG après installation et à la
    /// fermeture du jeu.
    pub cloud_saves: bool,
    /// Importe automatiquement les nouveaux jeux Steam installés au démarrage
    /// et périodiquement. Désactivable dans Boutiques & outils.
    #[serde(default = "default_true")]
    pub steam_auto_import: bool,
    /// Identifiants Steam retirés manuellement par l'utilisateur : l'import
    /// automatique ne les ajoute pas de nouveau. L'import manuel les oublie.
    #[serde(default)]
    pub steam_auto_import_ignored: Vec<u32>,
    /// Affiche les détails techniques des erreurs dans l'interface. Désactivé
    /// par défaut : les messages restent courts pour le jeu et la sauvegarde.
    pub debug_logging: bool,
    /// Fait défiler le carrousel de l'accueil tout seul.
    pub carousel_auto: bool,
    /// Intervalle du défilement automatique, en secondes.
    pub carousel_secs: f32,
    /// Filtre de genre de la page d'accueil (vide = tous).
    pub home_genre: String,
    /// Filtre de tag personnel (vide = tous).
    pub home_tag: String,
    /// Filtre de statut (`None` = tous).
    pub home_status: GameStatus,
    /// Page ouverte au prochain démarrage.
    #[serde(deserialize_with = "deserialize_start_page")]
    pub start_page: StartPage,
    /// Regroupement de la vue liste.
    #[serde(deserialize_with = "deserialize_group_by")]
    pub group_by: GroupBy,
    /// Ordre de la liste et de la grille de la bibliothèque.
    #[serde(deserialize_with = "deserialize_library_sort")]
    pub library_sort: LibrarySort,
    /// Champ conservé pour relire les `config.json` existants : les commandes
    /// de profils de lancement ont été retirées de l'interface.
    pub launch_profiles: Vec<LaunchProfile>,
    /// CSS personnalisé appliqué à l'interface (64 Ko maximum).
    #[serde(default)]
    pub custom_css: String,
    /// URL des manifestes d'extensions de recherche. Vide par défaut :
    /// l'utilisateur ajoute lui-même les extensions qu'il souhaite.
    pub extension_sources: Vec<String>,
    /// L'ancienne extension activée par défaut a déjà été retirée. Le drapeau
    /// évite de supprimer une URL que l'utilisateur aurait rajoutée ensuite.
    pub extension_defaults_cleared: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            view: ViewMode::List,
            home_sort: HomeSort::Recent,
            theme: default_theme(),
            ui_language: UiLanguage::French,
            deck_mode: DeckMode::Auto,
            console_mode: false,
            detail_tab: DetailTab::Overview,
            default_tabs: all_detail_tabs(),
            onboarding_done: false,
            last_seen_version: String::new(),
            my_games_list: true,
            ui_compact: true,
            media_volume: 0.8,
            sidebar_width: 252.0,
            grid_tile_width: 144.0,
            game_actions: GameActionPlacement::TopRight,
            sgdb_api_key: String::new(),
            rawg_api_key: String::new(),
            igdb_client_id: String::new(),
            igdb_client_secret: String::new(),
            nexus_api_key: String::new(),
            language: "french".to_string(),
            country: "FR".to_string(),
            default_proton: None,
            default_prefix: None,
            default_install_dir: None,
            default_args: String::new(),
            default_anticheat: AnticheatMode::None,
            default_launch: LaunchOptions::default(),
            default_proton_log: false,
            default_umu: false,
            default_env: Vec::new(),
            defaults_migrated: false,
            prefix_defaults_migrated: false,
            schema_version: 0,
            auto_update: false,
            proton_auto_update: true,
            tray_icon: true,
            start_at_login: false,
            screenshots_tab_added: false,
            screenshot_key: "F12".to_string(),
            notify_install_done: true,
            notify_save_done: true,
            save_backup_dir: None,
            save_root: None,
            save_search_dirs: Vec::new(),
            save_backup_on_start: true,
            auto_backup: false,
            auto_backup_scope: BackupScope::Saves,
            auto_backup_frequency: BackupFrequency::Daily,
            auto_backup_dir: None,
            auto_backup_keep: default_auto_backup_keep(),
            auto_backup_last: 0,
            notify_session_done: true,
            notify_save_summary: false,
            cloud_saves: true,
            steam_auto_import: true,
            steam_auto_import_ignored: Vec::new(),
            debug_logging: false,
            carousel_auto: true,
            carousel_secs: 8.0,
            home_genre: String::new(),
            home_tag: String::new(),
            home_status: GameStatus::None,
            start_page: StartPage::Home,
            group_by: GroupBy::Status,
            library_sort: LibrarySort::Name,
            launch_profiles: Vec::new(),
            custom_css: String::new(),
            extension_sources: Vec::new(),
            extension_defaults_cleared: false,
        }
    }
}

impl Settings {
    /// Reprend une seule fois l'ancien dossier de sauvegarde.
    pub fn migrate_save_root(&mut self) {
        if self.save_root.is_none() {
            self.save_root = self.save_backup_dir.clone();
        }
    }
    /// Dossier parent proposé pour les installations Epic/GOG.
    ///
    /// Un chemin vide n'est jamais inventé : sans réglage, Quark propose
    /// `~/Games`, créé au moment de l'installation.
    pub fn install_root(&self) -> PathBuf {
        self.default_install_dir
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(expand_tilde)
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("Games"))
    }

    pub fn profile(&self, id: &str) -> Option<&LaunchProfile> {
        self.launch_profiles.iter().find(|profile| profile.id == id)
    }

    pub fn upsert_profile(&mut self, mut profile: LaunchProfile) -> Result<(), String> {
        profile.name = profile.name.trim().to_string();
        if profile.name.is_empty() {
            return Err("Le nom du profil est vide.".to_string());
        }
        if self.launch_profiles.iter().any(|existing| {
            existing.id != profile.id && existing.name.eq_ignore_ascii_case(&profile.name)
        }) {
            return Err(format!("Un profil nommé « {} » existe déjà.", profile.name));
        }
        if let Some(existing) = self
            .launch_profiles
            .iter_mut()
            .find(|existing| existing.id == profile.id)
        {
            *existing = profile;
        } else {
            self.launch_profiles.push(profile);
        }
        Ok(())
    }

    pub fn remove_profile(&mut self, id: &str) -> bool {
        let before = self.launch_profiles.len();
        self.launch_profiles.retain(|profile| profile.id != id);
        self.launch_profiles.len() != before
    }
}

// ---------------------------------------------------------------------------
// Jeux
// ---------------------------------------------------------------------------

/// Backends de synchronisation Wine/Proton.
///
/// Les trois interrupteurs sont indépendants : on peut en activer plusieurs,
/// un seul, ou aucun. Aucun backend coché laisse Proton choisir son défaut
/// (ntsync, puis fsync, puis esync). L'ancienne valeur unique `"esync"`,
/// `"fsync"` ou `"ntsync"` reste lisible pour les configurations existantes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(default)]
pub struct WineSync {
    pub esync: bool,
    pub fsync: bool,
    pub ntsync: bool,
}

impl WineSync {
    pub const fn none() -> Self {
        Self {
            esync: false,
            fsync: false,
            ntsync: false,
        }
    }

    pub const fn esync() -> Self {
        Self {
            esync: true,
            fsync: false,
            ntsync: false,
        }
    }

    pub const fn fsync() -> Self {
        Self {
            esync: false,
            fsync: true,
            ntsync: false,
        }
    }

    pub const fn ntsync() -> Self {
        Self {
            esync: false,
            fsync: false,
            ntsync: true,
        }
    }

    /// Vrai quand aucun backend n'est forcé : Proton garde son choix auto.
    pub const fn is_auto(self) -> bool {
        !self.esync && !self.fsync && !self.ntsync
    }

    pub fn labels(self) -> Vec<&'static str> {
        let mut labels = Vec::new();
        if self.esync {
            labels.push("ESYNC");
        }
        if self.fsync {
            labels.push("FSYNC");
        }
        if self.ntsync {
            labels.push("NTSYNC");
        }
        labels
    }

    pub fn summary(self) -> String {
        let labels = self.labels();
        if labels.is_empty() {
            "Auto".to_string()
        } else {
            labels.join(" + ")
        }
    }
}

impl<'de> Deserialize<'de> for WineSync {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Legacy(String),
            List(Vec<String>),
            Flags {
                #[serde(default)]
                esync: bool,
                #[serde(default)]
                fsync: bool,
                #[serde(default)]
                ntsync: bool,
            },
        }

        let from_name = |name: &str| match name.to_ascii_lowercase().as_str() {
            "esync" => WineSync::esync(),
            "fsync" => WineSync::fsync(),
            "ntsync" => WineSync::ntsync(),
            _ => WineSync::none(),
        };
        Ok(match Repr::deserialize(deserializer)? {
            Repr::Legacy(name) => from_name(&name),
            Repr::List(names) => {
                let mut sync = WineSync::none();
                for name in names {
                    let item = from_name(&name);
                    sync.esync |= item.esync;
                    sync.fsync |= item.fsync;
                    sync.ntsync |= item.ntsync;
                }
                sync
            }
            Repr::Flags {
                esync,
                fsync,
                ntsync,
            } => WineSync {
                esync,
                fsync,
                ntsync,
            },
        })
    }
}

/// Réglages MangoHud d'un jeu. Chaque champ correspond à une clé de
/// `MANGOHUD_CONFIG` ; les valeurs par défaut reprennent un HUD lisible
/// (images, charge GPU/CPU, températures) sans surcharger l'écran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MangoHudOptions {
    pub position: String,
    pub font_size: u32,
    /// Opacité du fond, de 0 à 100 %.
    pub background_alpha: u32,
    pub toggle_key: String,
    pub fps: bool,
    pub frame_time: bool,
    pub gpu_stats: bool,
    pub cpu_stats: bool,
    pub gpu_temp: bool,
    pub cpu_temp: bool,
    pub gpu_load: bool,
    pub cpu_load: bool,
    pub ram: bool,
    pub vram: bool,
    pub battery: bool,
    pub network: bool,
    pub fan: bool,
    pub resolution: bool,
    pub engine: bool,
    pub api: bool,
    pub refresh_rate: bool,
    pub gpu_name: bool,
    pub vulkan_driver: bool,
    pub wine: bool,
    /// Limite d'images affichée dans le HUD (0 = aucune).
    pub fps_limit: u32,
    /// Couleur des images, par exemple `#00ff00`.
    pub fps_color: String,
}

impl Default for MangoHudOptions {
    fn default() -> Self {
        Self {
            position: "top-left".to_string(),
            font_size: 20,
            background_alpha: 40,
            toggle_key: "F12".to_string(),
            fps: true,
            frame_time: false,
            gpu_stats: true,
            cpu_stats: true,
            gpu_temp: true,
            cpu_temp: true,
            gpu_load: false,
            cpu_load: false,
            ram: false,
            vram: false,
            battery: false,
            network: false,
            fan: false,
            resolution: false,
            engine: true,
            api: false,
            refresh_rate: false,
            gpu_name: false,
            vulkan_driver: false,
            wine: false,
            fps_limit: 0,
            fps_color: String::new(),
        }
    }
}

impl MangoHudOptions {
    /// Clé `MANGOHUD_CONFIG` complète, ou `None` si le HUD garde ses valeurs
    /// par défaut de MangoHud.
    pub fn config(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        let position = self.position.trim();
        if matches!(
            position,
            "top-left"
                | "top-right"
                | "bottom-left"
                | "bottom-right"
                | "top-center"
                | "bottom-center"
        ) {
            parts.push(format!("position={position}"));
        }
        if self.font_size > 0 {
            parts.push(format!("font_size={}", self.font_size.clamp(8, 72)));
        }
        if self.background_alpha > 0 {
            parts.push(format!(
                "background_alpha={:.2}",
                self.background_alpha.min(100) as f32 / 100.0
            ));
        }
        let toggle = self.toggle_key.trim();
        if !toggle.is_empty()
            && toggle.len() <= 24
            && toggle
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '_'))
        {
            parts.push(format!("toggle_hud={toggle}"));
        }
        for (enabled, key) in [
            (self.fps, "fps"),
            (self.frame_time, "frame_timing"),
            (self.gpu_stats, "gpu_stats"),
            (self.cpu_stats, "cpu_stats"),
            (self.gpu_temp, "gpu_temp"),
            (self.cpu_temp, "cpu_temp"),
            (self.gpu_load, "gpu_load"),
            (self.cpu_load, "cpu_load"),
            (self.ram, "ram"),
            (self.vram, "vram"),
            (self.battery, "battery"),
            (self.network, "network"),
            (self.fan, "fan"),
            (self.resolution, "resolution"),
            (self.engine, "engine"),
            (self.api, "api"),
            (self.refresh_rate, "refresh_rate"),
            (self.gpu_name, "gpu_name"),
            (self.vulkan_driver, "vulkan_driver"),
            (self.wine, "wine"),
        ] {
            if enabled {
                parts.push(key.to_string());
            }
        }
        if self.fps_limit > 0 {
            parts.push(format!("fps_limit={}", self.fps_limit.clamp(1, 1000)));
        }
        let color = self.fps_color.trim();
        if color.starts_with('#')
            && color.len() == 7
            && color[1..].chars().all(|ch| ch.is_ascii_hexdigit())
        {
            parts.push(format!("fps_color={color}"));
        }
        (!parts.is_empty()).then(|| parts.join(","))
    }

    /// Les réglages par défaut n'ajoutent pas de clé : MangoHud reste maître.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Options de lancement graphiques, réglées jeu par jeu : les cases à cocher
/// remplacent des variables (`MANGOHUD=1`) ou des commandes (`gamescope`,
/// `gamemoderun`) que tout le monde ne connaît pas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchOptions {
    /// `gamemoderun` : profil CPU de GameMode.
    pub gamemode: bool,
    /// `MANGOHUD=1` : surcouche de mesures MangoHud.
    pub mangohud: bool,
    /// gamescope autour du jeu (compositeur, mise à l'échelle).
    pub gamescope: bool,
    pub gamescope_width: u32,
    pub gamescope_height: u32,
    /// `-F fsr` : agrandissement FSR de gamescope.
    pub gamescope_fsr: bool,
    /// `--hdr-enabled` : sortie HDR de gamescope.
    pub gamescope_hdr: bool,
    /// `--adaptive-sync` : VRR (FreeSync/Adaptive-Sync) de gamescope.
    pub gamescope_vrr: bool,
    /// Limite d'images gamescope (0 = aucune).
    pub gamescope_fps: u32,
    /// Rendu sur la carte NVIDIA dédiée (PRIME offload).
    pub prime: bool,
    /// Commande wrapper : `%command%` y est remplacé par la commande du jeu.
    pub wrapper: String,
    /// Script exécuté dans un shell avant le lancement du jeu (vide = aucun).
    /// Sert par exemple à changer la disposition du clavier avec `setxkbmap`.
    pub pre_launch_script: String,
    /// Backends de synchronisation Wine (esync, fsync, ntsync ou aucun).
    pub wine_sync: WineSync,
    /// Réglages détaillés du HUD MangoHud, utilisés quand `mangohud` est actif.
    pub mangohud_options: MangoHudOptions,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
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
        }
    }
}

impl LaunchOptions {
    /// Vrai si une option change la ligne de commande (les variables seules
    /// comptent aussi : MangoHud et PRIME passent par l'environnement).
    pub fn any(&self) -> bool {
        self.gamemode
            || self.mangohud
            || self.gamescope
            || self.prime
            || !self.wrapper.trim().is_empty()
            || !self.pre_launch_script.trim().is_empty()
            || !self.wine_sync.is_auto()
    }

    /// Résolution gamescope, bornée pour ne jamais produire `0`.
    pub fn gamescope_size(&self) -> (u32, u32) {
        (
            self.gamescope_width.clamp(320, 7680),
            self.gamescope_height.clamp(200, 4320),
        )
    }
}

/// Modèle nommé de réglages de lancement, copié dans les jeux choisis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchProfile {
    pub id: String,
    pub name: String,
    pub args: String,
    pub env: Vec<EnvVar>,
    pub proton: Option<String>,
    pub umu: bool,
    pub proton_log: bool,
    pub anticheat: AnticheatMode,
    pub launch: LaunchOptions,
}

impl Default for LaunchProfile {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            args: String::new(),
            env: Vec::new(),
            proton: None,
            umu: false,
            proton_log: false,
            anticheat: AnticheatMode::None,
            launch: LaunchOptions::default(),
        }
    }
}

impl LaunchProfile {
    pub fn apply(&self, game: &mut Game) {
        game.args = self.args.clone();
        game.env = self.env.clone();
        game.proton = self
            .proton
            .as_ref()
            .map(|key| ProtonMode::Runtime(key.clone()))
            .unwrap_or_default();
        game.umu = self.umu;
        game.proton_log = self.proton_log;
        game.anticheat = self.anticheat;
        game.launch = self.launch.clone();
        game.inherited.retain(|key| {
            !matches!(
                key.as_str(),
                "args" | "env" | "proton" | "umu" | "proton_log" | "anticheat"
            ) && !key.starts_with("launch.")
        });
    }
}

impl Library {
    /// Jeux récemment lancés, pour le sous-menu du tray : les entrées sans
    /// exécutable ou dont toutes les éditions sont absentes ne sont pas
    /// proposées.
    pub fn recent_games(&self, limit: usize) -> Vec<&Game> {
        let mut recent: Vec<&Game> = self
            .games
            .iter()
            .filter(|game| game.last_played.is_some())
            .filter(|game| !game.exe_missing())
            .filter(|game| {
                game.installations.is_empty()
                    || game
                        .installations
                        .iter()
                        .any(|installation| installation.installed)
            })
            .collect();
        recent.sort_by(|a, b| {
            b.last_played
                .cmp(&a.last_played)
                .then_with(|| a.name.cmp(&b.name))
        });
        recent.truncate(limit);
        recent
    }
}

/// Une édition installée d'un jeu. Une fiche Quark peut réunir plusieurs
/// installations (Steam, Epic, GOG, locale) sans dupliquer les métadonnées, les
/// artworks, les notes ou le temps de jeu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Installation {
    /// Stable pour la vie de la configuration : `local:<jeu>` ou
    /// `<boutique>:<identifiant produit>`.
    pub id: String,
    /// Boutique d'origine. `None` désigne une installation ajoutée à la main.
    pub provider: Option<crate::providers::Provider>,
    /// Identifiant du produit chez la boutique (App name Epic, ID GOG…).
    pub product_id: Option<String>,
    /// Nom lisible de l'édition (« Steam », « GOG »…).
    pub label: String,
    /// Dossier d'installation, quand la boutique le publie.
    pub path: Option<String>,
    /// Exécutable de cette édition.
    pub exe: String,
    /// Préfixe Proton propre à cette édition (vide = préfixe du jeu).
    pub prefix: Option<String>,
    /// Dossier de sauvegarde utilisé par la synchronisation cloud.
    pub save_path: Option<String>,
    /// Dernier horodatage de synchronisation GOG (`gogdl save-sync --ts`).
    pub save_sync_ts: Option<i64>,
    /// Dernière synchronisation cloud réussie.
    pub last_synced: Option<i64>,
    /// L'édition est réellement présente sur le disque.
    pub installed: bool,
}

impl Default for Installation {
    fn default() -> Self {
        Self {
            id: new_id(),
            provider: None,
            product_id: None,
            label: "Installation locale".to_string(),
            path: None,
            exe: String::new(),
            prefix: None,
            save_path: None,
            save_sync_ts: None,
            last_synced: None,
            installed: true,
        }
    }
}

impl Installation {
    pub fn source_label(&self) -> &'static str {
        match self.provider {
            None => "Locale",
            Some(crate::providers::Provider::Steam) => "Steam",
            Some(crate::providers::Provider::Epic) => "Epic Games",
            Some(crate::providers::Provider::Gog) => "GOG",
            Some(crate::providers::Provider::Itch) => "itch.io",
        }
    }

    pub fn slug(&self) -> &'static str {
        match self.provider {
            None => "local",
            Some(crate::providers::Provider::Steam) => "steam",
            Some(crate::providers::Provider::Epic) => "epic",
            Some(crate::providers::Provider::Gog) => "gog",
            Some(crate::providers::Provider::Itch) => "itch",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ModSources {
    /// Communauté Thunderstore (identifiant d'URL, ex. `lethal-company`).
    pub thunderstore: String,
    /// Identifiant numérique de jeu GameBanana.
    pub gamebanana: String,
    /// Domaine Nexus Mods (ex. `skyrimspecialedition`).
    pub nexus: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub exe: String,
    /// Arguments supplémentaires passés après l'exécutable.
    pub args: String,
    /// AppID Steam si le jeu a été rapproché de la fiche Steam.
    pub steam_app_id: Option<u32>,
    /// Identifiant RAWG si le jeu a été rapproché de la fiche RAWG.
    pub rawg_id: Option<u64>,
    /// Identifiant IGDB si le jeu a été rapproché de la fiche IGDB.
    pub igdb_id: Option<u64>,
    /// Identifiant SteamGridDB si le jeu vient de la recherche SteamGridDB.
    pub sgdb_id: Option<u64>,
    pub artwork: Artwork,
    pub playtime_secs: u64,
    pub last_played: Option<i64>,
    pub added_at: i64,
    pub proton: ProtonMode,
    /// Préfixe Proton propre à ce jeu (écrase le préfixe par défaut).
    pub prefix: Option<String>,
    /// Variables d'environnement propres au jeu (prioritaires sur celles des
    /// réglages généraux).
    pub env: Vec<EnvVar>,
    /// Dossier analysé pour proposer des DLL dans l'onglet « DLL overrides ».
    /// Vide = dossier de l'exécutable du jeu.
    pub dll_source: Option<String>,
    /// Runtime anti-triche à utiliser pour ce jeu (aucun par défaut).
    pub anticheat: AnticheatMode,
    /// Options de lancement graphiques (GameMode, MangoHud, gamescope…).
    pub launch: LaunchOptions,
    /// Lance le jeu par umu-launcher (`umu-run`) plutôt que par le script
    /// Proton de Steam.
    pub umu: bool,
    /// GAMEID transmis à umu (« 0 » quand il n'est pas renseigné).
    pub umu_game_id: String,
    /// `PROTON_LOG=1` : Proton écrit un journal détaillé dans le dossier de
    /// logs du jeu, à côté de la sortie standard capturée.
    pub proton_log: bool,
    /// Statut personnel (à jouer, en cours, terminé, abandonné).
    pub status: GameStatus,
    /// Notes personnelles, libres.
    pub notes: String,
    /// Jeu marqué comme favori, épinglé en tête de l'accueil et de la bibliothèque.
    pub favorite: bool,
    /// Tags personnels (« coop », « détente »…) qui servent de catégories.
    pub tags: Vec<String>,
    /// Échelle du logo dans la fiche, en pourcentage (50 à 200).
    #[serde(default = "default_logo_scale")]
    pub logo_scale: u8,
    /// Fiche Steam : développeur, genres, date de sortie, description courte.
    pub developer: String,
    pub genres: Vec<String>,
    pub released: String,
    pub description: String,
    /// Historique des sessions, du plus ancien au plus récent.
    pub sessions: Vec<PlaySession>,
    /// Éditions installées de ce jeu. La première est créée automatiquement
    /// depuis l'ancien champ `exe` à la première ouverture.
    pub installations: Vec<Installation>,
    /// Édition utilisée par « Jouer ». Vide = la première installation.
    pub active_installation: Option<String>,
    /// Onglets proposés dans la fiche de ce jeu. Vide = tous les onglets.
    #[serde(default = "all_detail_tabs")]
    pub tabs: Vec<DetailTab>,
    /// Sources de mods propres à ce jeu (vide = détection automatique).
    pub mod_sources: ModSources,
    /// Clés de réglages qui suivent encore les valeurs globales de
    /// « Valeurs par défaut des jeux ». Une clé absente est personnalisée.
    #[serde(default)]
    pub inherited: Vec<String>,
}

pub fn default_logo_scale() -> u8 {
    100
}

pub fn clamp_logo_scale(value: u8) -> u8 {
    value.clamp(50, 200)
}

impl Default for Game {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            exe: String::new(),
            args: String::new(),
            steam_app_id: None,
            rawg_id: None,
            igdb_id: None,
            sgdb_id: None,
            artwork: Artwork::default(),
            playtime_secs: 0,
            last_played: None,
            added_at: now_ts(),
            proton: ProtonMode::Default,
            prefix: None,
            env: Vec::new(),
            dll_source: None,
            anticheat: AnticheatMode::None,
            launch: LaunchOptions::default(),
            umu: false,
            umu_game_id: String::new(),
            proton_log: false,
            status: GameStatus::None,
            notes: String::new(),
            favorite: false,
            tags: Vec::new(),
            developer: String::new(),
            genres: Vec::new(),
            released: String::new(),
            description: String::new(),
            logo_scale: default_logo_scale(),
            sessions: Vec::new(),
            installations: Vec::new(),
            active_installation: None,
            tabs: all_detail_tabs(),
            mod_sources: ModSources::default(),
            inherited: Vec::new(),
        }
    }
}

fn envs_equal(left: &[EnvVar], right: &[EnvVar]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut used = vec![false; right.len()];
    left.iter().all(|variable| {
        let found = right
            .iter()
            .enumerate()
            .find(|(index, other)| !used[*index] && *other == variable);
        match found {
            Some((index, _)) => {
                used[index] = true;
                true
            }
            None => false,
        }
    })
}

/// Préfixe automatique d'une installation supplémentaire.
///
/// `legacy_ready` indique que `prefix_root()/<jeu>` contient déjà un `drive_c`
/// (donc probablement les sauvegardes historiques). Dans ce cas, on ne crée
/// pas de dossier séparé : l'édition activée doit continuer à voir ces saves.
fn auto_installation_prefix(
    game_id: &str,
    slug: &str,
    installation_count: usize,
    legacy_ready: bool,
) -> Option<PathBuf> {
    (installation_count > 1 && !legacy_ready)
        .then(|| prefix_root().join(format!("{game_id}-{slug}")))
}

impl Game {
    pub fn new(name: impl Into<String>, exe: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            exe: exe.into(),
            ..Default::default()
        }
    }

    /// Recherche libre de la bibliothèque : accents ignorés, chaque champ
    /// comparé séparément (titre, développeur, tags, genres). Une recherche
    /// vide correspond à tout.
    pub fn matches_query(&self, query: &str) -> bool {
        let needle = normalized_search(query.trim());
        if needle.is_empty() {
            return true;
        }
        [self.name.as_str(), self.developer.as_str()]
            .iter()
            .any(|field| normalized_search(field).contains(&needle))
            || self
                .tags
                .iter()
                .chain(self.genres.iter())
                .any(|field| normalized_search(field).contains(&needle))
    }

    pub fn exe_path(&self) -> PathBuf {
        PathBuf::from(expand_tilde(&self.exe))
    }

    pub fn inherits(&self, key: &str) -> bool {
        self.inherited.iter().any(|current| current == key)
    }

    fn set_inherited(&mut self, key: &str, inherited: bool) {
        let present = self.inherits(key);
        match (inherited, present) {
            (true, false) => self.inherited.push(key.to_string()),
            (false, true) => self.inherited.retain(|current| current != key),
            _ => {}
        }
    }

    /// Valeurs réellement utilisées. Les défauts globaux sont copiés à l'ajout
    /// du jeu : les modifier ensuite ne touche plus les jeux existants, et
    /// cette copie reste donc la seule source de vérité.
    pub fn effective(&self, _settings: &Settings) -> Game {
        self.clone()
    }

    fn inheritance_state(&self, settings: &Settings) -> Vec<(&'static str, bool)> {
        let proton_default = settings
            .default_proton
            .clone()
            .map(ProtonMode::Runtime)
            .unwrap_or(ProtonMode::Default);
        let launch = &settings.default_launch;
        vec![
            ("args", self.args.trim() == settings.default_args.trim()),
            ("proton", self.proton == proton_default),
            ("prefix", self.prefix == settings.default_prefix),
            ("anticheat", self.anticheat == settings.default_anticheat),
            ("umu", self.umu == settings.default_umu),
            ("proton_log", self.proton_log == settings.default_proton_log),
            ("launch.gamemode", self.launch.gamemode == launch.gamemode),
            ("launch.mangohud", self.launch.mangohud == launch.mangohud),
            (
                "launch.gamescope",
                self.launch.gamescope == launch.gamescope,
            ),
            (
                "launch.gamescope_width",
                self.launch.gamescope_width == launch.gamescope_width,
            ),
            (
                "launch.gamescope_height",
                self.launch.gamescope_height == launch.gamescope_height,
            ),
            (
                "launch.gamescope_fsr",
                self.launch.gamescope_fsr == launch.gamescope_fsr,
            ),
            (
                "launch.gamescope_hdr",
                self.launch.gamescope_hdr == launch.gamescope_hdr,
            ),
            (
                "launch.gamescope_vrr",
                self.launch.gamescope_vrr == launch.gamescope_vrr,
            ),
            (
                "launch.gamescope_fps",
                self.launch.gamescope_fps == launch.gamescope_fps,
            ),
            ("launch.prime", self.launch.prime == launch.prime),
            ("launch.wrapper", self.launch.wrapper == launch.wrapper),
            (
                "launch.pre_launch_script",
                self.launch.pre_launch_script == launch.pre_launch_script,
            ),
            (
                "launch.wine_sync",
                self.launch.wine_sync == launch.wine_sync,
            ),
            (
                "launch.mangohud_options",
                self.launch.mangohud_options == launch.mangohud_options,
            ),
            ("env", envs_equal(&self.env, &settings.default_env)),
            ("tabs", self.tabs == settings.default_tabs),
        ]
    }

    /// Clés dont la valeur du jeu est encore égale au défaut global courant.
    ///
    /// L'interface s'en sert pour son badge « défaut » : contrairement au
    /// champ stocké `inherited`, cette liste reste juste après un changement
    /// de défaut global.
    pub fn matches_defaults(&self, settings: &Settings) -> Vec<String> {
        self.inheritance_state(settings)
            .into_iter()
            .filter(|(_, equal)| *equal)
            .map(|(key, _)| key.to_string())
            .collect()
    }

    /// Recalcule le drapeau stocké `inherited` à partir des valeurs actuelles.
    /// Appelée à la migration et à l'ajout d'un jeu ; l'interface compare
    /// désormais les valeurs avec [`Game::matches_defaults`].
    pub fn refresh_inherited(&mut self, settings: &Settings) {
        for (key, equal) in self.inheritance_state(settings) {
            self.set_inherited(key, equal);
        }
    }

    /// Recalcule seulement les clés modifiées par l'utilisateur. Les autres
    /// clés héritées restent héritées même si leur copie stockée date d'un
    /// ancien défaut global ; une clé non héritée qui devient égale au défaut
    /// est rattachée à l'héritage.
    pub fn refresh_inherited_touched(&mut self, settings: &Settings, touched: &[String]) {
        for (key, equal) in self.inheritance_state(settings) {
            if touched.iter().any(|current| current.as_str() == key) {
                self.set_inherited(key, equal);
            } else if !self.inherits(key) && equal {
                self.set_inherited(key, true);
            }
        }
    }

    /// Installation actuellement sélectionnée pour le lancement.
    pub fn active_installation(&self) -> Option<&Installation> {
        self.active_installation
            .as_deref()
            .and_then(|id| {
                self.installations
                    .iter()
                    .find(|installation| installation.id == id)
            })
            .or_else(|| self.installations.first())
    }

    /// Bascule vers une édition installée. L'exécutable et le préfixe de
    /// l'édition deviennent ceux du jeu, ce qui laisse tout le code de
    /// lancement (Proton, umu, journal) inchangé.
    pub fn activate_installation(&mut self, id: &str) -> bool {
        let Some(installation) = self
            .installations
            .iter()
            .find(|installation| installation.id == id)
            .cloned()
        else {
            return false;
        };
        self.active_installation = Some(installation.id.clone());
        self.exe = installation.exe.clone();
        self.prefix = installation.prefix.clone();
        // Une deuxième édition ne reçoit un préfixe séparé que si le dossier
        // historique n'existe pas encore. S'il existe, il contient les saves
        // de l'utilisateur : le réutiliser évite de les rendre invisibles en
        // basculant d'une installation locale vers Epic/GOG.
        let legacy = prefix_root().join(&self.id);
        if self.prefix.is_none()
            && let Some(prefix) = auto_installation_prefix(
                &self.id,
                installation.slug(),
                self.installations.len(),
                legacy.join("drive_c").is_dir(),
            )
        {
            self.prefix = Some(prefix.display().to_string());
        }
        true
    }

    /// Ajoute ou met à jour une édition sans créer de doublon.
    pub fn upsert_installation(&mut self, installation: Installation) -> bool {
        let existing = self.installations.iter_mut().find(|current| {
            current.id == installation.id
                || (current.provider == installation.provider
                    && current.provider.is_some()
                    && current.product_id == installation.product_id)
        });
        match existing {
            Some(current) => {
                let id = current.id.clone();
                // `migrate_installations` reconstruit l'édition depuis la fiche
                // de boutique à chaque sauvegarde. Elle ne connaît ni le
                // préfixe choisi, ni l'horodatage GOG, ni le dossier de
                // sauvegarde : ces valeurs locales doivent survivre au merge.
                *current = Installation {
                    exe: if installation.exe.trim().is_empty() {
                        current.exe.clone()
                    } else {
                        installation.exe.clone()
                    },
                    prefix: current.prefix.clone().or(installation.prefix),
                    save_path: current.save_path.clone().or(installation.save_path),
                    save_sync_ts: current.save_sync_ts.or(installation.save_sync_ts),
                    last_synced: current.last_synced.or(installation.last_synced),
                    ..installation
                };
                current.id = id;
                false
            }
            None => {
                self.installations.push(installation);
                true
            }
        }
    }

    /// Crée l'installation locale des anciennes configurations et recale les
    /// champs historiques sur l'édition active.
    pub fn normalize_installations(&mut self) {
        if self.installations.is_empty() && !self.exe.trim().is_empty() {
            let path = self
                .exe_path()
                .parent()
                .map(|parent| parent.display().to_string());
            self.installations.push(Installation {
                id: format!("local:{}", self.id),
                provider: None,
                product_id: None,
                label: "Installation locale".to_string(),
                path,
                exe: self.exe.clone(),
                prefix: self.prefix.clone(),
                save_path: None,
                save_sync_ts: None,
                last_synced: None,
                installed: true,
            });
        }
        if self.active_installation.is_none() && !self.installations.is_empty() {
            self.active_installation = self.installations.first().map(|i| i.id.clone());
        }
        let active = self
            .active_installation
            .clone()
            .or_else(|| self.installations.first().map(|i| i.id.clone()));
        let exe_path = self.exe_path();
        if let Some(installation) = active.and_then(|id| {
            self.installations
                .iter_mut()
                .find(|installation| installation.id == id)
        }) {
            let belongs_to_installation = installation
                .path
                .as_deref()
                .map(|path| exe_path.starts_with(path))
                .unwrap_or(false);
            if !self.exe.trim().is_empty()
                && (installation.provider.is_none() || belongs_to_installation)
            {
                installation.exe = self.exe.clone();
            } else if !installation.exe.trim().is_empty() {
                self.exe = installation.exe.clone();
            }
            if self.prefix.is_some() {
                installation.prefix = self.prefix.clone();
            }
            self.active_installation = Some(installation.id.clone());
        }
    }

    /// Vrai si l'exécutable est un binaire Linux : il démarre sans Proton.
    pub fn is_native(&self) -> bool {
        !crate::proton::looks_windows(&self.exe_path())
    }

    /// AppID à passer à `steam://launch/<appid>` pour l'édition active.
    ///
    /// Seule une installation Steam déclenche ce lancement : un simple
    /// rapprochement de fiche (`steam_app_id`) ne suffit pas, sinon un jeu
    /// local serait confié à Steam à tort.
    pub fn steam_launch_app_id(&self) -> Option<u32> {
        let installation = self.active_installation()?;
        if installation.provider != Some(crate::providers::Provider::Steam) {
            return None;
        }
        installation
            .product_id
            .as_deref()
            .and_then(|value| value.trim().parse::<u32>().ok())
            .filter(|app_id| *app_id > 0)
    }

    /// Le jeu est lancé par Steam, jamais par son exécutable local.
    pub fn launches_via_steam(&self) -> bool {
        self.steam_launch_app_id().is_some()
    }

    /// Préfixe Proton effectif : jeu > installation active > dossier géré par
    /// Quark.
    ///
    /// Le dossier choisi est utilisé **tel quel** : Quark n'y crée aucun
    /// sous-dossier. Le préfixe « par défaut » des réglages n'est pas relu ici :
    /// il est recopié une seule fois dans chaque jeu lors de la migration, puis
    /// chaque jeu garde le sien (changer le défaut ne déplace pas les saves
    /// d'un jeu déjà configuré). Seul le repli automatique range les préfixes
    /// sous `~/.local/share/quark/prefixes/`.
    pub fn prefix_path(&self, _s: &Settings) -> PathBuf {
        if let Some(p) = self.prefix.as_ref().filter(|p| !p.trim().is_empty()) {
            return PathBuf::from(expand_tilde(p));
        }
        if let Some(p) = self
            .active_installation()
            .and_then(|installation| installation.prefix.as_ref())
            .filter(|p| !p.trim().is_empty())
        {
            return PathBuf::from(expand_tilde(p));
        }
        prefix_root().join(&self.id)
    }

    /// Préfixe Wine réellement écrit par le runtime : Proton range son
    /// `drive_c` dans `<préfixe>/pfx`, tandis qu'umu utilise directement le
    /// dossier `WINEPREFIX`. Confondre les deux fait chercher `user.reg` et les
    /// sauvegardes au mauvais endroit pour les jeux lancés par umu.
    pub fn wine_prefix_path(&self, settings: &Settings) -> PathBuf {
        let root = self.prefix_path(settings);
        if self.umu { root } else { root.join("pfx") }
    }

    pub fn playtime_label(&self) -> String {
        if self.playtime_secs == 0 {
            crate::i18n::tr("Aucune session")
        } else {
            human_playtime(self.playtime_secs)
        }
    }

    /// Vrai si l'exécutable est absent : chemin vide, ou fichier introuvable.
    /// Un nom de commande sans `/` (« steam ») n'est pas un chemin, il reste
    /// accepté (c'est le PATH qui décidera).
    pub fn exe_missing(&self) -> bool {
        if self.launches_via_steam() {
            return false;
        }
        let exe = self.exe.trim();
        if exe.is_empty() {
            return true;
        }
        if !exe.contains('/') {
            return false;
        }
        !self.exe_path().is_file()
    }

    /// Inscrit une session à l'historique et au temps de jeu.
    ///
    /// L'appel est idempotent pour un même début de session : Quark écrit un
    /// point de contrôle toutes les minutes pendant la partie, puis l'inscription
    /// finale met simplement la durée à jour au lieu de la compter deux fois. Si
    /// Quark est tué en cours de partie, le temps déjà joué est donc conservé.
    pub fn record_session(&mut self, start: i64, secs: u64) {
        let secs = secs.max(1);
        match self
            .sessions
            .iter_mut()
            .find(|session| session.start == start)
        {
            Some(existing) => {
                self.playtime_secs = self.playtime_secs.saturating_sub(existing.secs) + secs;
                existing.secs = secs;
            }
            None => {
                self.sessions.push(PlaySession { start, secs });
                self.playtime_secs += secs;
            }
        }
        self.last_played = Some(start + secs as i64);
        // Le statut reste un choix manuel : lancer ou jouer un jeu « à jouer »
        // ne doit pas le faire passer tout seul « en cours ».
    }

    pub fn last_played_label(&self) -> String {
        match self.last_played {
            Some(t) => human_ago(t),
            None => crate::i18n::tr("Jamais lancé"),
        }
    }

    /// Lettre de secours quand le jeu n'a pas d'icône (voir [`monogram_letter`]).
    pub fn monogram_letter(&self) -> String {
        monogram_letter(&self.name)
    }
}

/// Articles ignorés pour choisir la lettre d'un jeu sans icône.
const ARTICLES: [&str; 16] = [
    "the", "a", "an", "le", "la", "les", "l", "un", "une", "des", "el", "los", "las", "il", "lo",
    "der",
];

/// Première lettre d'un titre, articles initiaux ignorés : « The Witcher 3 »
/// donne « W », « Les Chevaliers de Baphomet » donne « C », « 7 Days to Die »
/// donne « 7 ». Un titre vide donne « ? ».
pub fn monogram_letter(name: &str) -> String {
    let mut rest = name.trim();
    loop {
        let mut stripped: Option<&str> = None;
        for article in ARTICLES {
            let length = article.len();
            // L'article doit être un mot à part entière : suivi d'un espace, d'une
            // apostrophe ou d'un tiret (« l'Abbaye », « Les-Chevaliers »).
            if rest.len() <= length || !rest.is_char_boundary(length) {
                continue;
            }
            if !rest[..length].eq_ignore_ascii_case(article) {
                continue;
            }
            let tail = &rest[length..];
            let separateur = matches!(tail.chars().next(), Some(' ' | '\'' | '\u{2019}' | '-'));
            if separateur {
                stripped = Some(tail.trim_start_matches(|c: char| {
                    c == ' ' || c == '\'' || c == '\u{2019}' || c == '-'
                }));
                break;
            }
        }
        match stripped {
            Some(next) if !next.is_empty() => rest = next,
            _ => break,
        }
    }
    rest.chars()
        .find(|c| c.is_alphanumeric())
        .or_else(|| name.trim().chars().next())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

pub fn human_playtime(secs: u64) -> String {
    if secs < 60 {
        "< 1 min".to_string()
    } else if secs < 3600 {
        format!("{} min", secs / 60)
    } else {
        format!("{} h", crate::i18n::format_decimal(secs as f64 / 3600.0, 1))
    }
}

pub fn human_ago(ts: i64) -> String {
    let delta = (now_ts() - ts).max(0) as u64;
    match delta {
        0..=59 => crate::i18n::tr("à l'instant"),
        60..=3599 => crate::i18n::tr_with("il y a {} min", &[&(delta / 60).to_string()]),
        3600..=86_399 => crate::i18n::tr_with("il y a {} h", &[&(delta / 3600).to_string()]),
        86_400..=2_591_999 => {
            let d = delta / 86_400;
            if d == 1 {
                crate::i18n::tr("hier")
            } else {
                crate::i18n::tr_with("il y a {} jours", &[&d.to_string()])
            }
        }
        _ => {
            let m = delta / 2_592_000;
            if m == 1 {
                crate::i18n::tr("il y a 1 mois")
            } else {
                crate::i18n::tr_with("il y a {} mois", &[&m.to_string()])
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Bibliothèque
// ---------------------------------------------------------------------------

/// Un enregistrement de boutique n'est « installé » que si son dossier est
/// encore là : une désinstallation faite hors de Quark ne doit pas laisser une
/// pastille « installé » sur une fiche vide.
fn provider_record_installed(record: &crate::providers::ProviderGame) -> bool {
    record
        .install_path
        .as_ref()
        .is_none_or(|path| path.is_dir())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub games: Vec<Game>,
    pub settings: Settings,
    /// Installations des boutiques externes, séparées des fiches Quark.
    pub provider_library: crate::providers::ProviderLibrary,
    /// Erreur de chargement : la bibliothèque reste alors en lecture seule
    /// pour ne jamais écraser un fichier illisible ou inaccessible.
    #[serde(skip)]
    pub load_error: Option<String>,
}

/// Nom de secours unique : une nouvelle corruption ne doit jamais écraser la
/// copie de la précédente.
fn unique_corrupt_path(base: &str) -> PathBuf {
    let dir = config_dir();
    let stamp = now_ts();
    for attempt in 0..100 {
        let name = if attempt == 0 {
            format!("{base}.corrompu-{stamp}")
        } else {
            format!("{base}.corrompu-{stamp}-{attempt}")
        };
        let path = dir.join(name);
        if !path.exists() {
            return path;
        }
    }
    dir.join(format!("{base}.corrompu-{stamp}-{}", std::process::id()))
}

/// Recopie les clés API des réglages vers `credentials.json`. Une clé vidée
/// dans les réglages est retirée des identifiants au lieu d'y rester latente.
fn sync_credentials(
    credentials: &mut crate::providers::credentials::Credentials,
    settings: &Settings,
) -> bool {
    let mut changed = false;
    for (value, stored) in [
        (&settings.sgdb_api_key, &mut credentials.sgdb_api_key),
        (&settings.rawg_api_key, &mut credentials.rawg_api_key),
        (
            &settings.igdb_client_secret,
            &mut credentials.igdb_client_secret,
        ),
        (&settings.nexus_api_key, &mut credentials.nexus_api_key),
    ] {
        let value = value.trim();
        if value.is_empty() {
            changed |= stored.take().is_some();
        } else if stored.as_deref() != Some(value) {
            *stored = Some(value.to_string());
            changed = true;
        }
    }
    changed
}

impl Library {
    /// Jeux visibles selon les filtres de l'accueil (genre, tag, statut).
    pub fn filtered_ids(&self, sort: HomeSort) -> Vec<String> {
        let settings = &self.settings;
        self.home_ids(sort)
            .into_iter()
            .filter(|id| {
                self.get(id).is_some_and(|game| {
                    self.matches(
                        game,
                        &settings.home_genre,
                        &settings.home_tag,
                        settings.home_status,
                    )
                })
            })
            .collect()
    }

    pub fn load() -> Self {
        let path = config_path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut library = Self::default();
                library.settings.ui_language = detect_ui_language();
                library.migrate_secrets();
                return library;
            }
            Err(error) => {
                let message = format!(
                    "Bibliothèque illisible ({}) : {error}. Aucune sauvegarde ne sera faite pour ne pas écraser le fichier.",
                    path.display()
                );
                eprintln!("[quark] {message}");
                return Self {
                    load_error: Some(message),
                    ..Self::default()
                };
            }
        };
        match serde_json::from_str::<Library>(&text) {
            Ok(mut lib) => {
                let legacy_fields = [
                    "saved_views",
                    "saved_views_seeded",
                    "steam_api_key",
                    "steam_id64",
                ]
                .iter()
                .any(|field| text.contains(&format!("\"{field}\"")));
                lib.migrate_defaults();
                lib.migrate_screenshot_tab();
                lib.migrate_secrets();
                if legacy_fields {
                    // Réécrit tout de suite `config.json` sans les champs
                    // retirés, au lieu d'attendre une modification quelconque.
                    let _ = lib.save();
                }
                lib
            }
            Err(error) => {
                let backup = unique_corrupt_path("config.json");
                let _ = std::fs::copy(&path, &backup);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ =
                        std::fs::set_permissions(&backup, std::fs::Permissions::from_mode(0o600));
                }
                let message = format!(
                    "Bibliothèque illisible ({}) : {error}. Copie conservée dans {}. Aucune sauvegarde ne sera faite pour ne pas écraser le fichier.",
                    path.display(),
                    backup.display()
                );
                eprintln!("[quark] {message}");
                Self {
                    load_error: Some(message),
                    ..Self::default()
                }
            }
        }
    }

    /// Ajoute l'onglet Captures aux configurations 2.8 qui utilisaient encore
    /// la liste complète des onglets. La migration n'a lieu qu'une fois.
    fn migrate_screenshot_tab(&mut self) {
        if self.settings.screenshots_tab_added {
            return;
        }
        let old: Vec<DetailTab> = DetailTab::ALL
            .into_iter()
            .filter(|tab| *tab != DetailTab::Screenshots)
            .collect();
        if self.settings.default_tabs == old {
            self.settings.default_tabs = all_detail_tabs();
        }
        for game in &mut self.games {
            if game.tabs == old {
                game.tabs = all_detail_tabs();
            }
        }
        self.settings.screenshots_tab_added = true;
    }

    /// Déplace les anciens secrets de `config.json` vers `credentials.json`
    /// (0600) puis recharge les secrets depuis ce fichier. Le fichier de
    /// configuration ne les contient plus : ils sont ignorés à la sérialisation.
    fn migrate_secrets(&mut self) {
        let path = credentials_path();
        let mut credentials = crate::providers::credentials::load(&path).unwrap_or_default();
        let mut changed = false;
        for (setting, stored) in [
            (
                &mut self.settings.sgdb_api_key,
                &mut credentials.sgdb_api_key,
            ),
            (
                &mut self.settings.rawg_api_key,
                &mut credentials.rawg_api_key,
            ),
            (
                &mut self.settings.igdb_client_secret,
                &mut credentials.igdb_client_secret,
            ),
            (
                &mut self.settings.nexus_api_key,
                &mut credentials.nexus_api_key,
            ),
        ] {
            let value = setting.trim().to_string();
            if !value.is_empty() {
                *stored = Some(value);
                setting.clear();
                changed = true;
            }
        }
        if changed && crate::providers::credentials::save_atomic(&path, &credentials).is_err() {
            eprintln!("[quark] impossible d'enregistrer les secrets dans credentials.json");
        }
        self.settings.sgdb_api_key = credentials.sgdb_api_key.unwrap_or_default();
        self.settings.rawg_api_key = credentials.rawg_api_key.unwrap_or_default();
        self.settings.igdb_client_secret = credentials.igdb_client_secret.unwrap_or_default();
        self.settings.nexus_api_key = credentials.nexus_api_key.unwrap_or_default();
    }

    fn sync_secrets(&self) {
        let path = credentials_path();
        let mut credentials = crate::providers::credentials::load(&path).unwrap_or_default();
        if sync_credentials(&mut credentials, &self.settings) {
            let _ = crate::providers::credentials::save_atomic(&path, &credentials);
        }
    }

    /// Écrit la configuration de façon durable : fichier temporaire, `fsync`,
    /// puis renommage atomique. Un chargement en erreur rend la sauvegarde
    /// impossible tant que l'utilisateur n'a pas réparé le fichier.
    pub fn save(&mut self) -> Result<(), String> {
        if let Some(error) = &self.load_error {
            return Err(error.clone());
        }
        self.migrate_installations();
        self.sync_secrets();
        std::fs::create_dir_all(config_dir()).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = config_dir().join(format!(
            "config.json.tmp-{}-{}-{}",
            std::process::id(),
            now_ts(),
            new_id()
        ));
        let result = (|| -> Result<(), String> {
            use std::io::Write as _;
            let mut options = std::fs::OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp).map_err(|e| e.to_string())?;
            file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, config_path()).map_err(|e| e.to_string())?;
            if let Ok(directory) = std::fs::File::open(config_dir()) {
                let _ = directory.sync_all();
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }

    /// Ancienne version : `settings.env` était appliqué à tous les lancements.
    /// Les variables sont désormais recopiées dans chaque jeu, donc on les
    /// verse une seule fois dans ceux qui n'en ont pas encore : le lancement
    /// des jeux existants ne change pas.
    pub fn migrate_defaults(&mut self) {
        self.settings.migrate_save_root();
        self.migrate_installations();
        // 2.2.3 a brièvement installé une extension officielle par défaut.
        // On la retire une fois pour que 2.2.4 parte d'une recherche vide.
        const LEGACY_DEFAULT_SOURCE: &str = "https://raw.githubusercontent.com/Matheotaku4/Quark-sites-extension/main/quark-sites.json";
        if !self.settings.extension_defaults_cleared {
            self.settings
                .extension_sources
                .retain(|source| source != LEGACY_DEFAULT_SOURCE);
            self.settings.extension_defaults_cleared = true;
        }
        // Toute configuration chargée depuis le disque appartient à un
        // utilisateur existant : la mise à jour ne lui impose pas le parcours
        // de bienvenue. Un fichier absent reste une installation neuve.
        self.settings.onboarding_done = true;
        // Le préfixe par défaut était appliqué à la volée à tous les jeux qui
        // n'en avaient pas : changer le réglage déplaçait donc leurs saves.
        // On le recopie une seule fois dans ces jeux ; ensuite le réglage ne
        // concerne plus que les nouveaux jeux.
        if !self.settings.prefix_defaults_migrated {
            if let Some(prefix) = self
                .settings
                .default_prefix
                .clone()
                .filter(|prefix| !prefix.trim().is_empty())
            {
                for game in &mut self.games {
                    let has_installation_prefix = game
                        .active_installation()
                        .and_then(|installation| installation.prefix.as_deref())
                        .is_some_and(|prefix| !prefix.trim().is_empty());
                    let has_game_prefix = game
                        .prefix
                        .as_deref()
                        .is_some_and(|prefix| !prefix.trim().is_empty());
                    if !has_game_prefix && !has_installation_prefix {
                        game.prefix = Some(prefix.clone());
                    }
                }
            }
            self.settings.prefix_defaults_migrated = true;
        }
        // Anciennes installations : rattache une fiche fournisseur à la racine
        // par défaut quand son chemin y est clairement contenu, pour que la
        // désinstallation puisse vérifier la racine. Indépendant de
        // `defaults_migrated`, déjà vrai dans les configurations récentes.
        let root = self.settings.install_root();
        for game in &mut self.provider_library.games {
            if game.install_root.is_none()
                && game
                    .install_path
                    .as_ref()
                    .is_some_and(|path| path.starts_with(&root))
            {
                game.install_root = Some(root.clone());
            }
        }
        if !self.settings.defaults_migrated {
            if !self.settings.default_env.is_empty() {
                for game in &mut self.games {
                    if game.env.is_empty() {
                        game.env = self.settings.default_env.clone();
                    }
                }
            }
            self.settings.defaults_migrated = true;
        }
        self.migrate_inheritance();
    }

    /// Passe les réglages de jeu au modèle d'héritage global → jeu.
    ///
    /// Une sauvegarde est écrite avant la première migration. Les valeurs qui
    /// étaient égales au défaut global deviennent « héritées » ; les autres
    /// restent personnalisées. Un jeu sans clé héritée garde exactement son
    /// lancement précédent.
    fn migrate_inheritance(&mut self) {
        const CURRENT_SCHEMA: u32 = 2;
        if self.settings.schema_version >= CURRENT_SCHEMA {
            return;
        }
        let path = config_path();
        if path.is_file() {
            let backup = config_dir().join(format!(
                "config.json.bak-{}-{}",
                env!("CARGO_PKG_VERSION"),
                now_ts()
            ));
            if let Err(error) = std::fs::copy(&path, &backup) {
                eprintln!(
                    "[quark] sauvegarde de configuration impossible ({}) : {error}",
                    backup.display()
                );
            }
        }
        let settings = self.settings.clone();
        for game in &mut self.games {
            game.refresh_inherited(&settings);
        }
        self.settings.schema_version = CURRENT_SCHEMA;
    }

    /// Relie les fiches de boutique aux installations de la bibliothèque
    /// unifiée. Idempotent : appelé au chargement et avant chaque sauvegarde.
    pub fn migrate_installations(&mut self) {
        for game in &mut self.games {
            game.normalize_installations();
            // Les versions précédentes ont pu enregistrer un préfixe
            // `<jeu>-epic` encore vide alors que le dossier historique existe.
            // On l'oublie pour retrouver les sauvegardes ; un préfixe déjà
            // initialisé ou choisi à la main n'est jamais touché.
            let legacy = prefix_root().join(&game.id);
            if !legacy.join("drive_c").is_dir() {
                continue;
            }
            for installation in &mut game.installations {
                let auto = prefix_root().join(format!("{}-{}", game.id, installation.slug()));
                if installation
                    .prefix
                    .as_deref()
                    .is_some_and(|prefix| std::path::Path::new(prefix) == auto.as_path())
                    && !auto.join("drive_c").is_dir()
                {
                    installation.prefix = None;
                }
            }
            if let Some(active) = game.active_installation().cloned() {
                let auto = prefix_root().join(format!("{}-{}", game.id, active.slug()));
                if game
                    .prefix
                    .as_deref()
                    .is_some_and(|prefix| std::path::Path::new(prefix) == auto.as_path())
                    && !auto.join("drive_c").is_dir()
                {
                    game.prefix = None;
                }
            }
        }
        let records: Vec<crate::providers::ProviderGame> = self.provider_library.games.clone();
        for record in records {
            let Some(game_id) = record.quark_game_id.clone() else {
                continue;
            };
            let Some(game) = self.get_mut(&game_id) else {
                continue;
            };
            let installed = record.install_state == crate::providers::InstallState::Installed
                && provider_record_installed(&record);
            let installation = Installation {
                id: format!(
                    "{}:{}",
                    match record.key.provider {
                        crate::providers::Provider::Steam => "steam",
                        crate::providers::Provider::Epic => "epic",
                        crate::providers::Provider::Gog => "gog",
                        crate::providers::Provider::Itch => "itch",
                    },
                    record.key.product_id
                ),
                provider: Some(record.key.provider),
                product_id: Some(record.key.product_id.clone()),
                label: record.title.clone(),
                path: record
                    .install_path
                    .as_ref()
                    .map(|path| path.display().to_string()),
                exe: record
                    .install_exe
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default(),
                prefix: None,
                save_path: record
                    .custom_save_paths
                    .first()
                    .map(|path| path.display().to_string()),
                save_sync_ts: None,
                last_synced: record.last_synced,
                installed,
            };
            game.upsert_installation(installation);
            if game.exe.trim().is_empty() && !game.installations.is_empty() {
                let active = game
                    .active_installation()
                    .map(|installation| (installation.exe.clone(), installation.prefix.clone()));
                if let Some((exe, prefix)) = active {
                    game.exe = exe;
                    game.prefix = prefix;
                }
            }
        }
    }

    /// Installation correspondant à une fiche de boutique, si elle existe.
    pub fn installation_for_provider(
        &self,
        game_id: &str,
        key: &crate::providers::ProviderGameKey,
    ) -> Option<&Installation> {
        self.get(game_id)?
            .installations
            .iter()
            .find(|installation| {
                installation.provider == Some(key.provider)
                    && installation.product_id.as_deref() == Some(key.product_id.as_str())
            })
    }

    /// Sélectionne l'édition d'une boutique après adoption ou installation.
    pub fn activate_provider_installation(
        &mut self,
        game_id: &str,
        key: &crate::providers::ProviderGameKey,
    ) -> bool {
        let Some(game) = self.get_mut(game_id) else {
            return false;
        };
        let Some(id) = game
            .installations
            .iter()
            .find(|installation| {
                installation.provider == Some(key.provider)
                    && installation.product_id.as_deref() == Some(key.product_id.as_str())
            })
            .map(|installation| installation.id.clone())
        else {
            return false;
        };
        game.activate_installation(&id)
    }

    pub fn installation_for_provider_mut(
        &mut self,
        game_id: &str,
        key: &crate::providers::ProviderGameKey,
    ) -> Option<&mut Installation> {
        self.get_mut(game_id)?
            .installations
            .iter_mut()
            .find(|installation| {
                installation.provider == Some(key.provider)
                    && installation.product_id.as_deref() == Some(key.product_id.as_str())
            })
    }

    pub fn get(&self, id: &str) -> Option<&Game> {
        self.games.iter().find(|g| g.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Game> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    pub fn remove(&mut self, id: &str) {
        self.games.retain(|g| g.id != id);
    }

    /// Jeux triés comme dans Steam : ordre alphabétique insensible à la casse.
    pub fn sorted_ids(&self) -> Vec<String> {
        self.sorted_ids_by(LibrarySort::Name)
    }

    /// Jeux triés selon la vue choisie. Contrairement à `home_ids`, cet ordre
    /// sert aussi à la liste et à la grille de la bibliothèque.
    pub fn sorted_ids_by(&self, sort: LibrarySort) -> Vec<String> {
        let mut games: Vec<&Game> = self.games.iter().collect();
        match sort {
            LibrarySort::Name => games.sort_by_key(|game| game.name.to_lowercase()),
            LibrarySort::Recent => games.sort_by_key(|game| {
                (
                    std::cmp::Reverse(game.last_played.unwrap_or(0)),
                    std::cmp::Reverse(game.added_at),
                )
            }),
            LibrarySort::Added => games.sort_by_key(|game| std::cmp::Reverse(game.added_at)),
            LibrarySort::Playtime => {
                games.sort_by_key(|game| std::cmp::Reverse(game.playtime_secs))
            }
            LibrarySort::Favorites => games
                .sort_by_key(|game| (std::cmp::Reverse(game.favorite), game.name.to_lowercase())),
        }
        games.into_iter().map(|game| game.id.clone()).collect()
    }

    /// Répartit des identifiants déjà triés en groupes affichables.
    pub fn grouped_ids(&self, ids: &[String], group_by: GroupBy) -> Vec<GameGroup> {
        if group_by == GroupBy::None {
            return vec![GameGroup {
                key: "all".to_string(),
                label: String::new(),
                color: None,
                ids: ids.to_vec(),
                rank: 0,
            }];
        }
        let mut groups: Vec<GameGroup> = Vec::new();
        for id in ids {
            let Some(game) = self.get(id) else {
                continue;
            };
            let (key, label, color, rank) = match group_by {
                GroupBy::None => unreachable!(),
                GroupBy::Status => {
                    let rank = GameStatus::COLUMNS
                        .iter()
                        .position(|status| *status == game.status)
                        .unwrap_or(GameStatus::COLUMNS.len()) as i32;
                    (
                        format!("status-{}", game.status.label()),
                        game.status.column_label().to_string(),
                        (game.status != GameStatus::None).then(|| game.status.color()),
                        rank,
                    )
                }
                GroupBy::Store => {
                    let (label, color, rank) = store_group(game);
                    (format!("store-{label}"), label.to_string(), color, rank)
                }
                GroupBy::Genre => {
                    let label = game
                        .genres
                        .iter()
                        .map(|genre| genre.trim())
                        .find(|genre| !genre.is_empty())
                        .unwrap_or("Sans genre");
                    let rank = if label == "Sans genre" { 1 } else { 0 };
                    (format!("genre-{label}"), label.to_string(), None, rank)
                }
                GroupBy::Year => {
                    let year = game
                        .released
                        .trim()
                        .get(0..4)
                        .and_then(|text| text.parse::<i32>().ok())
                        .filter(|year| (1900..=2100).contains(year));
                    match year {
                        Some(year) => (format!("year-{year}"), year.to_string(), None, -year),
                        None => (
                            "year-unknown".to_string(),
                            "Année inconnue".to_string(),
                            None,
                            i32::MAX,
                        ),
                    }
                }
            };
            if let Some(group) = groups.iter_mut().find(|group| group.key == key) {
                group.ids.push(id.clone());
            } else {
                groups.push(GameGroup {
                    key,
                    label,
                    color,
                    ids: vec![id.clone()],
                    rank,
                });
            }
        }
        groups.sort_by(|a, b| {
            a.rank
                .cmp(&b.rank)
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
        groups
    }

    /// Jeux du carrousel : les dernières sessions, de la plus récente à la
    /// plus ancienne. Un jeu jamais lancé n'y a pas sa place.
    pub fn recent_ids(&self, limit: usize) -> Vec<String> {
        let mut games: Vec<&Game> = self
            .games
            .iter()
            .filter(|game| game.last_played.is_some())
            .collect();
        games.sort_by(|a, b| {
            let (Some(a_time), Some(b_time)) = (a.last_played, b.last_played) else {
                return std::cmp::Ordering::Equal;
            };
            b_time
                .cmp(&a_time)
                .then_with(|| b.playtime_secs.cmp(&a.playtime_secs))
        });
        games
            .into_iter()
            .take(limit)
            .map(|g| g.id.clone())
            .collect()
    }

    /// Tags personnels de la bibliothèque, avec leur nombre de jeux.
    pub fn all_tags(&self) -> Vec<(String, usize)> {
        let mut tags: Vec<(String, usize)> = Vec::new();
        for game in &self.games {
            for tag in &game.tags {
                let tag = tag.trim();
                if tag.is_empty() {
                    continue;
                }
                match tags
                    .iter_mut()
                    .find(|(name, _)| name.eq_ignore_ascii_case(tag))
                {
                    Some((_, count)) => *count += 1,
                    None => tags.push((tag.to_string(), 1)),
                }
            }
        }
        tags.sort_by_key(|a| a.0.to_lowercase());
        tags
    }

    /// Genres Steam pr\u{e9}sents dans la biblioth\u{e8}que, avec leur nombre de jeux.
    pub fn all_genres(&self) -> Vec<(String, usize)> {
        let mut genres: Vec<(String, usize)> = Vec::new();
        for game in &self.games {
            for genre in &game.genres {
                let genre = genre.trim();
                if genre.is_empty() {
                    continue;
                }
                match genres
                    .iter_mut()
                    .find(|(name, _)| name.eq_ignore_ascii_case(genre))
                {
                    Some((_, count)) => *count += 1,
                    None => genres.push((genre.to_string(), 1)),
                }
            }
        }
        genres.sort_by_key(|a| a.0.to_lowercase());
        genres
    }

    /// Vrai si le jeu passe les filtres de genre, de tag et de statut.
    pub fn matches(&self, game: &Game, genre: &str, tag: &str, status: GameStatus) -> bool {
        let genre = genre.trim();
        let tag = tag.trim();
        if status != GameStatus::None && game.status != status {
            return false;
        }
        if !genre.is_empty() && !game.genres.iter().any(|g| g.eq_ignore_ascii_case(genre)) {
            return false;
        }
        if !tag.is_empty() && !game.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            return false;
        }
        true
    }

    /// Toute la bibliothèque, triée selon le choix de la page d'accueil.
    pub fn home_ids(&self, sort: HomeSort) -> Vec<String> {
        let mut games: Vec<&Game> = self.games.iter().collect();
        match sort {
            HomeSort::Recent => games.sort_by_key(|game| {
                (
                    std::cmp::Reverse(game.last_played.unwrap_or(0)),
                    std::cmp::Reverse(game.added_at),
                )
            }),
            HomeSort::Added => games.sort_by_key(|game| std::cmp::Reverse(game.added_at)),
            HomeSort::Playtime => games.sort_by_key(|game| std::cmp::Reverse(game.playtime_secs)),
            HomeSort::Favorites => games.sort_by_key(|game| {
                (
                    std::cmp::Reverse(game.favorite),
                    std::cmp::Reverse(game.last_played.unwrap_or(0)),
                    std::cmp::Reverse(game.added_at),
                )
            }),
        }
        games.into_iter().map(|g| g.id.clone()).collect()
    }

    /// Identifiants des jeux favoris, dans l'ordre de la dernière session.
    pub fn favorite_ids(&self) -> Vec<String> {
        let mut games: Vec<&Game> = self.games.iter().filter(|game| game.favorite).collect();
        games.sort_by(|a, b| {
            b.last_played
                .unwrap_or(0)
                .cmp(&a.last_played.unwrap_or(0))
                .then_with(|| b.added_at.cmp(&a.added_at))
        });
        games.into_iter().map(|g| g.id.clone()).collect()
    }
}

/// Groupe « boutique » d'un jeu : une édition locale, une seule boutique, ou
/// « Plusieurs » quand le même jeu possède des éditions d'origines différentes.
fn store_group(game: &Game) -> (&'static str, Option<(u8, u8, u8)>, i32) {
    let mut sources = HashSet::new();
    for installation in &game.installations {
        sources.insert(installation.source_label());
    }
    let label = match sources.len() {
        0 => "Locale",
        1 => sources.into_iter().next().unwrap_or("Locale"),
        _ => "Plusieurs",
    };
    let color = match label {
        "Steam" => Some((0x1B, 0x6B, 0x93)),
        "Epic Games" => Some((0x8A, 0x8F, 0x98)),
        "GOG" => Some((0x8B, 0x5C, 0xF6)),
        "Plusieurs" => Some((0xB8, 0x8A, 0x3E)),
        _ => Some((0x6A, 0x70, 0x76)),
    };
    let rank = match label {
        "Locale" => 0,
        "Steam" => 1,
        "Epic Games" => 2,
        "GOG" => 3,
        _ => 4,
    };
    (label, color, rank)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str) -> Game {
        Game {
            id: id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn un_prefixe_historique_est_reutilise_pour_une_seconde_installation() {
        // Le dossier `<jeu>` existe déjà : on ne crée pas `<jeu>-epic`, sinon
        // les sauvegardes de l'ancienne installation deviennent invisibles.
        assert!(auto_installation_prefix("jeu", "epic", 2, true).is_none());
        // Une seule installation garde aussi le dossier historique.
        assert!(auto_installation_prefix("jeu", "epic", 1, false).is_none());
        let prefix = auto_installation_prefix("jeu", "epic", 2, false).unwrap();
        assert_eq!(prefix.file_name().unwrap(), "jeu-epic");
    }

    #[test]
    fn le_prefixe_de_l_installation_active_est_utilise_sans_prefixe_de_jeu() {
        let mut g = game("abc");
        g.installations.push(Installation {
            id: "epic:1".to_string(),
            prefix: Some("/tmp/quark-tests/epic".to_string()),
            ..Installation::default()
        });
        g.active_installation = Some("epic:1".to_string());
        assert_eq!(
            g.prefix_path(&Settings::default()),
            PathBuf::from("/tmp/quark-tests/epic")
        );
        // Un préfixe de jeu reste prioritaire sur celui de l'installation.
        g.prefix = Some("/tmp/quark-tests/jeu".to_string());
        assert_eq!(
            g.prefix_path(&Settings::default()),
            PathBuf::from("/tmp/quark-tests/jeu")
        );
    }

    #[test]
    fn le_prefixe_wine_suit_proton_ou_umu() {
        let mut g = game("abc");
        assert_eq!(
            g.wine_prefix_path(&Settings::default()),
            prefix_root().join("abc").join("pfx")
        );
        g.umu = true;
        assert_eq!(
            g.wine_prefix_path(&Settings::default()),
            prefix_root().join("abc")
        );
    }

    #[test]
    fn le_prefixe_par_defaut_est_recopie_une_seule_fois() {
        let mut lib = Library::default();
        lib.settings.default_prefix = Some("/tmp/quark-tests/defaut".to_string());
        lib.games.push(game("a"));
        lib.migrate_defaults();
        assert_eq!(
            lib.get("a").and_then(|game| game.prefix.as_deref()),
            Some("/tmp/quark-tests/defaut")
        );

        // Changer le défaut ne déplace plus le préfixe d'un jeu existant.
        lib.settings.default_prefix = Some("/tmp/quark-tests/nouveau".to_string());
        lib.migrate_defaults();
        assert_eq!(
            lib.get("a").and_then(|game| game.prefix.as_deref()),
            Some("/tmp/quark-tests/defaut")
        );
    }

    #[test]
    fn une_configuration_1_1_4_s_ouvre_sans_perdre_ses_jeux() {
        // Configuration minimale telle qu'écrite par la 1.1.4 : aucun champ
        // de la 1.2 (langue d'interface, onboarding, fond, version lue).
        let raw = r#"{
            "games": [{"id": "ancien", "name": "Ancien jeu"}],
            "settings": {"theme": "amoled", "language": "french"}
        }"#;
        let mut lib: Library = serde_json::from_str(raw).expect("config 1.1.4 lisible");
        assert_eq!(lib.games.len(), 1);
        assert_eq!(lib.settings.ui_language, UiLanguage::French);
        assert!(!lib.settings.onboarding_done);
        assert!(lib.settings.last_seen_version.is_empty());

        // Une bibliothèque existante est considérée comme déjà accueillie :
        // la mise à jour ne lui impose pas le parcours de première installation.
        lib.migrate_defaults();
        assert!(lib.settings.onboarding_done);
    }

    #[test]
    fn une_installation_neuve_garde_le_parcours_de_bienvenue() {
        let lib = Library::default();
        assert!(!lib.settings.onboarding_done);
        assert_eq!(lib.settings.ui_language, UiLanguage::French);
    }

    #[test]
    fn lettre_ignore_les_articles_initiaux() {
        assert_eq!(monogram_letter("The Witcher 3: Wild Hunt"), "W");
        assert_eq!(monogram_letter("A Short Hike"), "S");
        assert_eq!(monogram_letter("An Anno 1800"), "A");
        assert_eq!(monogram_letter("Les Chevaliers de Baphomet"), "C");
        assert_eq!(monogram_letter("l'Abbaye des Morts"), "A");
    }

    #[test]
    fn lettre_sans_article_ou_vide() {
        assert_eq!(monogram_letter("Celeste"), "C");
        assert_eq!(monogram_letter("7 Days to Die"), "7");
        assert_eq!(monogram_letter("Another World"), "A");
        assert_eq!(monogram_letter("   "), "?");
        assert_eq!(monogram_letter("A"), "A");
    }

    #[test]
    fn le_dossier_d_installation_suit_le_reglage_ou_propose_games() {
        let mut settings = Settings::default();
        assert!(settings.install_root().ends_with("Games"));
        settings.default_install_dir = Some("/tmp/quark-tests/jeux".to_string());
        assert_eq!(
            settings.install_root(),
            PathBuf::from("/tmp/quark-tests/jeux")
        );
        settings.default_install_dir = Some("   ".to_string());
        assert!(settings.install_root().ends_with("Games"));
    }

    #[test]
    fn prefix_sans_reglage_est_propre_au_jeu() {
        let settings = Settings {
            default_prefix: None,
            ..Settings::default()
        };
        assert_eq!(
            game("abc").prefix_path(&settings),
            prefix_root().join("abc")
        );
    }

    #[test]
    fn variables_d_un_jeu_absent_se_chargent_vide() {
        // Config d'une version précédente : « env » n'existe pas encore.
        let json = r#"{ "name": "Vieux jeu", "exe": "/tmp/vieux.exe" }"#;
        let game: Game = serde_json::from_str(json).unwrap();
        assert!(game.env.is_empty());
        assert!(game.dll_source.is_none());
        let settings: Settings = serde_json::from_str(r#"{ "language": "english" }"#).unwrap();
        assert!(settings.default_env.is_empty());
    }

    #[test]
    fn un_prefixe_par_defaut_n_est_pas_relu_a_la_volee() {
        let settings = Settings {
            default_prefix: Some("/tmp/quark-tests/prefixes".to_string()),
            ..Settings::default()
        };
        // Le défaut est recopié à l'ajout (ou par la migration) ; un jeu sans
        // préfixe garde son dossier automatique et ne suit pas les changements.
        assert_eq!(
            game("abc").prefix_path(&settings),
            prefix_root().join("abc")
        );
    }

    #[test]
    fn variables_d_environnement_analysees() {
        let var = EnvVar::parse("WINEDLLOVERRIDES=winmm=n,b;steam_api64").unwrap();
        assert_eq!(var.name, "WINEDLLOVERRIDES");
        assert_eq!(var.value, "winmm=n,b;steam_api64");
        // Valeur vide : acceptée, c'est « NOM= » qui compte.
        assert_eq!(EnvVar::parse("DXVK_HUD=").unwrap().value, "");
        // Rien d'exploitable : pas de nom.
        assert!(EnvVar::parse("WINEDLLOVERRIDES").is_none());
        assert!(EnvVar::parse("=valeur").is_none());
        assert!(!EnvVar::new("  ", "x").is_valid());
    }

    #[test]
    fn les_overrides_de_dll_existants_sont_relus() {
        let rows = parse_dll_overrides("winmm=n,b;steam_api64;dxvk=b;winmm=b");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "winmm");
        // Dernière occurrence gagnante, comme dans launch_env.
        assert!(!rows[0].native);
        assert!(rows[0].builtin);
        // Entrée sans « = » : ordre par défaut native puis builtin.
        assert_eq!(rows[1].name, "steam_api64");
        assert!(rows[1].native && rows[1].builtin);
        assert_eq!(rows[2].modes(), "b");
        // Les noms avec extension restent comparables au dossier source.
        assert!(dll_name_eq("steam_api64.dll", "steam_api64"));
        assert!(!dll_name_eq("winmm", "winmmx"));
    }

    #[test]
    fn les_overrides_de_dll_remplacent_la_variable_sans_toucher_aux_autres() {
        let mut env = vec![
            EnvVar::new("DXVK_HUD", "fps"),
            EnvVar::new("WINEDLLOVERRIDES", "winmm=n"),
            EnvVar::new("winedlloverrides", "dxgi=b"),
        ];
        let rows = vec![
            DllOverride {
                name: "steam_api64".to_string(),
                native: true,
                builtin: true,
            },
            DllOverride {
                name: "dxgi".to_string(),
                native: false,
                builtin: true,
            },
        ];
        set_dll_overrides(&mut env, &rows);
        assert_eq!(env.len(), 2);
        assert_eq!(env[0].name, "DXVK_HUD");
        assert_eq!(env[1].name, DLL_OVERRIDES_VAR);
        assert_eq!(env[1].value, "steam_api64=n,b;dxgi=b");
        assert_eq!(dll_overrides_from_env(&env), rows);

        // Liste vide : la variable disparaît, pas les autres.
        set_dll_overrides(&mut env, &[]);
        assert_eq!(env.len(), 1);
        assert_eq!(env[0].name, "DXVK_HUD");
    }

    #[test]
    fn les_anciennes_variables_globales_deviennent_un_defaut_par_jeu() {
        // Config de la version précédente : "env" au niveau des réglages.
        let json = r#"{
            "settings": { "env": [{ "name": "MANGOHUD", "value": "1" }] },
            "games": [
                { "id": "a", "name": "Sans variables" },
                { "id": "b", "name": "Avec", "env": [{ "name": "DXVK_HUD", "value": "fps" }] }
            ]
        }"#;
        let mut lib: Library = serde_json::from_str(json).unwrap();
        assert_eq!(lib.settings.default_env.len(), 1);
        lib.migrate_defaults();
        // Le jeu sans variables reçoit la copie, celui qui en a garde les siennes.
        assert_eq!(lib.get("a").unwrap().env[0].name, "MANGOHUD");
        assert_eq!(lib.get("b").unwrap().env[0].name, "DXVK_HUD");
        // La migration ne s'applique qu'une fois.
        lib.settings
            .default_env
            .push(EnvVar::new("PROTON_LOG", "1"));
        lib.migrate_defaults();
        assert_eq!(lib.get("a").unwrap().env.len(), 1);
    }

    #[test]
    fn les_options_de_lancement_ont_des_valeurs_par_defaut() {
        // Config d'une version précédente : ni `launch` ni `umu`.
        let game: Game =
            serde_json::from_str(r#"{ "name": "Vieux", "exe": "/tmp/v.exe" }"#).unwrap();
        assert!(!game.launch.any());
        assert_eq!(game.launch.gamescope_size(), (1920, 1080));
        assert!(!game.launch.gamescope_hdr);
        assert!(!game.launch.gamescope_vrr);
        assert!(game.launch.wine_sync.is_auto());
        assert!(!game.umu);
        assert!(!game.proton_log);
        // Une configuration 2.8 sans HDR/VRR garde ses valeurs connues.
        let old_launch: LaunchOptions =
            serde_json::from_str(r#"{"gamescope":true,"gamescope_fps":40}"#).unwrap();
        assert!(old_launch.gamescope);
        assert_eq!(old_launch.gamescope_fps, 40);
        assert!(!old_launch.gamescope_hdr);
        assert!(!old_launch.gamescope_vrr);
        assert!(old_launch.wine_sync.is_auto());
        assert!(old_launch.mangohud_options.is_default());
        // Ancienne configuration sans ces clés : les valeurs par défaut s'appliquent.
        let old: Game = serde_json::from_str(r#"{ "name": "V", "steam_launch_id": 42 }"#).unwrap();
        assert_eq!(old.name, "V");
    }

    #[test]
    fn l_onglet_captures_est_ajoute_aux_anciennes_fiches_une_seule_fois() {
        let old: Vec<DetailTab> = DetailTab::ALL
            .into_iter()
            .filter(|tab| *tab != DetailTab::Screenshots)
            .collect();
        let mut library = Library::default();
        library.settings.default_tabs = old.clone();
        let mut game = Game::new("Jeu", "/tmp/jeu");
        game.tabs = old;
        let id = game.id.clone();
        library.games.push(game);
        library.migrate_screenshot_tab();
        assert!(
            library
                .settings
                .default_tabs
                .contains(&DetailTab::Screenshots)
        );
        assert!(
            library
                .get(&id)
                .unwrap()
                .tabs
                .contains(&DetailTab::Screenshots)
        );
        // Le choix de l'utilisateur qui retire l'onglet ensuite est respecté.
        library.games[0]
            .tabs
            .retain(|tab| *tab != DetailTab::Screenshots);
        library.migrate_screenshot_tab();
        assert!(!library.games[0].tabs.contains(&DetailTab::Screenshots));
    }

    #[test]
    fn l_onglet_par_defaut_de_la_fiche_est_stable() {
        assert_eq!(Settings::default().detail_tab, DetailTab::Overview);
        assert!(DetailTab::ALL.contains(&DetailTab::Screenshots));
        for tab in DetailTab::ALL {
            let json = serde_json::to_value(tab).unwrap();
            assert_eq!(json, serde_json::Value::String(tab.id().to_string()));
            assert_eq!(serde_json::from_value::<DetailTab>(json).unwrap(), tab);
        }
        let settings: Settings = serde_json::from_str(r#"{"detail_tab":"media"}"#).unwrap();
        assert_eq!(settings.detail_tab, DetailTab::Media);
    }

    #[test]
    fn gamescope_borne_la_resolution() {
        let opts = LaunchOptions {
            gamescope_width: 0,
            gamescope_height: 99_999,
            ..LaunchOptions::default()
        };
        assert_eq!(opts.gamescope_size(), (320, 4320));
    }

    #[test]
    fn le_journal_est_propre_a_chaque_jeu() {
        let a = session_log("jeu-a");
        let b = session_log("jeu-b");
        assert_ne!(a, b);
        assert_eq!(a.file_name().unwrap(), "session.log");
        assert!(a.starts_with(log_dir("jeu-a")));
    }

    #[test]
    fn l_accueil_trie_par_recence_d_ajout_et_d_heures() {
        let mut lib = Library::default();
        let mut a = game("a");
        a.name = "A".to_string();
        a.added_at = 300;
        a.last_played = Some(10);
        a.playtime_secs = 60;
        let mut b = game("b");
        b.name = "B".to_string();
        b.added_at = 100;
        b.last_played = Some(90);
        b.playtime_secs = 9_000;
        let mut c = game("c");
        c.name = "C".to_string();
        c.added_at = 200;
        lib.games = vec![a, b, c];

        // Carrousel : la session la plus récente d'abord, jamais joué exclu.
        assert_eq!(lib.recent_ids(5), vec!["b".to_string(), "a".to_string()]);

        assert_eq!(lib.home_ids(HomeSort::Added), vec!["a", "c", "b"]);
        assert_eq!(lib.home_ids(HomeSort::Playtime), vec!["b", "a", "c"]);
        // Jamais joué en dernier quand on trie par session.
        assert_eq!(lib.home_ids(HomeSort::Recent), vec!["b", "a", "c"]);
    }

    #[test]
    fn les_favoris_passent_devant_les_autres_jeux() {
        let mut lib = Library::default();
        let mut a = game("a");
        a.name = "Alpha".to_string();
        a.last_played = Some(50);
        let mut b = game("b");
        b.name = "Bravo".to_string();
        b.favorite = true;
        b.last_played = Some(10);
        let mut c = game("c");
        c.name = "Charlie".to_string();
        c.favorite = true;
        c.last_played = Some(90);
        lib.games = vec![a, b, c];

        assert_eq!(
            lib.home_ids(HomeSort::Favorites),
            vec!["c".to_string(), "b".to_string(), "a".to_string()]
        );
        assert_eq!(lib.favorite_ids(), vec!["c".to_string(), "b".to_string()]);
        assert_eq!(
            lib.sorted_ids_by(LibrarySort::Favorites),
            vec!["b".to_string(), "c".to_string(), "a".to_string()]
        );
    }

    #[test]
    fn un_favori_est_persiste_avec_la_fiche() {
        let mut game = game("a");
        assert!(!game.favorite);
        game.favorite = true;
        let json = serde_json::to_string(&game).unwrap();
        let back: Game = serde_json::from_str(&json).unwrap();
        assert!(back.favorite);
    }

    #[test]
    fn une_session_est_archivee_dans_l_historique() {
        let mut game = game("a");
        game.status = GameStatus::Backlog;
        game.record_session(1_000, 600);
        assert_eq!(game.playtime_secs, 600);
        assert_eq!(game.last_played, Some(1_600));
        assert_eq!(game.sessions.len(), 1);
        assert_eq!(game.sessions[0].secs, 600);
        // Le statut reste « à jouer » après une session : il n'est plus
        // modifié automatiquement par le simple lancement du jeu.
        assert_eq!(game.status, GameStatus::Backlog);
        // Une durée nulle ne crée jamais une session vide.
        game.record_session(2_000, 0);
        assert_eq!(game.sessions[1].secs, 1);
    }

    #[test]
    fn un_point_de_controle_n_est_pas_compte_deux_fois() {
        let mut game = game("a");
        // Points de contrôle pendant la partie, puis inscription finale.
        game.record_session(5_000, 60);
        game.record_session(5_000, 120);
        assert_eq!(game.sessions.len(), 1);
        assert_eq!(game.playtime_secs, 120);
        game.record_session(5_000, 150);
        assert_eq!(game.sessions.len(), 1);
        assert_eq!(game.sessions[0].secs, 150);
        assert_eq!(game.playtime_secs, 150);
        assert_eq!(game.last_played, Some(5_150));
        // Une autre session s'ajoute normalement.
        game.record_session(9_000, 30);
        assert_eq!(game.sessions.len(), 2);
        assert_eq!(game.playtime_secs, 180);
    }

    #[test]
    fn le_volume_des_bandes_annonces_est_memorise() {
        let settings = Settings {
            media_volume: 0.42,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let reloaded: Settings = serde_json::from_str(&json).unwrap();
        assert!((reloaded.media_volume - 0.42).abs() < 1e-6);
    }

    #[test]
    fn mes_jeux_s_ouvre_en_liste_par_defaut() {
        // La liste compacte est l'affichage par défaut des nouvelles installations.
        assert!(Settings::default().my_games_list);
    }

    #[test]
    fn une_configuration_ps2_se_charge_sans_perdre_les_jeux() {
        // Une ancienne configuration peut encore contenir les champs PS2 retirés :
        // serde les ignore, sans empêcher le chargement du reste de la bibliothèque.
        let raw = r#"{
            "games": [{"name": "Ancien jeu PS2", "exe": "/jeux/ancien.iso",
                       "ps2": {"serial": "SLUS-20062", "ra_game_id": 238}}],
            "settings": {"pcsx2_path": "/usr/bin/pcsx2", "ra_username": "joueur",
                         "ra_api_key": "cle"}
        }"#;
        let lib: Library = serde_json::from_str(raw).expect("configuration héritée lisible");
        assert_eq!(lib.games.len(), 1);
        assert_eq!(lib.games[0].name, "Ancien jeu PS2");
        assert_eq!(lib.games[0].exe, "/jeux/ancien.iso");
    }

    #[test]
    fn les_filtres_de_genre_de_tag_et_de_statut_se_combinent() {
        let mut lib = Library::default();
        let mut game = game("a");
        game.genres = vec!["RPG".to_string()];
        game.tags = vec!["coop".to_string()];
        game.status = GameStatus::Playing;
        lib.games = vec![game];
        let rpg = lib.games[0].clone();
        assert!(lib.matches(&rpg, "", "", GameStatus::None));
        assert!(lib.matches(&rpg, "rpg", "coop", GameStatus::Playing));
        assert!(!lib.matches(&rpg, "Survie", "", GameStatus::None));
        assert!(!lib.matches(&rpg, "", "sol", GameStatus::None));
        assert!(!lib.matches(&rpg, "", "", GameStatus::Finished));
    }

    #[test]
    fn les_tags_et_genres_sont_repertories_avec_leur_nombre() {
        let mut lib = Library::default();
        let mut a = game("a");
        a.tags = vec!["coop".to_string(), "Détente".to_string()];
        a.genres = vec!["RPG".to_string()];
        let mut b = game("b");
        b.tags = vec!["COOP".to_string()];
        b.genres = vec!["RPG".to_string()];
        lib.games = vec![a, b];
        let tags = lib.all_tags();
        // La casse ne crée pas deux catégories.
        assert_eq!(
            tags.iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("coop"))
                .unwrap()
                .1,
            2
        );
        assert_eq!(lib.all_genres()[0], ("RPG".to_string(), 2));
    }

    #[test]
    fn un_executable_absent_est_reconnu() {
        let mut game = game("a");
        game.exe = "/tmp/quark-fichier-qui-nexiste-pas/game.exe".to_string();
        assert!(game.exe_missing());
        // Un nom de commande n'est pas un chemin : il part au PATH.
        game.exe = "steam".to_string();
        assert!(!game.exe_missing());
        game.exe = String::new();
        assert!(game.exe_missing());
    }

    #[test]
    fn prefix_du_jeu_ecrase_le_prefixe_par_defaut() {
        let settings = Settings {
            default_prefix: Some("/tmp/quark-tests/defaut".to_string()),
            ..Settings::default()
        };
        let mut g = game("abc");
        g.prefix = Some("/tmp/quark-tests/mon-jeu".to_string());
        assert_eq!(
            g.prefix_path(&settings),
            PathBuf::from("/tmp/quark-tests/mon-jeu")
        );
    }

    #[test]
    fn bibliotheque_existante_preserve_les_jeux_et_ajoute_les_comptes_boutiques() {
        let old = r#"{
            "games": [{ "id": "quark-game", "name": "Celeste", "playtime_secs": 3600 }],
            "settings": { "language": "english", "country": "US" }
        }"#;
        let mut library: Library = serde_json::from_str(old).unwrap();
        assert_eq!(library.games[0].id, "quark-game");
        assert_eq!(library.games[0].playtime_secs, 3600);
        assert_eq!(library.settings.language, "english");
        assert!(library.provider_library.games.is_empty());

        library
            .provider_library
            .games
            .push(crate::providers::ProviderGame {
                key: crate::providers::ProviderGameKey {
                    provider: crate::providers::Provider::Epic,
                    product_id: "celeste-epic-id".to_string(),
                },
                title: "Celeste".to_string(),
                owned: true,
                install_path: Some(PathBuf::from("/games/Celeste")),
                install_root: None,
                custom_save_paths: Vec::new(),
                install_language: None,
                install_dlcs: Vec::new(),
                cover_url: None,
                install_exe: None,
                install_state: crate::providers::InstallState::Installed,
                quark_game_id: Some("quark-game".to_string()),
                capabilities: crate::providers::GameCapabilities {
                    achievements: crate::providers::CapabilityState::Supported,
                    cloud_saves: crate::providers::CapabilityState::RequiresSetup(
                        "choose a save directory".to_string(),
                    ),
                },
                last_synced: Some(1_793_110_500),
            });

        let encoded = serde_json::to_string(&library).unwrap();
        let restored: Library = serde_json::from_str(&encoded).unwrap();
        assert_eq!(restored.games[0].id, "quark-game");
        assert_eq!(restored.games[0].playtime_secs, 3600);
        let provider_game = &restored.provider_library.games[0];
        assert_eq!(provider_game.key.provider, crate::providers::Provider::Epic);
        assert_eq!(provider_game.key.product_id, "celeste-epic-id");
        assert_eq!(
            provider_game.install_state,
            crate::providers::InstallState::Installed
        );
        assert_eq!(
            provider_game.capabilities.achievements,
            crate::providers::CapabilityState::Supported
        );
        assert_eq!(
            provider_game.capabilities.cloud_saves,
            crate::providers::CapabilityState::RequiresSetup("choose a save directory".to_string())
        );
    }
    #[test]
    fn migration_cree_une_installation_locale_puis_une_edition_de_boutique() {
        let mut lib = Library::default();
        let mut game = Game::new("Celeste", "/tmp/Celeste/Celeste.exe");
        game.id = "quark-game".to_string();
        lib.games.push(game);
        lib.provider_library
            .games
            .push(crate::providers::ProviderGame {
                key: crate::providers::ProviderGameKey {
                    provider: crate::providers::Provider::Epic,
                    product_id: "celeste-epic".to_string(),
                },
                title: "Celeste".to_string(),
                owned: true,
                install_path: Some(PathBuf::from("/tmp/Celeste")),
                install_root: Some(PathBuf::from("/tmp")),
                custom_save_paths: Vec::new(),
                install_language: None,
                install_dlcs: Vec::new(),
                cover_url: None,
                install_exe: Some(PathBuf::from("/tmp/Celeste/Celeste.exe")),
                install_state: crate::providers::InstallState::Installed,
                quark_game_id: Some("quark-game".to_string()),
                capabilities: Default::default(),
                last_synced: None,
            });
        lib.migrate_installations();
        let game = lib.get("quark-game").unwrap();
        assert_eq!(game.installations.len(), 2);
        assert!(game.installations.iter().any(|installation| {
            installation.provider == Some(crate::providers::Provider::Epic)
                && installation.product_id.as_deref() == Some("celeste-epic")
        }));
        // Les données locales de l'édition (préfixe, horodatage GOG, dossier de
        // sauvegarde) ne doivent pas être écrasées par la fiche de boutique.
        if let Some(installation) = lib
            .get_mut("quark-game")
            .unwrap()
            .installations
            .iter_mut()
            .find(|installation| installation.provider.is_some())
        {
            installation.prefix = Some("/tmp/prefix-epic".to_string());
            installation.save_path = Some("/tmp/saves-epic".to_string());
            installation.save_sync_ts = Some(42);
        }
        // La migration est idempotente : sauvegarder deux fois ne duplique pas
        // les éditions et conserve les valeurs locales.
        lib.migrate_installations();
        let game = lib.get("quark-game").unwrap();
        assert_eq!(game.installations.len(), 2);
        let provider = game
            .installations
            .iter()
            .find(|installation| installation.provider.is_some())
            .unwrap();
        assert_eq!(provider.prefix.as_deref(), Some("/tmp/prefix-epic"));
        assert_eq!(provider.save_path.as_deref(), Some("/tmp/saves-epic"));
        assert_eq!(provider.save_sync_ts, Some(42));
    }

    #[test]
    fn une_bibliotheque_illisible_ne_peut_pas_etre_sauvegardee() {
        let mut library = Library {
            load_error: Some("config.json illisible".to_string()),
            ..Library::default()
        };
        assert!(library.save().is_err());
    }

    #[test]
    fn les_nouveaux_reglages_sont_compatibles_avec_les_anciennes_configurations() {
        let missing: Library = serde_json::from_str(r#"{"settings":{}}"#).unwrap();
        assert_eq!(missing.settings.start_page, StartPage::Home);
        assert_eq!(missing.settings.group_by, GroupBy::Status);
        assert_eq!(missing.settings.library_sort, LibrarySort::Name);

        // Une valeur inconnue écrite à la main ne doit pas rendre toute la
        // bibliothèque illisible : chaque nouveau réglage retombe sur son défaut.
        let unknown: Library = serde_json::from_str(
            r#"{"settings":{"start_page":"demain","group_by":"univers","library_sort":"prix"}}"#,
        )
        .unwrap();
        assert_eq!(unknown.settings.start_page, StartPage::Home);
        assert_eq!(unknown.settings.group_by, GroupBy::Status);
        assert_eq!(unknown.settings.library_sort, LibrarySort::Name);
    }

    #[test]
    fn le_regroupement_suit_l_ordre_des_statuts_et_les_annees_recentes() {
        let mut lib = Library::default();
        let mut a = game("a");
        a.name = "A".to_string();
        a.status = GameStatus::Playing;
        a.genres = vec!["RPG".to_string()];
        a.released = "2024-05-01".to_string();
        a.playtime_secs = 300;
        let mut b = game("b");
        b.name = "B".to_string();
        b.status = GameStatus::Finished;
        b.released = String::new();
        let mut c = game("c");
        c.name = "C".to_string();
        c.status = GameStatus::Playing;
        c.genres = vec!["Action".to_string()];
        c.released = "2020-01-01".to_string();
        c.playtime_secs = 900;
        let mut d = game("d");
        d.name = "D".to_string();
        d.genres = vec!["RPG".to_string()];
        d.released = "2024-02-02".to_string();
        lib.games = vec![a, b, c, d];
        let ids = lib.sorted_ids();

        let by_status = lib.grouped_ids(&ids, GroupBy::Status);
        let labels: Vec<&str> = by_status.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(labels, ["En cours", "Terminé", "Sans statut"]);
        assert_eq!(by_status[0].ids, ["a", "c"]);
        assert_eq!(by_status[2].ids, ["d"]);

        let by_genre = lib.grouped_ids(&ids, GroupBy::Genre);
        let labels: Vec<&str> = by_genre.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(labels, ["Action", "RPG", "Sans genre"]);
        assert_eq!(by_genre[1].ids, ["a", "d"]);

        let by_year = lib.grouped_ids(&ids, GroupBy::Year);
        let labels: Vec<&str> = by_year.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(labels, ["2024", "2020", "Année inconnue"]);

        let none = lib.grouped_ids(&ids, GroupBy::None);
        assert_eq!(none.len(), 1);
        assert!(none[0].label.is_empty());
        assert_eq!(none[0].ids, ids);

        assert_eq!(
            lib.sorted_ids_by(LibrarySort::Playtime),
            ["c", "a", "b", "d"]
        );
    }

    #[test]
    fn la_recherche_de_la_bibliotheque_ignore_les_accents_sans_melanger_les_champs() {
        let mut game = game("a");
        game.name = "Paramètres avancés".to_string();
        game.developer = "Éditeur indépendant".to_string();
        game.tags = vec!["Détente".to_string()];
        assert!(game.matches_query("parametres"));
        assert!(game.matches_query("PARAMÈTRES"));
        assert!(game.matches_query("editeur"));
        assert!(game.matches_query("detente"));

        // « witcher » ne doit pas se disperser entre le titre et les autres
        // champs : c'est le même piège que dans la palette.
        game.name = "Hollow Knight".to_string();
        game.developer = "Team Cherry".to_string();
        game.tags.clear();
        assert!(!game.matches_query("witcher"));
        assert!(game.matches_query(""));
    }

    #[test]
    fn une_installation_steam_lance_le_jeu_par_son_appid() {
        let mut steam_game = game("steam");
        steam_game.installations.push(Installation {
            id: "steam:620".to_string(),
            provider: Some(crate::providers::Provider::Steam),
            product_id: Some("620".to_string()),
            ..Installation::default()
        });
        steam_game.active_installation = Some("steam:620".to_string());
        steam_game.exe.clear();
        assert!(steam_game.launches_via_steam());
        assert_eq!(steam_game.steam_launch_app_id(), Some(620));
        assert!(!steam_game.exe_missing());

        // Un simple appid de fiche ne suffit pas à confier le jeu à Steam.
        let mut local_game = game("local");
        local_game.steam_app_id = Some(620);
        assert!(!local_game.launches_via_steam());
    }

    #[test]
    fn le_regroupement_par_boutique_distingue_locale_steam_et_plusieurs() {
        let mut lib = Library::default();
        let local = game("local");
        let mut steam = game("steam");
        steam.installations.push(Installation {
            provider: Some(crate::providers::Provider::Steam),
            ..Installation::default()
        });
        let mut mixed = game("mixed");
        mixed.installations.push(Installation {
            provider: Some(crate::providers::Provider::Steam),
            ..Installation::default()
        });
        mixed.installations.push(Installation {
            provider: Some(crate::providers::Provider::Gog),
            ..Installation::default()
        });
        lib.games = vec![local, steam, mixed];
        let ids = lib.sorted_ids();
        let groups = lib.grouped_ids(&ids, GroupBy::Store);
        let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
        assert_eq!(labels, ["Locale", "Steam", "Plusieurs"]);
        assert_eq!(groups[1].ids, ["steam"]);
        assert_eq!(groups[2].ids, ["mixed"]);
    }
    #[test]
    fn aucune_extension_n_est_activee_par_defaut() {
        assert!(Settings::default().extension_sources.is_empty());
        let mut lib: Library =
            serde_json::from_str(r#"{"settings":{}}"#).expect("configuration héritée lisible");
        lib.migrate_defaults();
        assert!(lib.settings.extension_sources.is_empty());
    }

    #[test]
    fn l_ancienne_extension_par_defaut_est_retiree_une_seule_fois() {
        const LEGACY: &str = "https://raw.githubusercontent.com/Matheotaku4/Quark-sites-extension/main/quark-sites.json";
        let mut lib: Library = serde_json::from_str(&format!(
            r#"{{"settings":{{"extension_sources":["{LEGACY}","https://example.com/keep.json"]}}}}"#
        ))
        .expect("configuration héritée lisible");
        lib.migrate_defaults();
        assert_eq!(
            lib.settings.extension_sources,
            vec!["https://example.com/keep.json"]
        );
        assert!(lib.settings.extension_defaults_cleared);
        lib.settings.extension_sources.push(LEGACY.to_string());
        lib.migrate_defaults();
        assert_eq!(lib.settings.extension_sources.len(), 2);
    }

    #[test]
    fn changer_un_defaut_ne_modifie_pas_un_jeu_existant() {
        let mut settings = Settings {
            default_args: "-novid".to_string(),
            ..Settings::default()
        };
        let mut game = Game::new("Test", "/bin/true");
        game.args = settings.default_args.clone();
        game.refresh_inherited(&settings);
        settings.default_args = "-dx11".to_string();
        assert_eq!(game.effective(&settings).args, "-novid");
    }

    #[test]
    fn un_jeu_garde_les_defauts_copies_a_l_ajout() {
        let mut settings = Settings {
            default_args: "--plein-ecran".to_string(),
            default_umu: true,
            ..Settings::default()
        };
        settings.default_launch.gamemode = true;
        let mut game = Game::new("Hérité", "/tmp/herite");
        game.args = settings.default_args.clone();
        game.umu = settings.default_umu;
        game.launch = settings.default_launch.clone();
        game.refresh_inherited(&settings);
        assert!(game.inherits("args"));
        assert!(game.inherits("umu"));
        assert!(game.inherits("launch.gamemode"));

        settings.default_args = "--sans-bordure".to_string();
        settings.default_umu = false;
        settings.default_launch.gamemode = false;
        let effective = game.effective(&settings);
        assert_eq!(effective.args, "--plein-ecran");
        assert!(effective.umu);
        assert!(effective.launch.gamemode);
        // Le badge « défaut » suit l'égalité avec le défaut courant, sans
        // réappliquer quoi que ce soit au lancement.
        game.refresh_inherited(&settings);
        assert!(!game.inherits("args"));
    }

    #[test]
    fn matches_defaults_suit_les_valeurs_actuelles() {
        let mut settings = Settings {
            default_args: "--defaut".to_string(),
            ..Settings::default()
        };
        let mut game = Game::new("Test", "/tmp/test");
        game.args = settings.default_args.clone();
        assert!(
            game.matches_defaults(&settings)
                .contains(&"args".to_string())
        );

        settings.default_args = "--autre".to_string();
        assert_eq!(game.effective(&settings).args, "--defaut");
        assert!(
            !game
                .matches_defaults(&settings)
                .contains(&"args".to_string())
        );
    }

    #[test]
    fn un_jeu_personnalise_ne_suit_pas_le_defaut_global() {
        let mut settings = Settings {
            default_args: "--defaut".to_string(),
            ..Settings::default()
        };
        let game = Game {
            args: "--mon-argument".to_string(),
            inherited: Vec::new(),
            ..Game::new("Perso", "/tmp/perso")
        };
        settings.default_args = "--autre".to_string();
        assert_eq!(game.effective(&settings).args, "--mon-argument");
    }

    #[test]
    fn les_valeurs_egales_au_defaut_deviennent_heritees() {
        let settings = Settings {
            default_proton_log: true,
            default_anticheat: AnticheatMode::BattlEye,
            ..Settings::default()
        };
        let mut game = Game::new("Ancien", "/tmp/ancien");
        game.proton_log = true;
        game.anticheat = AnticheatMode::BattlEye;
        game.umu = true;
        game.refresh_inherited(&settings);
        assert!(game.inherits("proton_log"));
        assert!(game.inherits("anticheat"));
        assert!(!game.inherits("umu"));
    }

    #[test]
    fn un_jeu_garde_sa_copie_des_variables_globales() {
        let mut settings = Settings {
            default_env: vec![EnvVar::new("GLOBAL", "1")],
            ..Settings::default()
        };
        let mut game = Game::new("Env", "/tmp/env");
        game.env = settings.default_env.clone();
        game.refresh_inherited(&settings);
        assert!(game.inherits("env"));
        settings.default_env = vec![EnvVar::new("GLOBAL", "2")];
        assert_eq!(
            game.effective(&settings).env,
            vec![EnvVar::new("GLOBAL", "1")]
        );

        game.env = vec![EnvVar::new("PERSO", "1")];
        game.refresh_inherited_touched(&settings, &["env".to_string()]);
        assert!(!game.inherits("env"));
        assert_eq!(game.effective(&settings).env.len(), 1);
    }

    #[test]
    fn une_valeur_heritee_perimee_reste_heritee_hors_modification() {
        let mut settings = Settings {
            default_args: "--avant".to_string(),
            ..Settings::default()
        };
        let mut game = Game::new("Hérité", "/tmp/herite");
        game.args = settings.default_args.clone();
        game.refresh_inherited(&settings);
        settings.default_args = "--apres".to_string();
        game.refresh_inherited_touched(&settings, &[]);
        assert!(game.inherits("args"));
        // La copie stockée reste celle de l'ajout : le défaut a changé après.
        assert_eq!(game.effective(&settings).args, "--avant");
    }

    #[test]
    fn modifier_une_valeur_heritee_la_personnalise() {
        let settings = Settings {
            default_args: "--defaut".to_string(),
            ..Settings::default()
        };
        let mut game = Game::new("Hérité", "/tmp/herite");
        game.args = settings.default_args.clone();
        game.refresh_inherited(&settings);
        game.args = "--perso".to_string();
        game.refresh_inherited_touched(&settings, &["args".to_string()]);
        assert!(!game.inherits("args"));
        assert_eq!(game.effective(&settings).args, "--perso");
        game.args = settings.default_args.clone();
        game.refresh_inherited_touched(&settings, &["args".to_string()]);
        assert!(game.inherits("args"));
    }

    #[test]
    fn une_liste_avec_doublon_n_est_pas_egale_a_une_liste_differente() {
        let mut settings = Settings {
            default_env: vec![EnvVar::new("A", "1"), EnvVar::new("A", "1")],
            ..Settings::default()
        };
        let mut game = Game::new("Doublon", "/tmp/doublon");
        game.env = vec![EnvVar::new("A", "1"), EnvVar::new("B", "2")];
        game.refresh_inherited(&settings);
        assert!(!game.inherits("env"));
        settings.default_env = vec![EnvVar::new("A", "1"), EnvVar::new("A", "1")];
        game.env = settings.default_env.clone();
        game.refresh_inherited(&settings);
        assert!(game.inherits("env"));
    }

    #[test]
    fn ajuster_un_champ_non_modifie_le_rattache_au_defaut() {
        let settings = Settings {
            default_args: "--defaut".to_string(),
            ..Settings::default()
        };
        let mut game = Game::new("Rattache", "/tmp/rattache");
        game.args = settings.default_args.clone();
        assert!(!game.inherits("args"));
        game.refresh_inherited_touched(&settings, &[]);
        assert!(game.inherits("args"));
    }

    #[test]
    fn une_installation_de_boutique_absente_du_disque_est_desinstallee() {
        use crate::providers::model::{InstallState, Provider, ProviderGame, ProviderGameKey};
        let mut lib = Library::default();
        let game = Game::new("Test", String::new());
        let id = game.id.clone();
        lib.games.push(game);
        lib.provider_library.games.push(ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Gog,
                product_id: "1".into(),
            },
            title: "Test".into(),
            owned: true,
            install_path: Some(std::path::PathBuf::from("/nonexistent/quark-test-gog")),
            install_root: Some(std::path::PathBuf::from("/nonexistent")),
            custom_save_paths: vec![],
            install_language: None,
            install_dlcs: Vec::new(),
            install_state: InstallState::Installed,
            cover_url: None,
            install_exe: None,
            quark_game_id: Some(id.clone()),
            capabilities: Default::default(),
            last_synced: None,
        });
        lib.migrate_installations();
        let installation = lib
            .get(&id)
            .unwrap()
            .installations
            .iter()
            .find(|installation| installation.provider.is_some())
            .expect("installation de boutique");
        assert!(!installation.installed);
    }

    #[test]
    fn les_champs_de_2_3_0_ont_des_defauts() {
        let lib: Library = serde_json::from_str(r#"{"games":[]}"#).unwrap();
        assert!(lib.settings.rawg_api_key.is_empty());
        assert!(lib.settings.launch_profiles.is_empty());
    }

    #[test]
    fn le_reglage_proton_auto_update_est_actif_par_defaut() {
        let lib: Library =
            serde_json::from_str(r#"{"games":[],"settings":{"auto_update":true}}"#).unwrap();
        assert!(lib.settings.proton_auto_update);
        let mut lib = lib;
        lib.settings.proton_auto_update = false;
        let json = serde_json::to_string(&lib).unwrap();
        let back: Library = serde_json::from_str(&json).unwrap();
        assert!(!back.settings.proton_auto_update);
    }

    #[test]
    fn les_secrets_ne_sont_pas_serialises_dans_config_json() {
        let mut lib = Library::default();
        lib.settings.sgdb_api_key = "sgdb-secret".to_string();
        lib.settings.rawg_api_key = "rawg-secret".to_string();
        lib.settings.igdb_client_secret = "igdb-secret".to_string();
        lib.settings.nexus_api_key = "nexus-secret".to_string();
        let json = serde_json::to_string(&lib).unwrap();
        for secret in ["sgdb-secret", "rawg-secret", "igdb-secret", "nexus-secret"] {
            assert!(!json.contains(secret), "{secret}");
        }
        for key in [
            "sgdb_api_key",
            "rawg_api_key",
            "igdb_client_secret",
            "nexus_api_key",
        ] {
            assert!(!json.contains(key), "{key}");
        }
    }

    #[test]
    fn un_profil_de_lancement_se_serialise_et_se_relit() {
        let profile = LaunchProfile {
            name: "FSR 1080p".to_string(),
            ..Default::default()
        };
        let json = serde_json::to_string(&profile).unwrap();
        let back: LaunchProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "FSR 1080p");
        assert!(!back.umu);
    }

    #[test]
    fn un_jeu_sans_rawg_id_se_charge() {
        let game: Game = serde_json::from_str(r#"{"name":"x","exe":"/tmp/x"}"#).unwrap();
        assert_eq!(game.rawg_id, None);
    }

    #[test]
    fn appliquer_un_profil_ne_touche_pas_au_prefixe_ni_a_l_exe() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.prefix = Some("/tmp/prefixe".to_string());
        let profile = LaunchProfile {
            args: "-novid".to_string(),
            umu: true,
            launch: LaunchOptions {
                gamemode: true,
                ..Default::default()
            },
            ..Default::default()
        };
        profile.apply(&mut game);
        assert_eq!(game.args, "-novid");
        assert!(game.umu);
        assert!(game.launch.gamemode);
        assert_eq!(game.exe, "/tmp/jeu.exe");
        assert_eq!(game.prefix.as_deref(), Some("/tmp/prefixe"));
    }

    #[test]
    fn appliquer_un_profil_retire_les_cles_heritees_concernees() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.inherited = vec![
            "args".to_string(),
            "launch.gamemode".to_string(),
            "prefix".to_string(),
        ];
        let profile = LaunchProfile {
            args: "-dx11".to_string(),
            launch: LaunchOptions {
                gamemode: true,
                ..Default::default()
            },
            ..Default::default()
        };
        profile.apply(&mut game);
        assert!(!game.inherited.contains(&"args".to_string()));
        assert!(!game.inherited.contains(&"launch.gamemode".to_string()));
        assert!(game.inherited.contains(&"prefix".to_string()));
    }

    #[test]
    fn un_profil_duplique_est_refuse() {
        let mut settings = Settings::default();
        settings
            .upsert_profile(LaunchProfile {
                name: "Strict".to_string(),
                ..Default::default()
            })
            .unwrap();
        let error = settings
            .upsert_profile(LaunchProfile {
                name: "strict".to_string(),
                ..Default::default()
            })
            .unwrap_err();
        assert!(error.contains("existe déjà"));
    }

    #[test]
    fn les_jeux_recents_sont_tries_et_limites() {
        let mut lib = Library::default();
        for (index, played) in [10, 30, 20].iter().enumerate() {
            let mut game = Game::new(format!("Jeu {index}"), "/bin/true");
            game.last_played = Some(*played);
            lib.games.push(game);
        }
        let recent = lib.recent_games(2);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].last_played, Some(30));
        assert_eq!(recent[1].last_played, Some(20));
    }

    #[test]
    fn un_ancien_jeu_recoit_tous_les_onglets() {
        let raw = r#"{"id":"ancien","name":"Ancien jeu"}"#;
        let game: Game = serde_json::from_str(raw).expect("jeu sans onglets lisible");
        assert_eq!(game.tabs, all_detail_tabs());
        assert!(game.tabs.contains(&DetailTab::Mods));
    }

    #[test]
    fn les_onglets_suivent_les_valeurs_par_defaut() {
        let settings = Settings {
            default_tabs: vec![DetailTab::Overview, DetailTab::Mods],
            ..Settings::default()
        };
        let mut game = Game::new("Jeu", "/bin/true");
        game.tabs = settings.default_tabs.clone();
        game.refresh_inherited(&settings);
        assert!(game.inherits("tabs"));

        game.tabs.push(DetailTab::Log);
        game.refresh_inherited_touched(&settings, &["tabs".to_string()]);
        assert!(!game.inherits("tabs"));
    }
    #[test]
    fn l_import_steam_automatique_est_actif_par_defaut_et_desactivable() {
        let missing: Library = serde_json::from_str(r#"{"settings":{}}"#).unwrap();
        assert!(missing.settings.steam_auto_import);
        assert!(missing.settings.steam_auto_import_ignored.is_empty());

        let off: Library =
            serde_json::from_str(r#"{"settings":{"steam_auto_import":false}}"#).unwrap();
        assert!(!off.settings.steam_auto_import);

        let ignored: Library =
            serde_json::from_str(r#"{"settings":{"steam_auto_import_ignored":[10,20]}}"#).unwrap();
        assert_eq!(ignored.settings.steam_auto_import_ignored, vec![10, 20]);
    }

    #[test]
    fn vider_une_cle_api_la_retire_des_identifiants() {
        let mut credentials = crate::providers::credentials::Credentials {
            sgdb_api_key: Some("sgdb-secret".to_string()),
            rawg_api_key: Some("rawg-secret".to_string()),
            igdb_client_secret: Some("igdb-secret".to_string()),
            nexus_api_key: Some("nexus-secret".to_string()),
            ..Default::default()
        };
        // Seule la clé SGDB est renseignée : les trois autres sont retirées.
        let mut settings = Settings {
            sgdb_api_key: "nouvelle-cle".to_string(),
            ..Default::default()
        };
        assert!(sync_credentials(&mut credentials, &settings));
        assert_eq!(credentials.sgdb_api_key.as_deref(), Some("nouvelle-cle"));
        assert_eq!(credentials.rawg_api_key, None);
        assert_eq!(credentials.igdb_client_secret, None);
        assert_eq!(credentials.nexus_api_key, None);
        // Rien ne change au second passage.
        assert!(!sync_credentials(&mut credentials, &settings));
        // Vider la dernière clé la retire à son tour.
        settings.sgdb_api_key.clear();
        assert!(sync_credentials(&mut credentials, &settings));
        assert_eq!(credentials.sgdb_api_key, None);
    }

    #[test]
    fn un_ancien_dossier_de_sauvegarde_devient_le_dossier_central() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"save_backup_dir":"/tmp/quark-saves"}"#).unwrap();
        settings.migrate_save_root();
        assert_eq!(settings.save_root.as_deref(), Some("/tmp/quark-saves"));
    }

    #[test]
    fn les_anciens_noms_de_theme_restent_lisibles() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"catppuccin_mocha"}"#).unwrap();
        assert_eq!(settings.theme, "catppuccin_mocha");
    }

    #[test]
    fn un_theme_extension_reste_lisible() {
        let settings: Settings =
            serde_json::from_str(r#"{"theme":"ext:themes.test:midnight"}"#).unwrap();
        assert_eq!(settings.theme, "ext:themes.test:midnight");
    }

    #[test]
    fn l_echelle_du_logo_est_bornee() {
        assert_eq!(clamp_logo_scale(10), 50);
        assert_eq!(clamp_logo_scale(100), 100);
        assert_eq!(clamp_logo_scale(250), 200);
    }

    #[test]
    fn un_jeu_sans_echelle_de_logo_charge_100() {
        let game: Game = serde_json::from_str(r#"{"name":"Test","exe":"/bin/true"}"#).unwrap();
        assert_eq!(game.logo_scale, 100);
    }
}
