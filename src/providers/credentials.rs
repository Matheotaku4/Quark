//! Stockage local des identifiants de boutiques.
//!
//! Ce fichier est protégé par les permissions du compte (0600 sous Unix), mais
//! n'est pas chiffré. Les erreurs ne reprennent jamais son contenu.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

/// Sérialise les mises à jour du fichier : une synchronisation Epic qui
/// rafraîchit son jeton et l'enregistrement d'une clé itch.io ne doivent pas
/// remplacer la modification de l'autre avec un instantané périmé.
static UPDATE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProviderTokens {
    pub access_token: String,
    pub refresh_token: String,
    /// Expiration en secondes epoch (0 = inconnue).
    pub expires_at: i64,
    /// Identifiant de compte publié par la boutique.
    pub account_id: String,
    /// Nom affiché, jamais utilisé pour l'authentification.
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Credentials {
    pub epic: Option<ProviderTokens>,
    pub gog: Option<ProviderTokens>,
    /// Clé API personnelle itch.io, jamais affichée ni journalisée.
    pub itch_api_key: Option<String>,
    /// Clés des fournisseurs de métadonnées et d'illustrations.
    #[serde(default)]
    pub sgdb_api_key: Option<String>,
    #[serde(default)]
    pub rawg_api_key: Option<String>,
    #[serde(default)]
    pub igdb_client_secret: Option<String>,
    #[serde(default)]
    pub nexus_api_key: Option<String>,
}

fn lock() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    UPDATE_LOCK
        .lock()
        .map_err(|_| "verrou des identifiants empoisonné".to_string())
}

/// Anciens champs Steam à retirer à la première lecture.
fn has_legacy_steam_fields(text: &str) -> bool {
    text.contains("\"steam_api_key\"") || text.contains("\"steam_id64\"")
}

/// Lecture brute, sans verrou : l'appelant décide de la sérialisation.
fn read_credentials(path: &Path) -> Result<(Credentials, String), String> {
    #[cfg(unix)]
    if path.exists() {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|_| "impossible de protéger le fichier local des identifiants".to_string())?;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok((Credentials::default(), String::new()));
        }
        Err(_) => return Err("impossible de lire le fichier local des identifiants".to_string()),
    };
    let credentials: Credentials = serde_json::from_str(&text)
        .map_err(|_| "le fichier local des identifiants est invalide".to_string())?;
    Ok((credentials, text))
}

/// Lit les identifiants. Un fichier absent signifie que les boutiques sont
/// déconnectées ; un fichier invalide est signalé et laissé intact.
pub fn load(path: &Path) -> Result<Credentials, String> {
    let (credentials, text) = read_credentials(path)?;
    // Les anciennes versions stockaient une clé Web API Steam et un SteamID64.
    // Ils ne servent plus à rien : la première lecture réécrit le fichier sans
    // eux au lieu de les laisser traîner sur le disque. La relecture et la
    // réécriture se font sous le verrou partagé avec `update` : un champ écrit
    // par un autre fil entre-temps n'est pas perdu.
    if has_legacy_steam_fields(&text) {
        let _guard = lock()?;
        let (fresh, fresh_text) = read_credentials(path)?;
        if has_legacy_steam_fields(&fresh_text) {
            save_atomic(path, &fresh)?;
        }
        return Ok(fresh);
    }
    Ok(credentials)
}

/// Modifie le fichier sous un verrou puis l'écrit atomiquement. Le chargement
/// est fait à l'intérieur du verrou : une mise à jour ne peut pas écraser un
/// champ écrit par un autre fil depuis un instantané plus ancien.
pub fn update<F>(path: &Path, mutate: F) -> Result<Credentials, String>
where
    F: FnOnce(&mut Credentials),
{
    let _guard = lock()?;
    let mut credentials = read_credentials(path)?.0;
    mutate(&mut credentials);
    save_atomic(path, &credentials)?;
    Ok(credentials)
}

/// Écrit de façon atomique et avec les droits utilisateur uniquement.
pub fn save_atomic(path: &Path, credentials: &Credentials) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|_| "impossible de créer le dossier des identifiants".to_string())?;
    let bytes = serde_json::to_vec_pretty(credentials)
        .map_err(|_| "impossible de sérialiser les identifiants".to_string())?;

    let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".quark-credentials-{}-{nonce}.tmp",
        std::process::id()
    ));
    let result = write_temp_and_replace(&temp, path, &bytes);
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn write_temp_and_replace(temp: &Path, destination: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;

    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(temp)
            .map_err(|_| "impossible de créer le fichier temporaire des identifiants".to_string())?
    };
    #[cfg(not(unix))]
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|_| "impossible de créer le fichier temporaire des identifiants".to_string())?;

    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| "impossible d'écrire le fichier local des identifiants".to_string())?;
    drop(file);
    std::fs::rename(temp, destination)
        .map_err(|_| "impossible de remplacer atomiquement les identifiants".to_string())?;

    #[cfg(unix)]
    if let Some(parent) = destination.parent()
        && let Ok(directory) = std::fs::File::open(parent)
    {
        let _ = directory.sync_all();
    }
    Ok(())
}

/// Remplace les valeurs de secrets connues par un marqueur de journalisation.
pub fn redact_secrets(text: &str, secrets: &[String]) -> String {
    let mut ordered: Vec<&str> = secrets
        .iter()
        .map(String::as_str)
        .filter(|secret| !secret.is_empty())
        .collect();
    ordered.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    ordered
        .into_iter()
        .fold(text.to_string(), |redacted, secret| {
            redacted.replace(secret, "[REDACTED]")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "quark-credentials-{label}-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn fichier_absent_est_un_compte_deconnecte() {
        let path = temp_path("missing");
        let credentials = load(&path).unwrap();
        assert_eq!(credentials, Credentials::default());
        assert!(!path.exists());
    }

    #[test]
    fn credentials_sont_ecrits_en_json_prive_et_recharges() {
        let path = temp_path("roundtrip");
        let credentials = Credentials {
            epic: Some(ProviderTokens {
                access_token: "epic-access".to_string(),
                refresh_token: "epic-refresh".to_string(),
                expires_at: 42,
                account_id: "epic-account".to_string(),
                display_name: "Joueur".to_string(),
            }),
            gog: None,
            itch_api_key: None,
            ..Default::default()
        };

        save_atomic(&path, &credentials).unwrap();
        assert_eq!(load(&path).unwrap(), credentials);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn une_mise_a_jour_ne_perd_pas_les_autres_champs_du_fichier() {
        let path = temp_path("update");
        let initial = Credentials {
            epic: Some(ProviderTokens {
                access_token: "epic-access".to_string(),
                refresh_token: "epic-refresh".to_string(),
                expires_at: 42,
                account_id: "epic-account".to_string(),
                display_name: "Joueur".to_string(),
            }),
            ..Default::default()
        };
        save_atomic(&path, &initial).unwrap();

        let updated = update(&path, |credentials| {
            credentials.itch_api_key = Some("itch-secret".to_string());
        })
        .unwrap();
        assert_eq!(updated.epic, initial.epic);
        assert_eq!(updated.itch_api_key.as_deref(), Some("itch-secret"));
        assert_eq!(load(&path).unwrap(), updated);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn les_anciens_identifiants_steam_sont_effaces_a_la_lecture() {
        let path = temp_path("legacy-steam");
        std::fs::write(
            &path,
            br#"{"steam_api_key":"secret","steam_id64":"7656119","itch_api_key":"itch"}"#,
        )
        .unwrap();
        let credentials = load(&path).unwrap();
        assert_eq!(credentials.itch_api_key.as_deref(), Some("itch"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("steam_api_key"));
        assert!(!text.contains("steam_id64"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn json_invalide_est_signale_sans_remplacer_le_fichier() {
        let path = temp_path("invalid");
        std::fs::write(&path, b"not json").unwrap();
        assert!(load(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"not json");
        let _ = std::fs::remove_file(path);
    }

    #[cfg(unix)]
    #[test]
    fn un_fichier_existant_trop_ouvert_est_restreint_avant_lecture() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp_path("permissions");
        std::fs::write(&path, b"{} ").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        load(&path).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn les_jetons_et_cles_sont_rediges_des_journaux() {
        let message = "authorization_code=abc steam-key=def epic=ghi";
        let redacted = redact_secrets(
            message,
            &["abc".into(), "def".into(), "ghi".into(), "ab".into()],
        );
        assert_eq!(
            redacted,
            "authorization_code=[REDACTED] steam-key=[REDACTED] epic=[REDACTED]"
        );
    }

    #[test]
    fn le_secret_le_plus_long_est_redige_en_premier() {
        assert_eq!(
            redact_secrets("token=abcd", &["abc".into(), "abcd".into()]),
            "token=[REDACTED]"
        );
    }
}
