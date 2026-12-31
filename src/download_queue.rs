//! File de téléchargements des boutiques, persistante.
//!
//! Portage de `ui/download-queue.js` de l'ancienne version Tauri : une
//! installation à la fois, pause et reprise par entrée, réessai, priorités
//! (-10 à 10) et reprise après un redémarrage. Le fichier vit dans
//! `~/.local/share/quark/downloads-queue.json` (écriture atomique). Les
//! enregistrements de boutique et les réglages ne sont pas recopiés ici : la
//! demande d'installation est reconstruite au démarrage de chaque entrée.

use crate::config;
use crate::providers::model::Provider;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Nom du fichier dans le dossier de données de Quark.
pub const FILE_NAME: &str = "downloads-queue.json";
/// Bornes de priorité, comme dans l'ancienne interface.
pub const PRIORITY_MIN: i32 = -10;
pub const PRIORITY_MAX: i32 = 10;
/// Délai avant de relancer la file après un redémarrage (outils de boutique
/// encore occupés libérés par le système).
pub const RESTART_PUMP_MS: u64 = 1200;
/// Taille maximale du fichier de file : une file réaliste tient en quelques
/// kilo-octets ; au-delà, le fichier est ignoré sans être chargé en mémoire.
pub const MAX_QUEUE_BYTES: u64 = 8 * 1024 * 1024;

/// Nom court et stable d'une boutique, utilisé dans les clés de file.
pub fn provider_key(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "steam",
        Provider::Epic => "epic",
        Provider::Gog => "gog",
        Provider::Itch => "itch",
    }
}

/// Clé textuelle d'une entrée : `boutique:produit`.
pub fn entry_key(provider: Provider, product_id: &str) -> String {
    format!("{}:{product_id}", provider_key(provider))
}

/// État d'une entrée de la file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueState {
    Queued,
    Running,
    Pausing,
    Paused,
    Done,
    Failed,
}

/// Une demande d'installation, de mise à jour ou de réparation en attente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueEntry {
    pub provider: Provider,
    pub product_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub destination: Option<String>,
    #[serde(default)]
    pub steam_app_id: Option<u32>,
    #[serde(default)]
    pub update: bool,
    #[serde(default)]
    pub repair: bool,
    #[serde(default)]
    pub language: Option<String>,
    /// `None` laisse la boutique reprendre la langue et les DLC enregistrés
    /// (réparation) ; un tableau vide veut dire « aucun DLC ».
    #[serde(default)]
    pub dlcs: Option<Vec<String>>,
    #[serde(default)]
    pub priority: i32,
    pub state: QueueState,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub added_at: i64,
    #[serde(default)]
    pub started_at: Option<i64>,
}

impl QueueEntry {
    pub fn key(&self) -> String {
        entry_key(self.provider, &self.product_id)
    }

    /// Une entrée est active quand elle occupe (ou libère) l'unique créneau
    /// de téléchargement.
    pub fn is_active(&self) -> bool {
        matches!(self.state, QueueState::Running | QueueState::Pausing)
    }

    /// L'entrée peut encore être réordonnée ou relancée.
    pub fn is_waiting(&self) -> bool {
        matches!(
            self.state,
            QueueState::Queued | QueueState::Paused | QueueState::Failed
        )
    }
}

/// Ce que l'appelant doit faire après une demande de pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseOutcome {
    /// L'entrée était active : elle passe en « pausing » et la boutique doit
    /// être annulée ; la fin de l'installation la basculera en pause.
    CancelRunning,
    /// L'entrée en attente ou en échec est maintenant en pause.
    Paused,
    /// Entrée absente ou déjà terminée : rien à faire.
    Unchanged,
}

/// Résultat de l'annulation d'une entrée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// L'entrée active est retirée : le téléchargement doit être annulé.
    CancelledRunning,
    /// L'entrée en attente est retirée.
    Removed,
    /// Aucune entrée pour cette clé.
    Missing,
}

/// État final d'une entrée à la fin d'une installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishOutcome {
    Done,
    Paused,
    Failed,
}

/// La file complète. L'ordre du vecteur suit l'ajout des entrées ; la
/// sélection du prochain travail trie par priorité puis par ancienneté.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DownloadQueue {
    entries: Vec<QueueEntry>,
}

impl DownloadQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[QueueEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entrée portant la clé donnée, si elle existe.
    pub fn get(&self, provider: Provider, product_id: &str) -> Option<&QueueEntry> {
        self.entries
            .iter()
            .find(|entry| entry.provider == provider && entry.product_id == product_id)
    }

    pub fn state(&self, provider: Provider, product_id: &str) -> Option<QueueState> {
        self.get(provider, product_id).map(|entry| entry.state)
    }

    fn index_of(&self, provider: Provider, product_id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.provider == provider && entry.product_id == product_id)
    }

    /// Entrée qui occupe l'unique créneau de téléchargement.
    pub fn active(&self) -> Option<&QueueEntry> {
        self.entries.iter().find(|entry| entry.is_active())
    }

    /// Un téléchargement est actif ou sur le point de l'être.
    pub fn is_busy(&self) -> bool {
        self.active().is_some()
    }

    /// Du travail attend ou tourne (en attente, actif ou en cours de pause),
    /// comme le point de l'onglet Téléchargements de l'ancienne interface.
    pub fn has_active_work(&self) -> bool {
        self.entries.iter().any(|entry| {
            matches!(
                entry.state,
                QueueState::Queued | QueueState::Running | QueueState::Pausing
            )
        })
    }

    /// Des entrées restent à traiter (en attente, actives ou en pause).
    pub fn has_pending(&self) -> bool {
        self.entries.iter().any(|entry| {
            matches!(
                entry.state,
                QueueState::Queued | QueueState::Running | QueueState::Pausing | QueueState::Paused
            )
        })
    }

    /// Ajoute une entrée, ou fusionne avec l'entrée existante de même clé.
    ///
    /// Comme dans l'ancienne version : réinstaller ou mettre à jour un jeu
    /// déjà terminé le remet en attente, sauf s'il est déjà actif. La priorité
    /// et la date d'ajout d'origine sont conservées.
    pub fn enqueue(&mut self, entry: QueueEntry) -> bool {
        if entry.product_id.trim().is_empty() {
            return false;
        }
        let mut entry = entry;
        entry.priority = clamp_priority(entry.priority);
        entry.error.clear();
        if let Some(existing) = self.entries.iter_mut().find(|existing| {
            existing.provider == entry.provider && existing.product_id == entry.product_id
        }) {
            if !entry.title.trim().is_empty() {
                existing.title = entry.title;
            }
            if entry.destination.is_some() {
                existing.destination = entry.destination;
            }
            if entry.steam_app_id.is_some() {
                existing.steam_app_id = entry.steam_app_id;
            }
            existing.update = entry.update;
            existing.repair = entry.repair;
            if entry.language.is_some() {
                existing.language = entry.language;
            }
            if entry.dlcs.is_some() {
                existing.dlcs = entry.dlcs;
            }
            if !existing.is_active() {
                existing.state = QueueState::Queued;
            }
            existing.error.clear();
            return false;
        }
        if entry.title.trim().is_empty() {
            entry.title = entry.product_id.clone();
        }
        if entry.state != QueueState::Queued {
            // Une nouvelle entrée entre toujours en attente.
            entry.state = QueueState::Queued;
            entry.started_at = None;
        }
        self.entries.push(entry);
        true
    }

    /// Démarre l'entrée en attente la plus prioritaire (puis la plus
    /// ancienne) si aucun téléchargement n'est actif.
    pub fn start_next(&mut self, now: i64) -> Option<QueueEntry> {
        if self.is_busy() {
            return None;
        }
        let mut best: Option<usize> = None;
        for (index, entry) in self.entries.iter().enumerate() {
            if entry.state != QueueState::Queued {
                continue;
            }
            best = match best {
                None => Some(index),
                Some(current) => {
                    let other = &self.entries[current];
                    if entry.priority > other.priority
                        || (entry.priority == other.priority && entry.added_at < other.added_at)
                    {
                        Some(index)
                    } else {
                        Some(current)
                    }
                }
            };
        }
        let index = best?;
        let entry = &mut self.entries[index];
        entry.state = QueueState::Running;
        entry.started_at = Some(now);
        entry.error.clear();
        Some(entry.clone())
    }

    /// Met une entrée en pause. Une entrée active passe par « pausing » pour
    /// que la fin de l'annulation la range en pause sans erreur.
    pub fn pause(&mut self, provider: Provider, product_id: &str) -> PauseOutcome {
        let Some(index) = self.index_of(provider, product_id) else {
            return PauseOutcome::Unchanged;
        };
        let entry = &mut self.entries[index];
        match entry.state {
            QueueState::Running => {
                entry.state = QueueState::Pausing;
                PauseOutcome::CancelRunning
            }
            QueueState::Queued | QueueState::Failed => {
                entry.state = QueueState::Paused;
                entry.error.clear();
                PauseOutcome::Paused
            }
            _ => PauseOutcome::Unchanged,
        }
    }

    /// Remet en attente une entrée en pause ou en échec (bouton Reprendre ou
    /// Réessayer).
    pub fn resume(&mut self, provider: Provider, product_id: &str) -> bool {
        let Some(index) = self.index_of(provider, product_id) else {
            return false;
        };
        let entry = &mut self.entries[index];
        if matches!(entry.state, QueueState::Paused | QueueState::Failed) {
            entry.state = QueueState::Queued;
            entry.error.clear();
            true
        } else {
            false
        }
    }

    /// Retire une entrée. Une entrée active doit aussi être annulée côté
    /// boutique.
    pub fn cancel(&mut self, provider: Provider, product_id: &str) -> CancelOutcome {
        let Some(index) = self.index_of(provider, product_id) else {
            return CancelOutcome::Missing;
        };
        let was_active = self.entries[index].is_active();
        self.entries.remove(index);
        if was_active {
            CancelOutcome::CancelledRunning
        } else {
            CancelOutcome::Removed
        }
    }

    /// Change la priorité de l'entrée, bornée à [-10, 10]. Renvoie la nouvelle
    /// valeur, ou `None` si l'entrée n'existe pas.
    pub fn bump(&mut self, provider: Provider, product_id: &str, delta: i32) -> Option<i32> {
        let index = self.index_of(provider, product_id)?;
        let entry = &mut self.entries[index];
        entry.priority = clamp_priority(entry.priority.saturating_add(delta));
        Some(entry.priority)
    }

    /// Oublie les entrées terminées. Renvoie `true` si la file a changé.
    pub fn clear_done(&mut self) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.state != QueueState::Done);
        self.entries.len() != before
    }

    /// Ferme uniquement la ligne terminée demandée.
    pub fn dismiss(&mut self, provider: Provider, product_id: &str) -> bool {
        let Some(index) = self.index_of(provider, product_id) else {
            return false;
        };
        if self.entries[index].state != QueueState::Done {
            return false;
        }
        self.entries.remove(index);
        true
    }

    /// Au démarrage : une entrée restée « running » (fermeture brutale pendant
    /// le téléchargement) repart en attente. Une entrée « pausing » avait été
    /// mise en pause par l'utilisateur : elle devient « paused » et ne repart
    /// pas toute seule. Renvoie `true` si une entrée a été corrigée.
    pub fn resume_after_restart(&mut self) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            match entry.state {
                QueueState::Running => {
                    entry.state = QueueState::Queued;
                    entry.started_at = None;
                    changed = true;
                }
                QueueState::Pausing => {
                    entry.state = QueueState::Paused;
                    entry.started_at = None;
                    entry.error.clear();
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }

    /// Applique la fin d'une installation à l'entrée correspondante.
    /// Renvoie `None` si l'entrée a été retirée entre-temps (annulation).
    pub fn finish(
        &mut self,
        provider: Provider,
        product_id: &str,
        result: Result<(), String>,
    ) -> Option<FinishOutcome> {
        let index = self.index_of(provider, product_id)?;
        let entry = &mut self.entries[index];
        if !entry.is_active() {
            return None;
        }
        let outcome = match result {
            Ok(()) => {
                entry.state = QueueState::Done;
                entry.error.clear();
                FinishOutcome::Done
            }
            Err(error) => {
                if entry.state == QueueState::Pausing {
                    entry.state = QueueState::Paused;
                    entry.error.clear();
                    FinishOutcome::Paused
                } else {
                    entry.state = QueueState::Failed;
                    entry.error = error;
                    FinishOutcome::Failed
                }
            }
        };
        Some(outcome)
    }

    // -----------------------------------------------------------------------
    // Persistance
    // -----------------------------------------------------------------------

    /// Chemin du fichier de file : `<données>/downloads-queue.json`.
    pub fn path() -> PathBuf {
        config::data_dir().join(FILE_NAME)
    }

    /// Charge la file enregistrée. Fichier absent ou illisible : file vide.
    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(metadata) = fs::metadata(path) else {
            return Self::new();
        };
        if !metadata.is_file() || metadata.len() > MAX_QUEUE_BYTES {
            return Self::new();
        }
        let Ok(text) = fs::read_to_string(path) else {
            return Self::new();
        };
        let Ok(entries) = serde_json::from_str::<Vec<QueueEntry>>(&text) else {
            return Self::new();
        };
        let entries = entries
            .into_iter()
            .filter(|entry| !entry.product_id.trim().is_empty())
            .map(|mut entry| {
                entry.priority = clamp_priority(entry.priority);
                entry
            })
            .collect();
        Self { entries }
    }

    /// Enregistre la file (écriture atomique via un fichier temporaire).
    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "File de téléchargements non enregistrée ({} : {error})",
                    parent.display()
                )
            })?;
        }
        let mut body = serde_json::to_string_pretty(&self.entries)
            .map_err(|error| format!("File de téléchargements non enregistrée : {error}"))?;
        body.push('\n');
        if body.len() as u64 > MAX_QUEUE_BYTES {
            return Err(format!(
                "File de téléchargements trop volumineuse ({} octets, maximum {MAX_QUEUE_BYTES}) : enregistrement refusé",
                body.len()
            ));
        }
        // Fichier temporaire unique, écriture complète, `fsync`, puis renommage
        // atomique : une coupure ne laisse jamais un fichier de file à moitié
        // écrit, et deux enregistrements simultanés ne partagent pas le même
        // temporaire.
        let mut tmp_name = path
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_else(|| "downloads-queue.json".into());
        tmp_name.push(format!(".tmp-{}-{}", std::process::id(), config::new_id()));
        let tmp = path.with_file_name(tmp_name);
        let result = (|| -> Result<(), String> {
            use std::io::Write as _;
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            let mut file = options
                .open(&tmp)
                .map_err(|error| format!("File de téléchargements non enregistrée : {error}"))?;
            file.write_all(body.as_bytes())
                .map_err(|error| format!("File de téléchargements non enregistrée : {error}"))?;
            file.sync_all()
                .map_err(|error| format!("File de téléchargements non enregistrée : {error}"))?;
            drop(file);
            fs::rename(&tmp, path)
                .map_err(|error| format!("File de téléchargements non enregistrée : {error}"))?;
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                && let Ok(directory) = fs::File::open(parent)
            {
                let _ = directory.sync_all();
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}

/// Borne une priorité aux limites de l'interface.
pub fn clamp_priority(value: i32) -> i32 {
    value.clamp(PRIORITY_MIN, PRIORITY_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!(
                "quark-queue-{label}-{}-{nanos}",
                std::process::id()
            ))
            .join(FILE_NAME)
    }

    fn entry(provider: Provider, product_id: &str, title: &str) -> QueueEntry {
        QueueEntry {
            provider,
            product_id: product_id.to_string(),
            title: title.to_string(),
            destination: None,
            steam_app_id: None,
            update: false,
            repair: false,
            language: None,
            dlcs: None,
            priority: 0,
            state: QueueState::Queued,
            error: String::new(),
            added_at: 0,
            started_at: None,
        }
    }

    #[test]
    fn enqueue_fusionne_et_reinitialise_comme_tauri() {
        let mut queue = DownloadQueue::new();
        let mut first = entry(Provider::Gog, "123", "Jeu GOG");
        first.priority = 4;
        first.added_at = 100;
        first.destination = Some("/games".to_string());
        first.dlcs = Some(vec!["dlc1".to_string()]);
        first.state = QueueState::Done;
        assert!(queue.enqueue(first));
        // Fusion : la priorité et la date d'ajout restent, l'état repart.
        let mut again = entry(Provider::Gog, "123", "Jeu GOG renommé");
        again.update = true;
        again.language = Some("fr-FR".to_string());
        again.dlcs = Some(Vec::new());
        again.added_at = 999;
        assert!(!queue.enqueue(again));
        assert_eq!(queue.len(), 1);
        let stored = queue.get(Provider::Gog, "123").expect("entrée");
        assert_eq!(stored.title, "Jeu GOG renommé");
        assert_eq!(stored.priority, 4);
        assert_eq!(stored.added_at, 100);
        assert_eq!(stored.state, QueueState::Queued);
        assert!(stored.update);
        assert_eq!(stored.language.as_deref(), Some("fr-FR"));
        assert_eq!(stored.dlcs, Some(Vec::new()));
        assert_eq!(stored.destination.as_deref(), Some("/games"));
        assert!(stored.error.is_empty());
    }

    #[test]
    fn enqueue_ne_touche_pas_une_entree_active() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Epic, "abc", "Epic"));
        let started = queue.start_next(10).expect("démarrage");
        assert_eq!(started.state, QueueState::Running);
        let mut again = entry(Provider::Epic, "abc", "Epic");
        again.repair = true;
        queue.enqueue(again);
        let stored = queue.get(Provider::Epic, "abc").expect("entrée");
        assert_eq!(stored.state, QueueState::Running);
        assert!(stored.repair);
        assert!(!queue.enqueue(entry(Provider::Epic, "  ", "vide")));
    }

    #[test]
    fn priorite_puis_anciennete_choisit_le_prochain() {
        let mut queue = DownloadQueue::new();
        let mut a = entry(Provider::Gog, "a", "A");
        a.added_at = 30;
        let mut b = entry(Provider::Gog, "b", "B");
        b.added_at = 10;
        let mut c = entry(Provider::Gog, "c", "C");
        c.added_at = 20;
        c.priority = 2;
        let mut d = entry(Provider::Gog, "d", "D");
        d.added_at = 5;
        d.priority = 2;
        queue.enqueue(a);
        queue.enqueue(b);
        queue.enqueue(c);
        queue.enqueue(d);
        assert_eq!(queue.start_next(1).expect("1").product_id, "d");
        // Un seul téléchargement à la fois.
        assert!(queue.start_next(1).is_none());
        queue.finish(Provider::Gog, "d", Ok(())).expect("fin");
        assert_eq!(queue.start_next(2).expect("2").product_id, "c");
        queue.finish(Provider::Gog, "c", Ok(())).expect("fin");
        assert_eq!(queue.start_next(3).expect("3").product_id, "b");
        queue.finish(Provider::Gog, "b", Ok(())).expect("fin");
        assert_eq!(queue.start_next(4).expect("4").product_id, "a");
        assert_eq!(
            queue.get(Provider::Gog, "a").and_then(|e| e.started_at),
            Some(4)
        );
    }

    #[test]
    fn pause_active_passe_par_pausing_puis_paused() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Epic, "jeu", "Jeu"));
        assert!(queue.has_active_work());
        queue.start_next(1).expect("démarrage");
        assert_eq!(
            queue.pause(Provider::Epic, "jeu"),
            PauseOutcome::CancelRunning
        );
        assert_eq!(
            queue.state(Provider::Epic, "jeu"),
            Some(QueueState::Pausing)
        );
        assert!(queue.has_active_work());
        let outcome = queue
            .finish(Provider::Epic, "jeu", Err("annulé".to_string()))
            .expect("fin");
        assert_eq!(outcome, FinishOutcome::Paused);
        let stored = queue.get(Provider::Epic, "jeu").expect("entrée");
        assert_eq!(stored.state, QueueState::Paused);
        assert!(stored.error.is_empty());
        assert!(!queue.is_busy());
        assert!(!queue.has_active_work());
    }

    #[test]
    fn pause_entree_en_attente_ou_en_echec() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Epic, "jeu", "Jeu"));
        assert_eq!(queue.pause(Provider::Epic, "jeu"), PauseOutcome::Paused);
        assert_eq!(queue.state(Provider::Epic, "jeu"), Some(QueueState::Paused));
        // Reprendre remet en attente et efface l'erreur.
        assert!(queue.resume(Provider::Epic, "jeu"));
        assert_eq!(queue.state(Provider::Epic, "jeu"), Some(QueueState::Queued));
        // Échec : l'entrée garde l'erreur, réessayer la remet en attente.
        queue.start_next(1).expect("démarrage");
        let outcome = queue
            .finish(Provider::Epic, "jeu", Err("disque plein".to_string()))
            .expect("fin");
        assert_eq!(outcome, FinishOutcome::Failed);
        let stored = queue.get(Provider::Epic, "jeu").expect("entrée");
        assert_eq!(stored.state, QueueState::Failed);
        assert_eq!(stored.error, "disque plein");
        assert_eq!(queue.pause(Provider::Epic, "jeu"), PauseOutcome::Paused);
        assert_eq!(queue.state(Provider::Epic, "jeu"), Some(QueueState::Paused));
        assert!(queue.resume(Provider::Epic, "jeu"));
        assert!(
            queue
                .get(Provider::Epic, "jeu")
                .is_some_and(|e| e.error.is_empty())
        );
        assert!(!queue.resume(Provider::Epic, "jeu"));
        assert_eq!(
            queue.pause(Provider::Epic, "absent"),
            PauseOutcome::Unchanged
        );
    }

    #[test]
    fn annulation_retire_et_signale_le_telechargement_actif() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Gog, "actif", "Actif"));
        queue.enqueue(entry(Provider::Gog, "attente", "Attente"));
        queue.start_next(1).expect("démarrage");
        assert_eq!(
            queue.cancel(Provider::Gog, "attente"),
            CancelOutcome::Removed
        );
        assert_eq!(
            queue.cancel(Provider::Gog, "actif"),
            CancelOutcome::CancelledRunning
        );
        assert_eq!(queue.cancel(Provider::Gog, "actif"), CancelOutcome::Missing);
        assert!(queue.is_empty());
        // La fin tardive d'une entrée annulée est ignorée.
        assert!(
            queue
                .finish(Provider::Gog, "actif", Err("annulé".to_string()))
                .is_none()
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn priorites_bornees_et_nettoyage() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Itch, "jeu", "Jeu"));
        assert_eq!(queue.bump(Provider::Itch, "jeu", 1), Some(1));
        for _ in 0..20 {
            queue.bump(Provider::Itch, "jeu", 1);
        }
        assert_eq!(queue.bump(Provider::Itch, "jeu", 0), Some(PRIORITY_MAX));
        for _ in 0..30 {
            queue.bump(Provider::Itch, "jeu", -1);
        }
        assert_eq!(queue.bump(Provider::Itch, "jeu", 0), Some(PRIORITY_MIN));
        assert_eq!(queue.bump(Provider::Itch, "absent", 1), None);
        let mut neg = entry(Provider::Itch, "neg", "Négatif");
        neg.priority = -42;
        queue.enqueue(neg);
        assert_eq!(
            queue.get(Provider::Itch, "neg").map(|e| e.priority),
            Some(PRIORITY_MIN)
        );
    }

    #[test]
    fn clear_done_et_dismiss_respectent_les_etats() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Epic, "a", "A"));
        queue.enqueue(entry(Provider::Epic, "b", "B"));
        queue.start_next(1).expect("démarrage");
        queue.finish(Provider::Epic, "a", Ok(())).expect("fin");
        assert!(!queue.dismiss(Provider::Epic, "b"));
        assert!(queue.dismiss(Provider::Epic, "a"));
        assert_eq!(queue.len(), 1);
        queue.start_next(2).expect("démarrage");
        queue.finish(Provider::Epic, "b", Ok(())).expect("fin");
        queue.enqueue(entry(Provider::Gog, "c", "C"));
        assert!(queue.clear_done());
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.entries()[0].product_id, "c");
        assert!(!queue.clear_done());
    }

    #[test]
    fn reprise_apres_redemarrage() {
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Gog, "a", "A"));
        queue.enqueue(entry(Provider::Gog, "b", "B"));
        queue.start_next(1).expect("démarrage");
        queue.pause(Provider::Gog, "a");
        let mut c = entry(Provider::Gog, "c", "C");
        c.state = QueueState::Paused;
        let mut entries = queue.entries().to_vec();
        entries.push(c);
        // État laissé par une fermeture brutale : une entrée « pausing »
        // (pause demandée par l'utilisateur) et une entrée « running ».
        entries[0].state = QueueState::Pausing;
        entries[1].state = QueueState::Running;
        entries[1].started_at = Some(5);
        let mut loaded = DownloadQueue { entries };
        assert!(loaded.resume_after_restart());
        // La pause demandée est respectée : l'entrée reste en pause et ne
        // repart pas au redémarrage.
        assert_eq!(loaded.state(Provider::Gog, "a"), Some(QueueState::Paused));
        assert!(
            loaded
                .get(Provider::Gog, "a")
                .is_some_and(|e| e.started_at.is_none())
        );
        // Seul le téléchargement interrompu en pleine course repart.
        assert_eq!(loaded.state(Provider::Gog, "b"), Some(QueueState::Queued));
        assert!(
            loaded
                .get(Provider::Gog, "b")
                .is_some_and(|e| e.started_at.is_none())
        );
        assert_eq!(loaded.state(Provider::Gog, "c"), Some(QueueState::Paused));
        assert!(!loaded.resume_after_restart());
        let next = loaded.start_next(10).expect("entrée interrompue");
        assert_eq!(next.product_id, "b");
        assert_eq!(loaded.state(Provider::Gog, "a"), Some(QueueState::Paused));
    }

    #[test]
    fn enregistrement_atomique_et_fichier_trop_gros_ignore() {
        let path = temp_path("atomique");
        let mut queue = DownloadQueue::new();
        queue.enqueue(entry(Provider::Gog, "a", "A"));
        queue.save_to(&path).expect("enregistrement");
        assert!(path.is_file());
        let leftovers: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.trim_end().ends_with(']'));
        // Un fichier creux au-delà du plafond est ignoré sans être lu.
        let huge = path.with_file_name("huge.json");
        let file = fs::File::create(&huge).unwrap();
        file.set_len(MAX_QUEUE_BYTES + 1).unwrap();
        drop(file);
        assert!(DownloadQueue::load_from(&huge).is_empty());
        // Un enregistrement qui dépasse le plafond est refusé, l'ancien
        // fichier reste intact.
        let before = fs::read(&path).unwrap();
        let mut bloated = DownloadQueue::new();
        for index in 0..40_000 {
            bloated.enqueue(entry(
                Provider::Gog,
                &format!("jeu-{index}-{}", "x".repeat(250)),
                "Titre",
            ));
        }
        assert!(bloated.save_to(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        let _ = fs::remove_dir_all(path.parent().expect("dossier"));
    }

    #[test]
    fn persistance_aller_retour_et_fichier_abime() {
        let path = temp_path("roundtrip");
        let mut queue = DownloadQueue::new();
        let mut item = entry(Provider::Epic, "produit", "Mon jeu");
        item.destination = Some("/jeux".to_string());
        item.steam_app_id = Some(42);
        item.language = Some("fr".to_string());
        item.dlcs = Some(vec!["d1".to_string(), "d2".to_string()]);
        item.priority = 7;
        item.added_at = 1_700_000_000;
        queue.enqueue(item);
        queue.save_to(&path).expect("enregistrement");
        assert!(path.is_file());
        let tmp = path.with_file_name(format!("{FILE_NAME}.tmp"));
        assert!(!tmp.exists());
        let loaded = DownloadQueue::load_from(&path);
        assert_eq!(loaded, queue);
        // Le format est un tableau JSON lisible, comme l'ancienne version.
        let raw = fs::read_to_string(&path).expect("lecture");
        assert!(raw.trim_start().starts_with('['));
        assert!(raw.contains("\"product_id\": \"produit\""));
        assert!(raw.ends_with('\n'));

        // Fichier corrompu ou entrées sans identifiant : file vide ou filtrée.
        fs::write(&path, "{pas du json").expect("écriture");
        assert!(DownloadQueue::load_from(&path).is_empty());
        fs::write(
            &path,
            r#"[{"provider":"gog","product_id":"","title":"vide","state":"queued"},
                {"provider":"gog","product_id":"ok","title":"ok","state":"paused","priority":99}]"#,
        )
        .expect("écriture");
        let filtered = DownloadQueue::load_from(&path);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered.entries()[0].product_id, "ok");
        assert_eq!(filtered.entries()[0].priority, PRIORITY_MAX);
        assert_eq!(filtered.entries()[0].title, "ok");
        assert!(DownloadQueue::load_from(&path.with_extension("absent")).is_empty());
        let _ = fs::remove_dir_all(path.parent().expect("dossier"));
    }

    #[test]
    fn cles_et_predicats() {
        assert_eq!(entry_key(Provider::Steam, "10"), "steam:10");
        assert_eq!(entry_key(Provider::Gog, "abc"), "gog:abc");
        let mut e = entry(Provider::Steam, "10", "");
        assert_eq!(e.key(), "steam:10");
        assert!(e.is_waiting());
        e.state = QueueState::Running;
        assert!(e.is_active());
        assert!(!e.is_waiting());
        e.state = QueueState::Done;
        assert!(!e.is_active());
        assert!(!e.is_waiting());
    }
}
