//! Bibliothèque : chargement, sauvegarde, migrations et filtres.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::game::{Game, Installation};
use super::now_ts;
use super::paths::{config_dir, config_path, credentials_path, new_id, prefix_root};
use super::settings::Settings;
use super::types::{
    DetailTab, GameGroup, GameStatus, GroupBy, HomeSort, LibrarySort, ProtonMode, all_detail_tabs,
    detect_ui_language,
};

/// Groupe de fiches qui désignent le même jeu : même exécutable ou même
/// AppID Steam. Aucune fusion n'est faite automatiquement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// `exe` (même exécutable) ou `steam` (même AppID).
    pub reason: String,
    /// Critère commun : chemin normalisé ou AppID.
    pub label: String,
    pub game_ids: Vec<String>,
}

fn exe_key(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return None;
    }
    let normalized = Path::new(path)
        .canonicalize()
        .ok()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| path.trim_end_matches('/').to_string());
    Some(normalized)
}

fn same_exe(left: &str, right: &str) -> bool {
    match (exe_key(left), exe_key(right)) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

/// Cherche les fiches qui partagent un exécutable (principale ou édition) ou
/// un AppID Steam. Le résultat est ordonné et sans doublon de groupe.
pub fn find_duplicates(games: &[Game]) -> Vec<DuplicateGroup> {
    let mut exe_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut steam_groups: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for game in games {
        let mut keys = HashSet::new();
        for exe in std::iter::once(&game.exe).chain(game.installations.iter().map(|i| &i.exe)) {
            if let Some(key) = exe_key(exe) {
                keys.insert(key);
            }
        }
        for key in keys {
            exe_groups.entry(key).or_default().push(game.id.clone());
        }
        if let Some(app_id) = game.steam_app_id {
            steam_groups
                .entry(app_id)
                .or_default()
                .push(game.id.clone());
        }
    }
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    let mut groups = Vec::new();
    for (key, mut ids) in exe_groups {
        ids.sort();
        ids.dedup();
        if ids.len() > 1 && seen.insert(ids.clone()) {
            groups.push(DuplicateGroup {
                reason: "exe".to_string(),
                label: key,
                game_ids: ids,
            });
        }
    }
    for (app_id, mut ids) in steam_groups {
        ids.sort();
        ids.dedup();
        if ids.len() > 1 && seen.insert(ids.clone()) {
            groups.push(DuplicateGroup {
                reason: "steam".to_string(),
                label: app_id.to_string(),
                game_ids: ids,
            });
        }
    }
    groups
}

impl Library {
    /// Fusionne `remove_id` dans `keep_id` sans supprimer de fichiers sur le
    /// disque. Les installations, sessions, tags, notes, favoris, temps de jeu
    /// et métadonnées manquantes sont repris ; les réglages de lancement de la
    /// fiche conservée restent prioritaires.
    pub fn merge_game(&mut self, keep_id: &str, remove_id: &str) -> Result<(), String> {
        if keep_id == remove_id {
            return Err("Choisis deux fiches différentes.".to_string());
        }
        let remove_index = self
            .games
            .iter()
            .position(|game| game.id == remove_id)
            .ok_or_else(|| "Jeu à fusionner introuvable.".to_string())?;
        let keep_index = self
            .games
            .iter()
            .position(|game| game.id == keep_id)
            .ok_or_else(|| "Jeu conservé introuvable.".to_string())?;
        let mut removed = self.games.remove(remove_index);
        removed.normalize_installations();
        let keep_index = if remove_index < keep_index {
            keep_index - 1
        } else {
            keep_index
        };
        let keep = &mut self.games[keep_index];
        keep.normalize_installations();
        // Deux fiches issues du même import partagent parfois les mêmes
        // sessions : ne pas compter deux fois ce temps de jeu.
        let shared_secs: u64 = removed
            .sessions
            .iter()
            .filter(|session| {
                keep.sessions.iter().any(|existing| {
                    existing.start == session.start && existing.secs == session.secs
                })
            })
            .map(|session| session.secs)
            .sum();
        for installation in &removed.installations {
            let exists = keep
                .installations
                .iter()
                .any(|item| item.id == installation.id || same_exe(&item.exe, &installation.exe));
            if !exists {
                keep.installations.push(installation.clone());
            }
        }
        if keep.exe.trim().is_empty() {
            keep.exe = removed.exe.clone();
        }
        keep.normalize_installations();
        for tag in &removed.tags {
            let tag = tag.trim();
            if !tag.is_empty() && !keep.tags.iter().any(|item| item.eq_ignore_ascii_case(tag)) {
                keep.tags.push(tag.to_string());
            }
        }
        let keep_notes = keep.notes.trim().to_string();
        let removed_notes = removed.notes.trim().to_string();
        if !removed_notes.is_empty() && removed_notes != keep_notes {
            keep.notes = if keep_notes.is_empty() {
                removed_notes
            } else {
                format!("{keep_notes}\n\n{removed_notes}")
            };
        }
        keep.favorite |= removed.favorite;
        if keep.status == GameStatus::None {
            keep.status = removed.status;
        }
        keep.last_played = match (keep.last_played, removed.last_played) {
            (Some(left), Some(right)) => Some(left.max(right)),
            (left, right) => left.or(right),
        };
        if removed.added_at > 0 && (keep.added_at == 0 || removed.added_at < keep.added_at) {
            keep.added_at = removed.added_at;
        }
        if keep.steam_app_id.is_none() {
            keep.steam_app_id = removed.steam_app_id;
        }
        if keep.rawg_id.is_none() {
            keep.rawg_id = removed.rawg_id;
        }
        if keep.igdb_id.is_none() {
            keep.igdb_id = removed.igdb_id;
        }
        if keep.sgdb_id.is_none() {
            keep.sgdb_id = removed.sgdb_id;
        }
        if keep.developer.trim().is_empty() {
            keep.developer = removed.developer.clone();
        }
        if keep.released.trim().is_empty() {
            keep.released = removed.released.clone();
        }
        if keep.description.trim().is_empty() {
            keep.description = removed.description.clone();
        }
        for genre in &removed.genres {
            let genre = genre.trim();
            if !genre.is_empty()
                && !keep
                    .genres
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(genre))
            {
                keep.genres.push(genre.to_string());
            }
        }
        if keep.artwork.cover.is_none() {
            keep.artwork.cover = removed.artwork.cover.clone();
        }
        if keep.artwork.hero.is_none() {
            keep.artwork.hero = removed.artwork.hero.clone();
        }
        if keep.artwork.logo.is_none() {
            keep.artwork.logo = removed.artwork.logo.clone();
        }
        if keep.artwork.icon.is_none() {
            keep.artwork.icon = removed.artwork.icon.clone();
        }
        let fresh_sessions: Vec<_> = removed
            .sessions
            .into_iter()
            .filter(|session| {
                !keep.sessions.iter().any(|existing| {
                    existing.start == session.start && existing.secs == session.secs
                })
            })
            .collect();
        keep.sessions.extend(fresh_sessions);
        keep.sessions.sort_by_key(|session| session.start);
        keep.playtime_secs = keep
            .playtime_secs
            .saturating_add(removed.playtime_secs.saturating_sub(shared_secs));
        Ok(())
    }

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

/// Taille maximale acceptée pour `config.json`. Au-delà, le fichier est refusé
/// sans être chargé en mémoire ni écrasé.
pub const MAX_CONFIG_BYTES: u64 = 64 * 1024 * 1024;

const CURRENT_SCHEMA: u32 = 3;

/// Nom de secours unique : une nouvelle corruption ne doit jamais écraser la
/// copie de la précédente.
fn unique_backup_path(dir: &Path, base: &str) -> PathBuf {
    for attempt in 1..=100 {
        let name = if attempt == 1 {
            base.to_string()
        } else {
            format!("{base}-{attempt}")
        };
        let path = dir.join(name);
        if !path.exists() {
            return path;
        }
    }
    dir.join(format!("{base}-{}", std::process::id()))
}

fn files_equal(left: &Path, right: &Path) -> Result<bool, String> {
    use std::io::Read as _;
    let left_len = std::fs::metadata(left)
        .map_err(|error| format!("métadonnées illisibles : {error}"))?
        .len();
    let right_len = std::fs::metadata(right)
        .map_err(|error| format!("métadonnées illisibles : {error}"))?
        .len();
    if left_len != right_len {
        return Ok(false);
    }
    let mut left_file =
        std::fs::File::open(left).map_err(|error| format!("ouverture impossible : {error}"))?;
    let mut right_file =
        std::fs::File::open(right).map_err(|error| format!("ouverture impossible : {error}"))?;
    let mut left_buf = [0u8; 16 * 1024];
    let mut right_buf = [0u8; 16 * 1024];
    loop {
        let read_left = left_file
            .read(&mut left_buf)
            .map_err(|error| format!("lecture impossible : {error}"))?;
        let read_right = right_file
            .read(&mut right_buf)
            .map_err(|error| format!("lecture impossible : {error}"))?;
        if read_left != read_right {
            return Ok(false);
        }
        if read_left == 0 {
            return Ok(true);
        }
        if left_buf[..read_left] != right_buf[..read_right] {
            return Ok(false);
        }
    }
}

/// Copie `source` dans un fichier temporaire exclusif, vérifie que la copie
/// est identique octet pour octet, puis la publie sous un nom unique. Toute
/// copie partielle, altérée ou non publiée est supprimée et signalée.
fn backup_verified(source: &Path, dir: &Path, base: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("dossier de sauvegarde non créé : {error}"))?;
    let destination = unique_backup_path(dir, base);
    let temp = dir.join(format!(
        ".backup-{}-{}.tmp",
        std::process::id(),
        crate::config::new_id()
    ));
    let result = (|| -> Result<(), String> {
        let copied =
            std::fs::copy(source, &temp).map_err(|error| format!("copie impossible : {error}"))?;
        let source_len = std::fs::metadata(source)
            .map_err(|error| format!("taille source illisible : {error}"))?
            .len();
        if copied != source_len {
            return Err(format!(
                "copie incomplète ({copied} octets sur {source_len})"
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600))
                .map_err(|error| format!("droits de la sauvegarde non appliqués : {error}"))?;
        }
        if !files_equal(source, &temp)? {
            return Err("copie altérée : contenu différent de l'original".to_string());
        }
        std::fs::rename(&temp, &destination)
            .map_err(|error| format!("publication impossible : {error}"))?;
        if let Ok(directory) = std::fs::File::open(dir) {
            directory
                .sync_all()
                .map_err(|error| format!("synchronisation du dossier impossible : {error}"))?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(destination)
}

/// Recopie les clés API des réglages vers `credentials.json`. Une clé vidée
/// dans les réglages est retirée des identifiants au lieu d'y rester latente.
pub(super) fn sync_credentials(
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
        Self::load_from(&config_path(), &config_dir(), &credentials_path())
    }

    fn load_error_library(message: String) -> Self {
        eprintln!("[quark] {message}");
        Self {
            load_error: Some(message),
            ..Self::default()
        }
    }

    /// Charge la configuration depuis `path`. Un fichier illisible, trop
    /// volumineux ou invalide n'est jamais remplacé : la bibliothèque reste en
    /// lecture seule et une copie vérifiée de l'original est conservée dans
    /// `backup_dir` quand elle est possible.
    pub(super) fn load_from(path: &Path, backup_dir: &Path, credentials_path: &Path) -> Self {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut library = Self::default();
                library.settings.ui_language = detect_ui_language();
                library.migrate_secrets_at(credentials_path);
                return library;
            }
            Err(error) => {
                return Self::load_error_library(format!(
                    "Bibliothèque illisible ({}) : {error}. Aucune sauvegarde ne sera faite pour ne pas écraser le fichier.",
                    path.display()
                ));
            }
        };
        if !metadata.is_file() {
            return Self::load_error_library(format!(
                "Bibliothèque illisible ({}) : le chemin n'est pas un fichier. Aucune sauvegarde ne sera faite pour ne pas écraser le fichier.",
                path.display()
            ));
        }
        if metadata.len() > MAX_CONFIG_BYTES {
            return Self::load_error_library(format!(
                "Bibliothèque trop volumineuse ({} octets, maximum {MAX_CONFIG_BYTES}) : {}. Le fichier original est conservé intact et aucune sauvegarde ne sera faite pour ne pas l'écraser.",
                metadata.len(),
                path.display()
            ));
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                return Self::load_error_library(format!(
                    "Bibliothèque illisible ({}) : {error}. Aucune sauvegarde ne sera faite pour ne pas écraser le fichier.",
                    path.display()
                ));
            }
        };
        match serde_json::from_slice::<Library>(&bytes) {
            Ok(mut lib) => {
                // Configuration écrite par une version plus récente : ses
                // champs inconnus seraient perdus à la première sauvegarde.
                // Le fichier est donc chargé en lecture seule, sans migration
                // ni écriture des identifiants, et reste intact sur le disque.
                if lib.settings.schema_version > CURRENT_SCHEMA {
                    lib.load_error = Some(format!(
                        "Configuration écrite par une version plus récente de Quark (schéma {} ; cette version gère le schéma {}) : fichier conservé intact et sauvegarde désactivée pour ne pas perdre de données.",
                        lib.settings.schema_version, CURRENT_SCHEMA
                    ));
                    return lib;
                }
                // Un identifiant venu d'un fichier ne doit jamais sortir de
                // `prefix_root` : il est assaini dès le chargement.
                for game in &mut lib.games {
                    game.id = crate::maintenance::safe_game_id(&game.id);
                }
                let text = String::from_utf8_lossy(&bytes);
                let legacy_fields = [
                    "saved_views",
                    "saved_views_seeded",
                    "steam_api_key",
                    "steam_id64",
                ]
                .iter()
                .any(|field| text.contains(&format!("\"{field}\"")));
                // Les paquets de contenu Unreal (MetaHuman, City Sample…) enregistrés
                // par les anciennes versions ne sont pas des jeux jouables.
                lib.provider_library.games.retain(|game| {
                    game.key.provider != crate::providers::Provider::Epic
                        || !crate::providers::epic_bridge::is_unreal_asset_package(
                            &game.key.product_id,
                            &game.title,
                        )
                });
                let migrated = lib.migrate_defaults_at(path, backup_dir);
                if migrated {
                    lib.migrate_screenshot_tab();
                    lib.migrate_secrets_at(credentials_path);
                    if legacy_fields {
                        // Réécrit tout de suite `config.json` sans les champs
                        // retirés, au lieu d'attendre une modification
                        // quelconque. La sauvegarde de migration vérifiée
                        // existe déjà.
                        let _ = lib.save_to(path, credentials_path);
                    }
                }
                lib
            }
            Err(error) => {
                let backup_note = match backup_verified(
                    path,
                    backup_dir,
                    &format!("config.json.corrompu-{}", now_ts()),
                ) {
                    Ok(backup) => format!("Copie conservée dans {}.", backup.display()),
                    Err(backup_error) => format!(
                        "Copie de secours impossible ({backup_error}) : le fichier original est conservé intact."
                    ),
                };
                Self::load_error_library(format!(
                    "Bibliothèque illisible ({}) : {error}. {backup_note} Aucune sauvegarde ne sera faite pour ne pas écraser le fichier.",
                    path.display()
                ))
            }
        }
    }

    /// Ajoute l'onglet Captures aux configurations 2.8 qui utilisaient encore
    /// la liste complète des onglets. La migration n'a lieu qu'une fois.
    pub(super) fn migrate_screenshot_tab(&mut self) {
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

    /// Déplace les secrets hérités vers `credentials.json` sans jamais vider
    /// les champs en mémoire avant une écriture réussie. La mise à jour passe
    /// par le verrou partagé des identifiants : un jeton ou une clé écrit en
    /// parallèle par une autre opération n'est jamais écrasé.
    pub(super) fn migrate_secrets_at(&mut self, path: &std::path::Path) {
        let pending = [
            &self.settings.sgdb_api_key,
            &self.settings.rawg_api_key,
            &self.settings.igdb_client_secret,
            &self.settings.nexus_api_key,
        ]
        .iter()
        .any(|value| !value.trim().is_empty());
        if pending {
            let result = crate::providers::credentials::update(path, |credentials| {
                for (setting, stored) in [
                    (&self.settings.sgdb_api_key, &mut credentials.sgdb_api_key),
                    (&self.settings.rawg_api_key, &mut credentials.rawg_api_key),
                    (
                        &self.settings.igdb_client_secret,
                        &mut credentials.igdb_client_secret,
                    ),
                    (&self.settings.nexus_api_key, &mut credentials.nexus_api_key),
                ] {
                    let value = setting.trim();
                    if !value.is_empty() {
                        *stored = Some(value.to_string());
                    }
                }
            });
            match result {
                Ok(_) => {
                    self.settings.sgdb_api_key.clear();
                    self.settings.rawg_api_key.clear();
                    self.settings.igdb_client_secret.clear();
                    self.settings.nexus_api_key.clear();
                }
                Err(_) => {
                    eprintln!(
                        "[quark] impossible d'enregistrer les secrets dans {} : ils restent en mémoire",
                        path.display()
                    );
                }
            }
        }
        let credentials = match crate::providers::credentials::load(path) {
            Ok(credentials) => credentials,
            Err(_) => {
                eprintln!(
                    "[quark] identifiants illisibles dans {} : secrets conservés en mémoire",
                    path.display()
                );
                return;
            }
        };
        for (setting, stored) in [
            (&mut self.settings.sgdb_api_key, &credentials.sgdb_api_key),
            (&mut self.settings.rawg_api_key, &credentials.rawg_api_key),
            (
                &mut self.settings.igdb_client_secret,
                &credentials.igdb_client_secret,
            ),
            (&mut self.settings.nexus_api_key, &credentials.nexus_api_key),
        ] {
            if setting.trim().is_empty()
                && let Some(value) = stored
            {
                *setting = value.clone();
            }
        }
    }

    pub(super) fn sync_secrets_at(&self, path: &std::path::Path) -> Result<(), String> {
        // Relecture rapide hors verrou pour éviter une écriture inutile ; la
        // lecture-modification-écriture qui fait foi se fait sous le verrou
        // partagé des identifiants (`credentials::update`).
        let needs_write = {
            let mut preview = crate::providers::credentials::load(path)
                .map_err(|error| format!("identifiants locaux illisibles : {error}"))?;
            sync_credentials(&mut preview, &self.settings)
        };
        if !needs_write {
            return Ok(());
        }
        crate::providers::credentials::update(path, |credentials| {
            sync_credentials(credentials, &self.settings);
        })
        .map(|_| ())
        .map_err(|error| format!("identifiants locaux non enregistrables : {error}"))
    }

    /// Écrit la configuration de façon durable : fichier temporaire, `fsync`,
    /// puis renommage atomique. Un chargement en erreur rend la sauvegarde
    /// impossible tant que l'utilisateur n'a pas réparé le fichier.
    pub fn save(&mut self) -> Result<(), String> {
        self.save_to(&config_path(), &credentials_path())
    }

    pub(super) fn save_to(&mut self, path: &Path, credentials_path: &Path) -> Result<(), String> {
        if let Some(error) = &self.load_error {
            return Err(error.clone());
        }
        // Garde de downgrade : même sans `load_error`, une configuration plus
        // récente que ce binaire ne doit jamais être réécrite.
        if self.settings.schema_version > CURRENT_SCHEMA {
            return Err(format!(
                "Configuration écrite par une version plus récente de Quark (schéma {} ; cette version gère le schéma {}) : sauvegarde refusée pour ne pas perdre de données.",
                self.settings.schema_version, CURRENT_SCHEMA
            ));
        }
        let dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // Une configuration encore dans un ancien schéma ne peut être écrite
        // qu'après une copie de migration vérifiée : même si le chargement a
        // reporté la migration (dossier de sauvegarde bloqué), une sauvegarde
        // ultérieure ne doit jamais écraser l'original sans copie.
        if self.settings.schema_version < CURRENT_SCHEMA && path.is_file() {
            let base = format!(
                "config.json.bak-{}-{}-{}",
                env!("CARGO_PKG_VERSION"),
                now_ts(),
                new_id()
            );
            backup_verified(path, dir, &base).map_err(|error| {
                format!(
                    "sauvegarde de configuration impossible : copie de migration non vérifiée ({error})"
                )
            })?;
        }
        self.migrate_installations();
        self.sync_secrets_at(credentials_path)?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if text.len() as u64 > MAX_CONFIG_BYTES {
            return Err(format!(
                "configuration trop volumineuse ({} octets, maximum {MAX_CONFIG_BYTES}) : sauvegarde refusée pour ne pas créer un fichier illisible",
                text.len()
            ));
        }
        let file_name = path
            .file_name()
            .ok_or_else(|| "nom du fichier de configuration introuvable".to_string())?
            .to_string_lossy()
            .to_string();
        let tmp = dir.join(format!(
            ".{file_name}.tmp-{}-{}-{}",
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
            drop(file);
            std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
            if let Ok(directory) = std::fs::File::open(dir) {
                directory.sync_all().map_err(|e| {
                    format!("synchronisation du dossier de configuration impossible : {e}")
                })?;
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
        let _ = self.migrate_defaults_at(&config_path(), &config_dir());
    }

    /// Retourne `false` quand la sauvegarde vérifiée est impossible : aucune
    /// mutation n'a alors eu lieu et les migrations suivantes doivent attendre.
    pub(super) fn migrate_defaults_at(&mut self, config_file: &Path, backup_dir: &Path) -> bool {
        // La sauvegarde de l'ancienne configuration est faite et vérifiée
        // avant toute mutation. Si elle échoue, la migration entière attend
        // le prochain chargement : rien n'est modifié à moitié.
        if self.settings.schema_version < CURRENT_SCHEMA && config_file.is_file() {
            let base = format!(
                "config.json.bak-{}-{}-{}",
                env!("CARGO_PKG_VERSION"),
                now_ts(),
                crate::config::new_id()
            );
            if let Err(error) = backup_verified(config_file, backup_dir, &base) {
                eprintln!(
                    "[quark] sauvegarde de configuration impossible ({error}) : migration reportée sans modification"
                );
                return false;
            }
        }
        self.settings.migrate_save_root();
        self.migrate_installations();
        self.migrate_proton_keys();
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
        true
    }

    /// Passe les réglages de jeu au modèle d'héritage global → jeu. La
    /// sauvegarde vérifiée est faite par `migrate_defaults_at` avant toute
    /// mutation : ici on ne fait que basculer les drapeaux d'héritage.
    fn migrate_inheritance(&mut self) {
        if self.settings.schema_version >= CURRENT_SCHEMA {
            return;
        }
        let settings = self.settings.clone();
        for game in &mut self.games {
            game.refresh_inherited(&settings);
        }
        // Schéma 3 : les coins arrondis deviennent le réglage par défaut. Les
        // configurations antérieures ne les avaient jamais activés (le défaut
        // était « désactivé ») : on les active une seule fois.
        if self.settings.schema_version < 3 {
            self.settings.rounded_corners = true;
        }
        self.settings.schema_version = CURRENT_SCHEMA;
    }

    /// Fait correspondre les clés Proton historiques (noms de dossiers
    /// enregistrés par l'interface Tauri) aux identifiants des runtimes gérés
    /// détectés (`proton`, `experimental`, `cachyos`, `ge`). Les clés sans
    /// runtime correspondant sont conservées telles quelles.
    pub fn migrate_proton_keys(&mut self) -> bool {
        let has_keys = self.settings.default_proton.is_some()
            || self
                .games
                .iter()
                .any(|game| matches!(game.proton, ProtonMode::Runtime(_)))
            || self
                .settings
                .launch_profiles
                .iter()
                .any(|profile| profile.proton.is_some());
        if !has_keys {
            return false;
        }
        let runtimes = crate::proton::detect_runtimes();
        if runtimes.is_empty() {
            return false;
        }
        let mut profiles = std::mem::take(&mut self.settings.launch_profiles);
        let changed = crate::proton::migrate_proton_keys(
            &mut self.settings,
            &mut self.games,
            &mut profiles,
            &runtimes,
        );
        self.settings.launch_profiles = profiles;
        changed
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
            let record_path = record
                .install_path
                .as_ref()
                .map(|path| path.display().to_string());
            let record_exe = record
                .install_exe
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            let provider_id = format!(
                "{}:{}",
                match record.key.provider {
                    crate::providers::Provider::Steam => "steam",
                    crate::providers::Provider::Epic => "epic",
                    crate::providers::Provider::Gog => "gog",
                    crate::providers::Provider::Itch => "itch",
                },
                record.key.product_id
            );
            let installation = Installation {
                id: provider_id.clone(),
                provider: Some(record.key.provider),
                product_id: Some(record.key.product_id.clone()),
                label: record.title.clone(),
                path: record_path.clone(),
                exe: record_exe.clone(),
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
            // Répare les configurations créées avant 4.3 : l'adoption d'un
            // jeu de boutique ajoutait une édition locale automatique pointant
            // sur le même exécutable. Elle prenait le relais après une
            // désinstallation et transformait le jeu en jeu local.
            if installed {
                let auto_local_id = format!("local:{}", game.id);
                let before = game.installations.len();
                game.installations.retain(|current| {
                    if current.provider.is_some() || current.id != auto_local_id {
                        return true;
                    }
                    let same_exe = !current.exe.trim().is_empty()
                        && !record_exe.trim().is_empty()
                        && current.exe == record_exe;
                    let same_path = current.path.is_some() && current.path == record_path;
                    !(same_exe || (current.exe.trim().is_empty() && same_path))
                });
                if game.installations.len() != before
                    && game.active_installation.as_deref() == Some(auto_local_id.as_str())
                {
                    game.active_installation = Some(provider_id);
                }
            }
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
                // `GroupBy::None` est déjà traité par le retour anticipé ci-dessus.
                GroupBy::None => continue,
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
mod duplicate_tests {
    use super::*;
    use crate::config::types::PlaySession;

    fn game(id: &str, exe: &str) -> Game {
        let mut game = Game::new("Jeu", exe);
        game.id = id.to_string();
        game
    }

    #[test]
    fn les_doublons_sont_detectes_par_executable_et_appid() {
        let mut first = game("a", "/games/shared/game.exe");
        let second = game("b", "/games/shared/game.exe");
        let mut third = game("c", "/games/other/game.exe");
        first.steam_app_id = Some(42);
        third.steam_app_id = Some(42);
        let groups = find_duplicates(&[first, second, third]);
        assert!(groups.iter().any(|group| {
            group.reason == "exe" && group.game_ids == vec!["a".to_string(), "b".to_string()]
        }));
        assert!(groups.iter().any(|group| {
            group.reason == "steam"
                && group.label == "42"
                && group.game_ids == vec!["a".to_string(), "c".to_string()]
        }));
    }

    #[test]
    fn des_jeux_distincts_ne_forment_aucun_doublon() {
        let groups = find_duplicates(&[
            game("a", "/games/a/game.exe"),
            game("b", "/games/b/game.exe"),
        ]);
        assert!(groups.is_empty());
    }

    #[test]
    fn une_fusion_reprend_installations_et_donnees() {
        let mut library = Library::default();
        let mut keep = game("keep", "/games/keep/game.exe");
        keep.playtime_secs = 100;
        keep.tags = vec!["coop".to_string()];
        keep.notes = "Note A".to_string();
        let mut remove = game("remove", "/games/remove/game.exe");
        remove.playtime_secs = 50;
        remove.tags = vec!["coop".to_string(), "détente".to_string()];
        remove.notes = "Note B".to_string();
        remove.favorite = true;
        remove.steam_app_id = Some(77);
        remove.sessions = vec![PlaySession {
            start: 20,
            secs: 50,
            fps_avg: None,
        }];
        remove.installations = vec![Installation {
            id: "local:remove".to_string(),
            exe: "/games/remove/game.exe".to_string(),
            ..Installation::default()
        }];
        library.games = vec![keep, remove];
        library.merge_game("keep", "remove").unwrap();
        assert_eq!(library.games.len(), 1);
        let merged = &library.games[0];
        assert_eq!(merged.id, "keep");
        assert_eq!(merged.playtime_secs, 150);
        assert!(merged.favorite);
        assert_eq!(merged.steam_app_id, Some(77));
        assert!(merged.tags.contains(&"détente".to_string()));
        assert_eq!(merged.tags.iter().filter(|tag| *tag == "coop").count(), 1);
        assert!(merged.notes.contains("Note A"));
        assert!(merged.notes.contains("Note B"));
        assert!(
            merged
                .installations
                .iter()
                .any(|item| item.exe == "/games/remove/game.exe")
        );
        assert_eq!(merged.sessions.len(), 1);
    }

    #[test]
    fn une_fusion_ne_compte_pas_deux_fois_les_memes_sessions() {
        let mut library = Library::default();
        let mut keep = game("keep", "/games/shared/game.exe");
        keep.playtime_secs = 50;
        keep.sessions = vec![PlaySession {
            start: 10,
            secs: 50,
            fps_avg: None,
        }];
        let mut remove = game("remove", "/games/shared/game.exe");
        remove.playtime_secs = 50;
        remove.sessions = vec![PlaySession {
            start: 10,
            secs: 50,
            fps_avg: None,
        }];
        library.games = vec![keep, remove];
        library.merge_game("keep", "remove").unwrap();
        let merged = &library.games[0];
        assert_eq!(merged.playtime_secs, 50);
        assert_eq!(merged.sessions.len(), 1);
    }

    #[test]
    fn une_fusion_refuse_une_fiche_inconnue() {
        let mut library = Library {
            games: vec![game("keep", "/games/keep/game.exe")],
            ..Library::default()
        };
        assert!(library.merge_game("keep", "absent").is_err());
        assert!(library.merge_game("keep", "keep").is_err());
        assert_eq!(library.games.len(), 1);
    }

    #[test]
    fn la_migration_retire_l_edition_locale_factice_d_un_jeu_de_boutique() {
        let root =
            std::env::temp_dir().join(format!("quark-test-installations-{}", std::process::id()));
        let dir = root.join("g1");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        let mut game = Game::new("Jeu GOG", exe.display().to_string());
        game.id = "g1".to_string();
        game.normalize_installations();
        game.active_installation = Some("local:g1".to_string());
        let mut library = Library {
            games: vec![game],
            ..Library::default()
        };
        library
            .provider_library
            .games
            .push(crate::providers::ProviderGame {
                key: crate::providers::ProviderGameKey {
                    provider: crate::providers::Provider::Gog,
                    product_id: "g1".to_string(),
                },
                title: "Jeu GOG".to_string(),
                owned: true,
                install_state: crate::providers::InstallState::Installed,
                install_path: Some(dir.clone()),
                install_root: Some(root.clone()),
                install_exe: Some(exe),
                quark_game_id: Some("g1".to_string()),
                ..Default::default()
            });
        library.migrate_installations();
        let game = library.get("g1").expect("jeu conservé");
        assert_eq!(game.installations.len(), 1);
        assert_eq!(game.installations[0].id, "gog:g1");
        assert_eq!(
            game.installations[0].provider,
            Some(crate::providers::Provider::Gog)
        );
        assert_eq!(game.active_installation.as_deref(), Some("gog:g1"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_ecritures_de_secrets_ne_perdent_aucun_champ() {
        let root = std::env::temp_dir().join(format!(
            "quark-test-secrets-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("credentials.json");
        // Une clé itch.io écrite avant la migration reste en place.
        crate::providers::credentials::update(&path, |credentials| {
            credentials.itch_api_key = Some("itch-cle".to_string());
        })
        .unwrap();
        let mut library = Library::default();
        library.settings.sgdb_api_key = "sgdb-cle".to_string();
        library.settings.rawg_api_key = "rawg-cle".to_string();
        library.migrate_secrets_at(&path);
        let stored = crate::providers::credentials::load(&path).unwrap();
        assert_eq!(stored.itch_api_key.as_deref(), Some("itch-cle"));
        assert_eq!(stored.sgdb_api_key.as_deref(), Some("sgdb-cle"));
        assert_eq!(stored.rawg_api_key.as_deref(), Some("rawg-cle"));

        // Plusieurs écritures concurrentes (jeton de boutique, réglages) ne
        // doivent perdre aucun champ.
        let workers = 8;
        let mut handles = Vec::new();
        for index in 0..workers {
            let path = path.clone();
            handles.push(std::thread::spawn(move || {
                crate::providers::credentials::update(&path, |credentials| {
                    credentials.epic = Some(crate::providers::credentials::ProviderTokens {
                        access_token: format!("jeton-{index}"),
                        ..Default::default()
                    });
                })
                .unwrap();
                let library = Library {
                    settings: Settings {
                        nexus_api_key: format!("nexus-{index}"),
                        ..Settings::default()
                    },
                    ..Library::default()
                };
                library.sync_secrets_at(&path).unwrap();
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let stored = crate::providers::credentials::load(&path).unwrap();
        assert_eq!(stored.itch_api_key.as_deref(), Some("itch-cle"));
        assert!(stored.epic.is_some(), "le jeton concurrent est conservé");
        assert!(
            stored.nexus_api_key.is_some(),
            "la dernière clé synchronisée est enregistrée"
        );
        // Vider la clé dans les réglages la retire sous le même verrou.
        let cleared = Library::default();
        cleared.sync_secrets_at(&path).unwrap();
        let stored = crate::providers::credentials::load(&path).unwrap();
        assert_eq!(stored.nexus_api_key, None);
        assert_eq!(stored.itch_api_key.as_deref(), Some("itch-cle"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_sites_desactives_se_serialisent() {
        let settings = Settings {
            disabled_sites: vec!["quark-a/site-a".to_string()],
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.disabled_sites, settings.disabled_sites);
        let empty: Settings = serde_json::from_str("{}").unwrap();
        assert!(empty.disabled_sites.is_empty());
        // Une configuration 3.6.0 qui contient encore des vues reste lisible.
        let legacy: Settings =
            serde_json::from_str("{\"library_views\":[{\"id\":\"v1\",\"name\":\"Coop\"}]}")
                .unwrap();
        assert!(legacy.disabled_sites.is_empty());
    }
}
