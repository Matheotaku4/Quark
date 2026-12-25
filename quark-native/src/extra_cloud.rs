//! Sauvegardes cloud (Epic/GOG) : synchronisation, conflits, journal,
//! instantanés restaurables et hooks de lancement / fin de session.
//!
//! Chaque tâche s'exécute dans un fil et renvoie un [`CloudEvent`] au fil
//! d'interface via `Jobs::send_extra`. Les hooks synchrones (`prelaunch_sync`)
//! et les hooks de fond (`after_session`, `sync_after_install`) reprennent le
//! comportement de l'ancien backend Tauri.

#![allow(dead_code)]

use crate::backend::Jobs;
use quark::config::{self, Library};
use quark::disk::format_bytes;
use quark::providers::{
    cloud_saves, epic_bridge,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
};
use std::path::{Path, PathBuf};
use std::thread;

/// Résultat d'une synchronisation cloud manuelle ou d'une résolution de
/// conflit. `snapshot` est le chemin de l'instantané adopté, quand il existe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudSyncOutcome {
    pub message: String,
    pub timestamp: Option<i64>,
    pub snapshot: Option<String>,
}

/// Résultat de la restauration d'un instantané local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudSnapshotRestoreOutcome {
    pub restored_from: String,
    pub snapshot: Option<String>,
    pub message: String,
}

/// Paramètres d'une synchronisation pour un jeu lié à une installation de
/// boutique vérifiée. Construit par [`cloud_job`] depuis la bibliothèque.
#[derive(Debug, Clone)]
pub struct CloudJob {
    pub record: ProviderGame,
    pub game_name: String,
    pub save_path: Option<PathBuf>,
    pub timestamp: Option<i64>,
    pub wine_prefix: Option<PathBuf>,
}

/// Événements renvoyés au fil d'interface.
///
/// `SyncDone`, `ConflictResolved`, `Journal`, `Snapshots` et `SnapshotRestored`
/// répondent aux commandes manuelles. `BackgroundSync` signale une synchro de
/// fond (après session ou après installation) : succès silencieux, erreur à
/// afficher, et `err.contains("conflit")` pour ouvrir la résolution de conflit.
/// `Notice` transporte un message d'avis (par exemple sauvegarde de secours
/// impossible).
pub enum CloudEvent {
    SyncDone {
        game_id: String,
        result: Result<CloudSyncOutcome, String>,
    },
    ConflictResolved {
        game_id: String,
        result: Result<CloudSyncOutcome, String>,
    },
    Journal {
        game_id: String,
        entries: Vec<cloud_saves::JournalEntry>,
    },
    Snapshots {
        game_id: String,
        snapshots: Vec<cloud_saves::SaveSnapshot>,
    },
    SnapshotRestored {
        game_id: String,
        result: Result<CloudSnapshotRestoreOutcome, String>,
    },
    BackgroundSync {
        game_id: String,
        result: Result<CloudSyncOutcome, String>,
    },
    Notice {
        message: String,
        error: bool,
    },
}

// ---------------------------------------------------------------------------
// Aides internes (mêmes règles que l'ancien backend Tauri)
// ---------------------------------------------------------------------------

fn provider_slug(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "steam",
        Provider::Epic => "epic",
        Provider::Gog => "gog",
        Provider::Itch => "itch",
    }
}

/// Ajoute une ligne au journal cloud. Le journal ne doit jamais faire échouer
/// une synchronisation : son erreur d'écriture est ignorée.
fn record_cloud_journal(
    game_id: &str,
    game_name: &str,
    provider: Provider,
    message: &str,
    outcome: &str,
    snapshot: Option<&Path>,
    demo: bool,
) {
    if demo {
        return;
    }
    let entry = cloud_saves::JournalEntry {
        id: String::new(),
        game_id: game_id.to_string(),
        game_name: game_name.to_string(),
        provider: provider_slug(provider).to_string(),
        message: message.to_string(),
        outcome: outcome.to_string(),
        at: config::now_ts(),
        snapshot: snapshot.map(|path| path.display().to_string()),
    };
    let _ = cloud_saves::append_journal(&entry);
}

fn cloud_outcome(error: &str) -> &'static str {
    if error.contains("conflit") {
        "conflict"
    } else {
        "error"
    }
}

/// Range la sauvegarde retournée par une boutique dans le magasin
/// d'instantanés du jeu, pour qu'elle soit listée et restaurable. En cas
/// d'échec de copie, le chemin d'origine reste utilisable.
fn adopt_cloud_snapshot(game_id: &str, snapshot: Option<&Path>, demo: bool) -> Option<PathBuf> {
    let snapshot = snapshot?;
    if demo {
        return Some(snapshot.to_path_buf());
    }
    Some(cloud_saves::import_snapshot(game_id, snapshot).unwrap_or_else(|_| snapshot.to_path_buf()))
}

/// Résout le dossier de sauvegarde quand la boutique ne le connaît pas : Epic
/// publie le dossier de ses jeux, résolu par epicdl avec le préfixe.
fn cloud_save_path(
    record: &ProviderGame,
    save_path: Option<PathBuf>,
    wine_prefix: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    if save_path.is_some() || record.key.provider != Provider::Epic {
        return Ok(save_path);
    }
    let path = epic_bridge::save_target_path(&record.key.product_id, wine_prefix)
        .map_err(|error| format!("Dossier de sauvegarde Epic introuvable : {error}"))?;
    Ok(Some(path))
}

/// Cible locale d'une restauration : le dossier choisi pour le jeu, sinon pour
/// Epic le dossier publié par la boutique, résolu par epicdl.
fn restore_target_path(
    provider: Provider,
    save_path: Option<PathBuf>,
    epic_target: Option<PathBuf>,
) -> Result<PathBuf, String> {
    if let Some(path) = save_path {
        return Ok(path);
    }
    if provider == Provider::Epic {
        return epic_target.ok_or_else(|| {
            "Dossier de sauvegarde Epic introuvable pour restaurer cet instantané.".to_string()
        });
    }
    Err(
        "Choisis d'abord un dossier de sauvegarde pour ce jeu avant de restaurer un instantané."
            .to_string(),
    )
}

/// Instantané local d'un dossier GOG avant une synchro qui peut télécharger.
/// Un dossier existant sans instantané valide bloque la synchro : aucune copie
/// locale ne doit être remplacée sans sauvegarde préalable.
fn gog_pre_snapshot(
    provider: Provider,
    save_path: Option<&Path>,
    game_id: &str,
) -> Result<Option<PathBuf>, String> {
    if provider != Provider::Gog {
        return Ok(None);
    }
    let Some(path) = save_path.filter(|path| path.is_absolute() && path.is_dir()) else {
        return Ok(None);
    };
    cloud_saves::snapshot_save_folder(path, game_id)
        .map(Some)
        .map_err(|error| format!("instantané de sauvegarde GOG impossible : {error}"))
}

fn skip_epic_prelaunch(
    provider: Provider,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
) -> bool {
    if provider != Provider::Epic || save_path.is_some() {
        return false;
    }
    let Some(prefix) = wine_prefix else {
        return true;
    };
    !cloud_saves::wine_prefix_env_path(prefix)
        .join("user.reg")
        .is_file()
}

fn needs_prefix_for_cloud_sync(
    provider: Provider,
    cloud_saves_enabled: bool,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
) -> bool {
    if provider != Provider::Epic || !cloud_saves_enabled || save_path.is_some() {
        return false;
    }
    let Some(prefix) = wine_prefix else {
        return false;
    };
    !cloud_saves::wine_prefix_env_path(prefix)
        .join("user.reg")
        .is_file()
}

/// Enregistrement de boutique de l'installation active lié à ce jeu Quark.
fn provider_record(library: &Library, game_id: &str) -> Option<ProviderGame> {
    library
        .provider_library
        .games
        .iter()
        .find(|record| {
            record.quark_game_id.as_deref() == Some(game_id)
                && record.install_state == InstallState::Installed
                && record
                    .install_path
                    .as_ref()
                    .is_some_and(|path| path.is_dir())
        })
        .cloned()
}

/// Construit les paramètres cloud d'un jeu lié à une installation de boutique
/// vérifiée : enregistrement, nom affiché, dossier de sauvegarde, horodatage
/// GOG et préfixe Wine. À appeler dans le fil d'interface, puis à passer à
/// [`Jobs::cloud_sync`] ou [`Jobs::cloud_conflict_resolve`].
pub fn cloud_job(library: &Library, id: &str) -> Option<CloudJob> {
    let record = provider_record(library, id)?;
    let game_name = library
        .get(id)
        .map(|game| game.name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| record.key.product_id.clone());
    let save_path = cloud_saves::save_path_for(library.get(id), &record);
    let timestamp = library
        .installation_for_provider(id, &record.key)
        .and_then(|installation| installation.save_sync_ts);
    let wine_prefix = library
        .get(id)
        .map(|game| game.wine_prefix_path(&library.settings));
    Some(CloudJob {
        record,
        game_name,
        save_path,
        timestamp,
        wine_prefix,
    })
}

// ---------------------------------------------------------------------------
// Mises à jour de la bibliothèque (fil d'interface)
// ---------------------------------------------------------------------------

/// Met à jour l'installation après une synchro réussie : date de dernière
/// synchro et, si le rapport en fournit une, horodatage GOG. Renvoie vrai
/// quand l'installation a été trouvée et modifiée (l'appelant marque la
/// bibliothèque modifiée et l'enregistre).
pub fn apply_sync_success(
    library: &mut Library,
    game_id: &str,
    key: &ProviderGameKey,
    timestamp: Option<i64>,
) -> bool {
    let Some(installation) = library.installation_for_provider_mut(game_id, key) else {
        return false;
    };
    installation.last_synced = Some(config::now_ts());
    if let Some(timestamp) = timestamp {
        installation.save_sync_ts = Some(timestamp);
    }
    true
}

/// Met à jour l'installation après la restauration d'un instantané : date de
/// dernière synchro et remise à zéro de la base de comparaison GOG.
pub fn apply_snapshot_restored(
    library: &mut Library,
    game_id: &str,
    key: &ProviderGameKey,
) -> bool {
    let Some(installation) = library.installation_for_provider_mut(game_id, key) else {
        return false;
    };
    installation.last_synced = Some(config::now_ts());
    installation.save_sync_ts = None;
    true
}

// ---------------------------------------------------------------------------
// Exécution des synchronisations (fils de fond)
// ---------------------------------------------------------------------------

/// Synchronisation bidirectionnelle avec instantané GOG préalable, adoption de
/// l'instantané et journalisation. Sert à la commande manuelle et aux synchros
/// de fond (après session / après installation).
fn run_manual_sync(game_id: &str, job: &CloudJob, demo: bool) -> Result<CloudSyncOutcome, String> {
    let provider = job.record.key.provider;
    let local_snapshot = match gog_pre_snapshot(provider, job.save_path.as_deref(), game_id) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            record_cloud_journal(
                game_id,
                &job.game_name,
                provider,
                &error,
                cloud_outcome(&error),
                None,
                demo,
            );
            return Err(error);
        }
    };
    let result = cloud_saves::sync(
        &job.record,
        job.save_path.as_deref(),
        job.timestamp,
        job.wine_prefix.as_deref(),
        cloud_saves::SyncDirection::Both,
    );
    match result {
        Ok(result) => {
            let raw_snapshot = local_snapshot.or(result.snapshot.clone());
            let snapshot = adopt_cloud_snapshot(game_id, raw_snapshot.as_deref(), demo);
            record_cloud_journal(
                game_id,
                &job.game_name,
                provider,
                &result.message,
                "ok",
                snapshot.as_deref(),
                demo,
            );
            Ok(CloudSyncOutcome {
                message: result.message,
                timestamp: result.timestamp,
                snapshot: snapshot.map(|path| path.display().to_string()),
            })
        }
        Err(error) => {
            record_cloud_journal(
                game_id,
                &job.game_name,
                provider,
                &error,
                cloud_outcome(&error),
                local_snapshot.as_deref(),
                demo,
            );
            Err(error)
        }
    }
}

/// Résolution d'un conflit cloud. `local` force l'envoi de la copie locale,
/// `cloud` force la descente du cloud, `both` conserve la copie locale dans un
/// instantané puis applique le cloud. Un instantané local est toujours pris
/// avant d'écraser quoi que ce soit.
fn run_conflict_resolve(
    game_id: &str,
    job: &CloudJob,
    choice: &str,
    demo: bool,
) -> Result<CloudSyncOutcome, String> {
    let direction = match choice {
        "local" => cloud_saves::SyncDirection::UploadOnly,
        "cloud" | "both" => cloud_saves::SyncDirection::ForceDownload,
        _ => return Err("Choix de conflit inconnu.".to_string()),
    };
    let provider = job.record.key.provider;
    let result: Result<(cloud_saves::SyncReport, Option<PathBuf>), String> = (|| {
        let effective_path = cloud_save_path(
            &job.record,
            job.save_path.clone(),
            job.wine_prefix.as_deref(),
        )?;
        if effective_path.is_none() && provider != Provider::Epic {
            return Err("Choisis d'abord un dossier de sauvegarde pour ce jeu.".to_string());
        }
        // Un dossier Epic résolu peut ne pas encore exister : il n'y a alors
        // aucun fichier local à conserver avant la résolution.
        let local_snapshot = match effective_path.as_deref() {
            Some(path) if path.is_dir() || provider != Provider::Epic => {
                Some(cloud_saves::snapshot_save_folder(path, game_id)?)
            }
            _ => None,
        };
        let report = cloud_saves::sync(
            &job.record,
            effective_path.as_deref(),
            job.timestamp,
            job.wine_prefix.as_deref(),
            direction,
        )?;
        Ok((report, local_snapshot))
    })();
    let (result, local_snapshot) = match result {
        Ok(pair) => pair,
        Err(error) => {
            record_cloud_journal(
                game_id,
                &job.game_name,
                provider,
                &error,
                cloud_outcome(&error),
                None,
                demo,
            );
            return Err(error);
        }
    };
    let raw_snapshot = local_snapshot.or(result.snapshot.clone());
    let snapshot = adopt_cloud_snapshot(game_id, raw_snapshot.as_deref(), demo);
    record_cloud_journal(
        game_id,
        &job.game_name,
        provider,
        &result.message,
        "ok",
        snapshot.as_deref(),
        demo,
    );
    Ok(CloudSyncOutcome {
        message: result.message,
        timestamp: result.timestamp,
        snapshot: snapshot.map(|path| path.display().to_string()),
    })
}

/// Restaure un instantané local dans le dossier de sauvegarde du jeu. L'état
/// local courant est d'abord copié dans un nouvel instantané de sécurité.
fn run_snapshot_restore(
    game_id: &str,
    job: &CloudJob,
    snapshot_id: &str,
    demo: bool,
) -> Result<CloudSnapshotRestoreOutcome, String> {
    let provider = job.record.key.provider;
    let epic_target = if job.save_path.is_none() && provider == Provider::Epic {
        let resolved =
            epic_bridge::save_target_path(&job.record.key.product_id, job.wine_prefix.as_deref())
                .map_err(|error| format!("Dossier de sauvegarde Epic introuvable : {error}"))?;
        Some(resolved)
    } else {
        None
    };
    let path = restore_target_path(provider, job.save_path.clone(), epic_target)?;
    let safety = cloud_saves::restore_snapshot(game_id, snapshot_id, &path)?;
    let message = format!("Instantané restauré : {snapshot_id}");
    record_cloud_journal(
        game_id,
        &job.game_name,
        provider,
        &message,
        "ok",
        Some(&safety),
        demo,
    );
    Ok(CloudSnapshotRestoreOutcome {
        restored_from: snapshot_id.to_string(),
        snapshot: Some(safety.display().to_string()),
        message,
    })
}

/// Synchronisation de fond (après session ou après installation). Le résultat
/// part dans [`CloudEvent::BackgroundSync`] ; la journalisation est déjà faite
/// ici, et l'appelant met à jour l'installation sur succès.
fn spawn_background_sync(jobs: &Jobs, game_id: String, job: CloudJob) {
    if jobs.demo {
        return;
    }
    if cloud_saves::missing_save_path(job.record.key.provider, job.save_path.as_deref()) {
        return;
    }
    let demo = jobs.demo;
    let worker = jobs.clone();
    let _ = thread::Builder::new()
        .name("quark-cloud".to_string())
        .spawn(move || {
            let result = run_manual_sync(&game_id, &job, demo);
            worker.send_extra(CloudEvent::BackgroundSync { game_id, result });
        });
}

// ---------------------------------------------------------------------------
// Tâches exposées à l'interface (Jobs)
// ---------------------------------------------------------------------------

impl Jobs {
    /// Synchronisation cloud manuelle d'un jeu (Epic/GOG). Émet
    /// [`CloudEvent::SyncDone`].
    pub fn cloud_sync(&self, game_id: String, job: CloudJob) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let result = if demo {
                Err("La synchronisation cloud est désactivée en mode démonstration.".to_string())
            } else {
                run_manual_sync(&game_id, &job, demo)
            };
            jobs.send_extra(CloudEvent::SyncDone { game_id, result });
        });
    }

    /// Résout un conflit de sauvegarde cloud (`local`, `cloud` ou `both`).
    /// Émet [`CloudEvent::ConflictResolved`].
    pub fn cloud_conflict_resolve(&self, game_id: String, job: CloudJob, choice: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let result = if demo {
                Err("La synchronisation cloud est désactivée en mode démonstration.".to_string())
            } else {
                run_conflict_resolve(&game_id, &job, &choice, demo)
            };
            jobs.send_extra(CloudEvent::ConflictResolved { game_id, result });
        });
    }

    /// Dernières lignes du journal cloud pour un jeu (les plus récentes
    /// d'abord). Vide en mode démonstration. Émet [`CloudEvent::Journal`].
    pub fn cloud_journal(&self, game_id: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let entries = if demo {
                Vec::new()
            } else {
                cloud_saves::journal_entries(Some(&game_id))
            };
            jobs.send_extra(CloudEvent::Journal { game_id, entries });
        });
    }

    /// Instantanés de sauvegarde locaux d'un jeu. Vide en mode démonstration.
    /// Émet [`CloudEvent::Snapshots`].
    pub fn cloud_snapshots(&self, game_id: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let snapshots = if demo {
                Vec::new()
            } else {
                cloud_saves::list_snapshots(&game_id)
            };
            jobs.send_extra(CloudEvent::Snapshots { game_id, snapshots });
        });
    }

    /// Restaure un instantané local après un instantané de sécurité. Émet
    /// [`CloudEvent::SnapshotRestored`].
    pub fn cloud_snapshot_restore(&self, game_id: String, job: CloudJob, snapshot_id: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let result = if demo {
                Err("La synchronisation cloud est désactivée en mode démonstration.".to_string())
            } else {
                run_snapshot_restore(&game_id, &job, &snapshot_id, demo)
            };
            jobs.send_extra(CloudEvent::SnapshotRestored { game_id, result });
        });
    }
}

// ---------------------------------------------------------------------------
// Hooks de lancement, de fin de session et d'installation
// ---------------------------------------------------------------------------

/// Indique si le préfixe Wine du jeu doit être initialisé avant la synchro
/// cloud (première synchro Epic sans dossier de sauvegarde choisi). Ne renvoie
/// vrai que si la synchronisation cloud est activée dans les réglages.
pub fn needs_prefix_init(library: &Library, id: &str) -> bool {
    let Some(job) = cloud_job(library, id) else {
        return false;
    };
    needs_prefix_for_cloud_sync(
        job.record.key.provider,
        library.settings.cloud_saves,
        job.save_path.as_deref(),
        job.wine_prefix.as_deref(),
    )
}

/// Synchronisation descendante avant le lancement : le cloud doit reprendre le
/// dessus sur une copie locale périmée. Un échec ou un dépassement du délai ne
/// bloque jamais la partie, il devient une ligne de diagnostic. Renvoie la
/// ligne à ajouter au journal de session, ou `None`.
///
/// Synchrone : à appeler depuis la tâche de préparation du lancement.
pub fn prelaunch_sync(library: &Library, id: &str) -> Option<String> {
    let job = cloud_job(library, id)?;
    if !matches!(job.record.key.provider, Provider::Epic | Provider::Gog) {
        return None;
    }
    if skip_epic_prelaunch(
        job.record.key.provider,
        job.save_path.as_deref(),
        job.wine_prefix.as_deref(),
    ) {
        return Some(
            "Synchronisation cloud avant lancement ignorée : préfixe Wine pas encore initialisé"
                .to_string(),
        );
    }
    if cloud_saves::missing_save_path(job.record.key.provider, job.save_path.as_deref()) {
        return Some(
            "Synchronisation cloud avant lancement ignorée : aucun dossier de sauvegarde choisi pour ce jeu GOG"
                .to_string(),
        );
    }
    let snapshot = match gog_pre_snapshot(job.record.key.provider, job.save_path.as_deref(), id) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                None,
                false,
            );
            return Some(format!(
                "Synchronisation cloud avant lancement impossible : {error}"
            ));
        }
    };
    match cloud_saves::sync_prelaunch(
        &job.record,
        job.save_path.as_deref(),
        job.timestamp,
        job.wine_prefix.as_deref(),
        cloud_saves::PRELAUNCH_TIMEOUT,
    ) {
        Ok(_) => {
            if snapshot.is_some() {
                record_cloud_journal(
                    id,
                    &job.game_name,
                    job.record.key.provider,
                    "Synchronisation cloud avant lancement",
                    "ok",
                    snapshot.as_deref(),
                    false,
                );
            }
            None
        }
        Err(error) if error.contains("déjà en cours") => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                snapshot.as_deref(),
                false,
            );
            Some(
                "Synchronisation cloud avant lancement ignorée : une autre synchronisation est déjà en cours"
                    .to_string(),
            )
        }
        Err(error) if error.contains("délai") => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                snapshot.as_deref(),
                false,
            );
            Some("Synchronisation cloud avant lancement : délai de 45 s dépassé".to_string())
        }
        Err(error) => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                snapshot.as_deref(),
                false,
            );
            Some(format!(
                "Synchronisation cloud avant lancement impossible : {error}"
            ))
        }
    }
}

/// Sauvegarde de secours et résumé de fin de session.
///
/// `needs_backup` est vrai quand le jeu n'est pas passé par `ludusavi wrap` :
/// session de secours après un wrapper en erreur, ou jeu lancé par Steam. Le
/// résumé n'est envoyé que si le réglage est activé ; la sauvegarde, elle,
/// reste automatique.
fn after_session_saves(jobs: &Jobs, library: &Library, id: &str, needs_backup: bool) {
    let Some(game) = library.get(id).cloned() else {
        return;
    };
    let settings = library.settings.clone();
    if !needs_backup && !settings.notify_save_summary {
        return;
    }
    let has_save_root = settings
        .save_root
        .as_deref()
        .is_some_and(|root| !root.trim().is_empty());
    let worker = jobs.clone();
    let _ = thread::Builder::new()
        .name("quark-cloud-saves".to_string())
        .spawn(move || {
            // Sans dossier de sauvegarde configuré, la sauvegarde automatique
            // est simplement ignorée : pas d'erreur ni de notification.
            if !has_save_root {
                return;
            }
            if needs_backup && let Err(error) = quark::ludusavi::backup_game(&game, &settings) {
                worker.send_extra(CloudEvent::Notice {
                    message: format!("Sauvegarde de secours impossible : {error}"),
                    error: true,
                });
                return;
            }
            if !settings.notify_save_summary {
                return;
            }
            let detail = match quark::ludusavi::latest_backup(&game, &settings) {
                Ok(Some(entry)) => {
                    let when: String = entry.when.replace('T', " ").chars().take(16).collect();
                    let when = if when.trim().is_empty() {
                        quark::i18n::tr("date inconnue")
                    } else {
                        when
                    };
                    format!("{} · {} · {when}", game.name, format_bytes(entry.size))
                }
                Ok(None) => format!(
                    "{} · {}",
                    game.name,
                    quark::i18n::tr("Aucune sauvegarde trouvée")
                ),
                Err(error) => format!("{} · {error}", game.name),
            };
            crate::notify::notify(&quark::i18n::tr("Sauvegarde prête"), &detail);
        });
}

/// Après une session : synchronisation cloud si elle est activée, puis
/// sauvegarde de secours et résumé de fin de session. À appeler avec la
/// bibliothèque du lancement (instantané ou fil d'interface). Sans effet en
/// mode démonstration.
pub fn after_session(jobs: &Jobs, library: &Library, id: &str, needs_backup: bool) {
    if jobs.demo {
        return;
    }
    if library.settings.cloud_saves
        && let Some(job) = cloud_job(library, id)
    {
        spawn_background_sync(jobs, id.to_string(), job);
    }
    after_session_saves(jobs, library, id, needs_backup);
}

/// Synchronisation cloud demandée juste après une installation de boutique.
/// Sans effet en mode démonstration ou si la synchronisation est désactivée.
pub fn sync_after_install(jobs: &Jobs, library: &Library, id: &str) {
    if jobs.demo || !library.settings.cloud_saves {
        return;
    }
    if let Some(job) = cloud_job(library, id) {
        spawn_background_sync(jobs, id.to_string(), job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quark::config::{Game, Installation};

    fn temp_dir(label: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("quark-native-cloud-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn un_instantane_gog_est_cree_avant_la_synchro() {
        let dir = temp_dir("gog-snapshot");
        let saves = dir.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"local").unwrap();
        let game_id = format!("test-gog-snapshot-{}", std::process::id());
        let snapshot = gog_pre_snapshot(Provider::Gog, Some(&saves), &game_id)
            .unwrap()
            .unwrap();
        assert!(snapshot.is_dir());
        assert_eq!(std::fs::read(snapshot.join("slot.sav")).unwrap(), b"local");
        assert!(
            gog_pre_snapshot(Provider::Epic, Some(&saves), &game_id)
                .unwrap()
                .is_none()
        );
        assert!(
            gog_pre_snapshot(Provider::Gog, Some(Path::new("relatif")), &game_id)
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(snapshot.parent().unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saute_la_synchro_epic_sans_prefixe_initialise() {
        let root = temp_dir("epic-prefix");
        let prefix = root.join("prefix");
        std::fs::create_dir_all(&prefix).unwrap();

        assert!(skip_epic_prelaunch(Provider::Epic, None, Some(&prefix)));
        assert!(skip_epic_prelaunch(Provider::Epic, None, None));

        let saves = root.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        assert!(!skip_epic_prelaunch(
            Provider::Epic,
            Some(&saves),
            Some(&prefix)
        ));
        assert!(!skip_epic_prelaunch(Provider::Gog, None, Some(&prefix)));

        std::fs::write(prefix.join("user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!skip_epic_prelaunch(Provider::Epic, None, Some(&prefix)));

        let proton = root.join("proton");
        std::fs::create_dir_all(proton.join("pfx")).unwrap();
        std::fs::write(proton.join("pfx/user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!skip_epic_prelaunch(Provider::Epic, None, Some(&proton)));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn le_prefixe_epic_est_initialise_quand_la_synchro_est_activee() {
        let root = temp_dir("epic-cloud-prefix");
        let prefix = root.join("prefix");
        std::fs::create_dir_all(&prefix).unwrap();

        assert!(needs_prefix_for_cloud_sync(
            Provider::Epic,
            true,
            None,
            Some(&prefix)
        ));
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Epic,
            false,
            None,
            Some(&prefix)
        ));
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Gog,
            true,
            None,
            Some(&prefix)
        ));

        std::fs::write(prefix.join("user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Epic,
            true,
            None,
            Some(&prefix)
        ));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn la_restauration_epic_trouve_son_dossier_sans_choix_utilisateur() {
        let epic = PathBuf::from("/saves/epic");
        assert_eq!(
            restore_target_path(Provider::Epic, None, Some(epic.clone())).unwrap(),
            epic
        );
        assert!(
            restore_target_path(Provider::Epic, None, None)
                .unwrap_err()
                .contains("Epic")
        );
        assert!(restore_target_path(Provider::Gog, None, None).is_err());
        let chosen = PathBuf::from("/saves/chosen");
        assert_eq!(
            restore_target_path(Provider::Gog, Some(chosen.clone()), None).unwrap(),
            chosen
        );
        let record = ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Epic,
                product_id: "app".to_string(),
            },
            ..ProviderGame::default()
        };
        let custom = PathBuf::from("/saves/custom");
        assert_eq!(
            cloud_save_path(&record, Some(custom.clone()), None).unwrap(),
            Some(custom)
        );
    }

    #[test]
    fn la_synchro_reussie_met_a_jour_l_installation() {
        let mut library = Library::default();
        let mut game = Game::new("Jeu", "/bin/true");
        game.installations.push(Installation {
            id: "gog:123".to_string(),
            provider: Some(Provider::Gog),
            product_id: Some("123".to_string()),
            label: "GOG".to_string(),
            ..Installation::default()
        });
        let game_id = game.id.clone();
        library.games.push(game);
        let key = ProviderGameKey {
            provider: Provider::Gog,
            product_id: "123".to_string(),
        };
        assert!(apply_sync_success(&mut library, &game_id, &key, Some(1234)));
        let installation = library
            .installation_for_provider(&game_id, &key)
            .expect("installation");
        assert!(installation.last_synced.is_some());
        assert_eq!(installation.save_sync_ts, Some(1234));

        assert!(apply_sync_success(&mut library, &game_id, &key, None));
        let installation = library
            .installation_for_provider(&game_id, &key)
            .expect("installation");
        assert_eq!(installation.save_sync_ts, Some(1234));

        assert!(apply_snapshot_restored(&mut library, &game_id, &key));
        let installation = library
            .installation_for_provider(&game_id, &key)
            .expect("installation");
        assert!(installation.last_synced.is_some());
        assert_eq!(installation.save_sync_ts, None);

        let unknown = ProviderGameKey {
            provider: Provider::Epic,
            product_id: "inconnu".to_string(),
        };
        assert!(!apply_sync_success(
            &mut library,
            &game_id,
            &unknown,
            Some(1)
        ));
    }
}
