//! Fiche de jeu, installations, monogrammes et formats d'affichage.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use super::paths::{expand_tilde, new_id, prefix_root};
use super::settings::{LaunchOptions, Settings};
use super::types::{
    AnticheatMode, Artwork, DetailTab, EnvVar, GameStatus, PlaySession, ProtonMode, all_detail_tabs,
};
use super::{normalized_search, now_ts};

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
pub(super) fn auto_installation_prefix(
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
        self.record_session_with_fps(start, secs, None);
    }

    /// Comme [`Self::record_session`], en enregistrant la moyenne des FPS de
    /// la session quand l'overlay en a relevé une. Un point de contrôle
    /// intermédiaire ne remplace pas une moyenne déjà connue.
    pub fn record_session_with_fps(&mut self, start: i64, secs: u64, fps_avg: Option<f32>) {
        let secs = secs.max(1);
        let fps_avg = fps_avg
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| (value * 10.0).round() / 10.0);
        match self
            .sessions
            .iter_mut()
            .find(|session| session.start == start)
        {
            Some(existing) => {
                self.playtime_secs = self.playtime_secs.saturating_sub(existing.secs) + secs;
                existing.secs = secs;
                if fps_avg.is_some() {
                    existing.fps_avg = fps_avg;
                }
            }
            None => {
                self.sessions.push(PlaySession {
                    start,
                    secs,
                    fps_avg,
                });
                self.playtime_secs += secs;
            }
        }
        self.last_played = Some(start + secs as i64);
        // Le statut reste un choix manuel : lancer ou jouer un jeu « à jouer »
        // ne doit pas le faire passer tout seul « en cours ».
    }

    /// Moyenne des FPS de toutes les sessions qui en ont une, pondérée par la
    /// durée de chaque session. `None` si aucune session n'a de relevé.
    pub fn average_fps(&self) -> Option<f64> {
        let mut total_secs = 0u64;
        let mut weighted = 0.0f64;
        for session in &self.sessions {
            let Some(average) = session
                .fps_avg
                .filter(|value| value.is_finite() && *value > 0.0)
            else {
                continue;
            };
            let secs = session.secs.max(1);
            weighted += average as f64 * secs as f64;
            total_secs = total_secs.saturating_add(secs);
        }
        (total_secs > 0).then(|| ((weighted / total_secs as f64) * 10.0).round() / 10.0)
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
