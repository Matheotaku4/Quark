//! Réglages globaux, synchronisation Wine, MangoHud et profils de lancement.

use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

use super::game::Game;
use super::paths::{expand_tilde, home_dir, new_id};
use super::theme::{CustomTheme, MAX_CUSTOM_THEMES};
use super::types::{
    AnticheatMode, BackupFrequency, BackupScope, DeckMode, DetailTab, EnvVar, GameActionPlacement,
    GameStatus, GroupBy, HomeSort, LibrarySort, ProtonMode, StartPage, UiLanguage, ViewMode,
    all_detail_tabs, default_auto_backup_keep, default_snapshot_keep,
    default_snapshot_max_age_days, default_theme, default_true, deserialize_group_by,
    deserialize_library_sort, deserialize_start_page, deserialize_theme_id,
};

/// Lit la liste des thèmes personnalisés sans jamais rendre toute la
/// configuration illisible : une entrée invalide, en double ou au-delà de la
/// limite est ignorée. La lecture s'arrête au plafond sans garder les
/// entrées suivantes en mémoire.
fn deserialize_custom_themes<'de, D>(deserializer: D) -> Result<Vec<CustomTheme>, D::Error>
where
    D: Deserializer<'de>,
{
    use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
    use std::fmt;

    fn keep(themes: &mut Vec<CustomTheme>, value: serde_json::Value) {
        if themes.len() >= MAX_CUSTOM_THEMES {
            return;
        }
        let Ok(theme) = serde_json::from_value::<CustomTheme>(value) else {
            return;
        };
        let Ok(theme) = theme.sanitized() else {
            return;
        };
        if themes.iter().any(|existing| existing.id == theme.id) {
            return;
        }
        themes.push(theme);
    }

    struct ThemesVisitor;

    impl<'de> Visitor<'de> for ThemesVisitor {
        type Value = Vec<CustomTheme>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("une liste de thèmes personnalisés")
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: SeqAccess<'de>,
        {
            let mut themes: Vec<CustomTheme> = Vec::new();
            loop {
                if themes.len() >= MAX_CUSTOM_THEMES {
                    // Au-delà du plafond, les entrées restantes sont lues sans
                    // être conservées ni allouées.
                    while seq.next_element::<IgnoredAny>()?.is_some() {}
                    break;
                }
                let Some(value) = seq.next_element::<serde_json::Value>()? else {
                    break;
                };
                keep(&mut themes, value);
            }
            Ok(themes)
        }

        fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_bytes<E>(self, _: &[u8]) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_none<E>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(ThemesVisitor)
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
    /// Coins arrondis de la fenêtre (activés par défaut, masqués quand la
    /// fenêtre est agrandie ou en plein écran).
    #[serde(default = "default_true")]
    pub rounded_corners: bool,
    /// Réduit les animations de l'interface : le défilement lissé est
    /// remplacé par un saut direct (accessibilité, équivalent de
    /// `prefers-reduced-motion`). Faux par défaut.
    #[serde(default)]
    pub reduce_motion: bool,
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
    /// Overlay FPS global (MangoHud) : compteur discret activé par défaut,
    /// de la taille de celui de Steam, basculé par F8.
    #[serde(default)]
    pub fps_overlay: FpsOverlayOptions,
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
    /// Nombre d'instantanés de sauvegarde ordinaires conservés par jeu (1 à
    /// 500). Les instantanés protégés (avant restauration) ne comptent pas.
    #[serde(default = "default_snapshot_keep")]
    pub snapshot_keep: u32,
    /// Ancienneté maximale des instantanés ordinaires en jours (0 = pas de
    /// limite d'âge). Le plus récent instantané vérifié est toujours gardé.
    #[serde(default = "default_snapshot_max_age_days")]
    pub snapshot_max_age_days: u32,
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
    /// Seuil d'alerte douce d'espace libre, en gigaoctets (0 = désactivé).
    /// La gestion du stockage signale un disque sous ce seuil avant les gros
    /// téléchargements ; rien n'est supprimé automatiquement.
    #[serde(default = "default_storage_free_alert_gb")]
    pub storage_free_alert_gb: u64,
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
    /// Thèmes personnalisés créés dans l'éditeur visuel (64 maximum).
    #[serde(default, deserialize_with = "deserialize_custom_themes")]
    pub custom_themes: Vec<CustomTheme>,
    /// URL des manifestes d'extensions de recherche. Vide par défaut :
    /// l'utilisateur ajoute lui-même les extensions qu'il souhaite.
    pub extension_sources: Vec<String>,
    /// L'ancienne extension activée par défaut a déjà été retirée. Le drapeau
    /// évite de supprimer une URL que l'utilisateur aurait rajoutée ensuite.
    pub extension_defaults_cleared: bool,
    /// Sites d'extension désactivés (identifiant `extension/site`). Un site
    /// désactivé reste dans l'extension mais n'est pas interrogé.
    pub disabled_sites: Vec<String>,
}

/// Seuil d'alerte d'espace libre par défaut : 10 Gio.
pub fn default_storage_free_alert_gb() -> u64 {
    10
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
            rounded_corners: true,
            reduce_motion: false,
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
            fps_overlay: FpsOverlayOptions::default(),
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
            snapshot_keep: default_snapshot_keep(),
            snapshot_max_age_days: default_snapshot_max_age_days(),
            steam_auto_import: true,
            steam_auto_import_ignored: Vec::new(),
            debug_logging: false,
            storage_free_alert_gb: default_storage_free_alert_gb(),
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
            custom_themes: Vec::new(),
            extension_sources: Vec::new(),
            extension_defaults_cleared: false,
            disabled_sites: Vec::new(),
        }
    }
}

impl Settings {
    /// Reprend une seule fois l'ancien dossier de sauvegarde. Le champ hérité
    /// est vidé après reprise pour qu'un dossier effacé ne revienne pas.
    pub fn migrate_save_root(&mut self) {
        if self.save_root.is_none() {
            self.save_root = self.save_backup_dir.take();
        } else {
            self.save_backup_dir = None;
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

/// Overlay FPS de Quark, affiché par MangoHud dans chaque jeu lancé par
/// Quark (sauf si le jeu a ses propres options MangoHud ou des variables
/// `MANGOHUD*` personnalisées). Les valeurs par défaut reprennent la taille
/// du compteur FPS de Steam (16 px) et la touche F8.
///
/// MangoHud dessine un point rouge en haut à droite de sa fenêtre dès que la
/// journalisation est active (nécessaire aux FPS moyens). Pour que ce point
/// reste hors écran sans supprimer la journalisation, la fenêtre est très
/// large et le compteur est placé avec `offset_x` (voir
/// [`FpsOverlayOptions::mangohud_config`]). Le fond est toujours transparent :
/// avec une fenêtre large, un fond opaque couvrirait tout l'écran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FpsOverlayOptions {
    pub enabled: bool,
    /// Touche XKB qui affiche ou masque le compteur (`F8`, `Shift_L+F8`…).
    pub toggle_key: String,
    /// Coin de l'écran (`top-left`, `bottom-right`…).
    pub position: String,
    /// Taille du texte en pixels (8 à 72).
    pub font_size: u32,
    /// Couleur hexadécimale `#RRGGBB`.
    pub color: String,
}

impl Default for FpsOverlayOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            toggle_key: "F8".to_string(),
            position: "top-left".to_string(),
            font_size: 16,
            color: "#00ff00".to_string(),
        }
    }
}

impl FpsOverlayOptions {
    pub const POSITIONS: [&'static str; 8] = [
        "top-left",
        "top-center",
        "top-right",
        "middle-left",
        "middle-right",
        "bottom-left",
        "bottom-center",
        "bottom-right",
    ];

    /// Touche validée pour MangoHud : noms XKB simples ou combinaisons
    /// (`Shift_L+F8`). Une valeur invalide retombe sur F8.
    pub fn toggle_key(&self) -> String {
        let key = self.toggle_key.trim();
        let valid = !key.is_empty()
            && key.len() <= 32
            && key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '_'))
            && !key.starts_with('+')
            && !key.ends_with('+')
            && !key.contains("++");
        if valid {
            key.to_string()
        } else {
            "F8".to_string()
        }
    }

    pub fn position(&self) -> &'static str {
        let value = self.position.trim();
        Self::POSITIONS
            .iter()
            .copied()
            .find(|known| value.eq_ignore_ascii_case(known))
            .unwrap_or("top-left")
    }

    pub fn font_size(&self) -> u32 {
        self.font_size.clamp(8, 72)
    }

    /// Couleur hexadécimale sans `#`, comme l'attend MangoHud.
    pub fn color(&self) -> String {
        let raw = self.color.trim().trim_start_matches('#');
        if raw.len() == 6 && raw.chars().all(|ch| ch.is_ascii_hexdigit()) {
            raw.to_ascii_uppercase()
        } else {
            "00FF00".to_string()
        }
    }

    /// Largeur virtuelle de la fenêtre MangoHud. Assez grande pour que le
    /// point rouge de journalisation (`x + largeur - 15`) sorte de l'écran
    /// jusqu'en 8K, sans dépendre de la résolution du jeu.
    const HUD_WIDTH: u32 = 16384;

    /// Avance d'un chiffre dans la police Unispace de MangoHud : 611/1200 de
    /// la taille de police, arrondie au pixel supérieur.
    fn digit_advance(font_size: u32) -> u32 {
        (611 * font_size).div_ceil(1200)
    }

    /// Configuration MangoHud du compteur : uniquement les FPS, sans les
    /// autres mesures d'un HUD complet.
    ///
    /// `table_columns=2` pour les ancres du centre (les chiffres commencent
    /// au centre, seule position que MangoHud sait centrer sans connaître la
    /// largeur de l'écran) et `table_columns=1` ailleurs. Les ancres de
    /// droite reculent la fenêtre de `HUD_WIDTH - largeur du bloc` pour que
    /// le compteur reste à sa place, point rouge hors écran.
    pub fn mangohud_config(&self) -> String {
        let position = self.position();
        let font_size = self.font_size();
        let advance = Self::digit_advance(font_size);
        let (table_columns, offset_x) = match position {
            "top-center" | "bottom-center" => (2, 0),
            "top-right" | "middle-right" | "bottom-right" => {
                (1, Self::HUD_WIDTH - (4 * advance + 15))
            }
            _ => (1, 15),
        };
        let color = self.color();
        format!(
            "fps,legacy_layout=0,frametime=0,hud_compact=1,table_columns={table_columns},width={width},position={position},font_size={font_size},text_color={color},engine_color={color},background_alpha=0.00,text_outline,text_outline_color=000000,offset_x={offset_x},offset_y=0,toggle_hud={key},fps_text=\u{a0},hide_fps_superscript=1",
            width = Self::HUD_WIDTH,
            key = self.toggle_key(),
        )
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
