//! Découverte de la bibliothèque GOG.
//!
//! gogdl n'expose aucune commande de liste : ses jetons servent ici à appeler
//! l'API publique de GOG, comme le fait Heroic. Les jetons ne sortent jamais de
//! ce module : les erreurs ne contiennent ni code de retour ni contenu HTTP.

use super::achievements::{AchievementInfo, AchievementRow};
use super::model::{
    CapabilityState, GameCapabilities, InstallState, Provider, ProviderGame, ProviderGameKey,
};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

/// Client public de GOG Galaxy (identique à gogdl et à Heroic).
pub const CLIENT_ID: &str = "46899977096215655";
pub const CLIENT_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";

const AUTH_URL: &str = "https://auth.gog.com";
const EMBED_URL: &str = "https://embed.gog.com";
const API_URL: &str = "https://api.gog.com";
const CATALOG_URL: &str = "https://catalog.gog.com/v1/catalog";
const GAMEPLAY_URL: &str = "https://gameplay.gog.com";
const LOCALE: &str = "en-US";
/// L'API produits accepte une liste d'identifiants ; 40 reste sous la limite
/// pratique de longueur d'URL avec une marge confortable.
const BATCH: usize = 40;
const MAX_PAGES: u32 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GogTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub login_time: i64,
    /// Identifiant du compte GOG, exigé par l'API des succès.
    pub user_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedGame {
    pub id: String,
    pub title: String,
    /// Laissée vide : GOG ne publie pas de jaquette dans la fiche produit.
    pub cover_url: Option<String>,
    /// `game`, `pack` ou `dlc`. Les packs n'ont pas de builds de contenu et
    /// ne doivent jamais masquer le jeu qu'ils contiennent.
    pub game_type: String,
}

fn client() -> Result<reqwest::blocking::Client, String> {
    crate::artwork::http()
}

fn http_timeout() -> Duration {
    Duration::from_secs(25)
}

/// URL de jaquette verticale à partir de l'image de boîtier (`boxArtImage`)
/// publiée par l'API v2. La jaquette `glx_vertical_cover` est un dérivé du même
/// identifiant : c'est la seule forme qui fonctionne. L'ancienne déduction
/// depuis `images.background` produisait une URL valide… pour une autre image,
/// d'où des jaquettes qui ne correspondaient pas au jeu.
pub fn cover_from_boxart(href: &str) -> Option<String> {
    let href = href.trim();
    let absolute = if href.starts_with("//") {
        format!("https:{href}")
    } else if href.starts_with("http://") || href.starts_with("https://") {
        href.to_string()
    } else {
        return None;
    };
    let base = absolute
        .rsplit_once('.')
        .filter(|(_, extension)| extension.len() <= 4)
        .map(|(base, _)| base)
        .unwrap_or(&absolute);
    Some(format!("{base}_glx_vertical_cover.webp"))
}

fn parse_cover(body: &str) -> Result<String, String> {
    let root: Value = serde_json::from_str(body).map_err(|_| "fiche GOG illisible".to_string())?;
    let links = root
        .get("_links")
        .ok_or_else(|| "fiche GOG sans images".to_string())?;
    if let Some(href) = links
        .get("boxArtImage")
        .and_then(|image| image.get("href"))
        .and_then(Value::as_str)
        && let Some(url) = cover_from_boxart(href)
    {
        return Ok(url);
    }
    // Repli : l'illustration large reste la bonne œuvre, contrairement à une
    // jaquette devinée à partir d'un autre identifiant.
    links
        .get("backgroundImage")
        .and_then(|image| image.get("href"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .map(str::to_string)
        .ok_or_else(|| "fiche GOG sans couverture".to_string())
}

fn parse_hero(body: &str) -> Result<String, String> {
    let root: Value = serde_json::from_str(body).map_err(|_| "fiche GOG illisible".to_string())?;
    root.get("_links")
        .and_then(|links| links.get("backgroundImage"))
        .and_then(|image| image.get("href"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .map(str::to_string)
        .ok_or_else(|| "fiche GOG sans illustration large".to_string())
}

fn product_body(product_id: &str) -> Result<String, String> {
    if product_id.is_empty() || !product_id.chars().all(|c| c.is_ascii_digit()) {
        return Err("identifiant GOG invalide".to_string());
    }
    let response = client()?
        .get(format!("{API_URL}/v2/games/{product_id}"))
        .query(&[("locale", LOCALE)])
        .timeout(http_timeout())
        .send()
        .map_err(|_| "GOG injoignable pour les images".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "GOG a refusé la fiche du jeu (HTTP {})",
            response.status().as_u16()
        ));
    }
    crate::net::text(response, crate::net::MAX_JSON, "fiche GOG")
        .map_err(|_| "fiche GOG illisible".to_string())
}

/// Jaquette verticale d'un jeu possédé, demandée à l'API v2 (publique, sans
/// session).
pub fn cover_url(product_id: &str) -> Result<String, String> {
    let body = product_body(product_id)?;
    parse_cover(&body)
}

/// Illustration large (bannière) d'un jeu GOG.
pub fn hero_url(product_id: &str) -> Result<String, String> {
    let body = product_body(product_id)?;
    parse_hero(&body)
}

/// Extrait les jetons du fichier écrit par gogdl.
///
/// gogdl range les sessions par `client_id` (`{"46899977096215655": {...}}`) ;
/// les anciennes versions écrivaient l'objet à la racine. Les deux formes sont
/// acceptées, la première entrée valide gagne.
pub fn read_tokens(text: &str) -> Result<GogTokens, String> {
    let root: Value =
        serde_json::from_str(text).map_err(|_| "session GOG illisible".to_string())?;
    let candidates: Vec<&Value> = match &root {
        Value::Object(map) => {
            let mut values: Vec<&Value> = vec![&root];
            if let Some(entry) = map.get(CLIENT_ID) {
                values.push(entry);
            }
            values.extend(map.values().filter(|value| value.is_object()));
            values
        }
        _ => return Err("session GOG illisible".into()),
    };
    for entry in candidates {
        let Some(object) = entry.as_object() else {
            continue;
        };
        if object.contains_key("access_token") && object.contains_key("refresh_token") {
            let access_token = object
                .get("access_token")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let refresh_token = object
                .get("refresh_token")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if access_token.is_empty() || refresh_token.is_empty() {
                continue;
            }
            let user_id = object
                .get("user_id")
                .map(|value| match value {
                    Value::Number(number) => number.to_string(),
                    Value::String(text) => text.clone(),
                    _ => String::new(),
                })
                .unwrap_or_default();
            return Ok(GogTokens {
                access_token,
                refresh_token,
                expires_in: object
                    .get("expires_in")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                login_time: object
                    .get("loginTime")
                    .and_then(Value::as_f64)
                    .map(|value| value as i64)
                    .unwrap_or(0),
                user_id,
            });
        }
    }
    Err("session GOG absente : reconnecte la boutique dans Paramètres → Boutiques & outils".into())
}

/// Vrai quand gogdl considérerait le jeton comme expiré, avec une minute de
/// marge pour éviter une requête qui expire en vol.
pub fn tokens_are_expired(tokens: &GogTokens, now: i64) -> bool {
    if tokens.expires_in <= 0 {
        return false;
    }
    now >= tokens.login_time + tokens.expires_in - 60
}

/// Échange le refresh token contre un access token neuf.
///
/// Retourne le JSON complet renvoyé par GOG : il contient aussi `user_id`,
/// `session_id` et un éventuel nouveau refresh token, que gogdl réutilise.
fn refresh_request(refresh_token: &str) -> Result<Value, String> {
    let response = client()?
        .get(format!("{AUTH_URL}/token"))
        .query(&[
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .timeout(http_timeout())
        .send()
        .map_err(|_| "GOG injoignable pendant le renouvellement de session".to_string())?;
    if !response.status().is_success() {
        return Err(
            "GOG a refusé la session enregistrée : reconnecte la boutique dans Paramètres → Boutiques & outils"
                .into(),
        );
    }
    let bytes = crate::net::bytes(
        response,
        crate::net::MAX_JSON,
        "réponse GOG pendant le renouvellement",
    )?;
    let body: Value = serde_json::from_slice(&bytes)
        .map_err(|_| "réponse GOG illisible pendant le renouvellement de session".to_string())?;
    if body
        .get("access_token")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Err(
            "GOG n'a pas renvoyé de session valide : reconnecte la boutique dans Paramètres → Boutiques & outils"
                .into(),
        );
    }
    Ok(body)
}

/// Remplace l'entrée de session dans le fichier gogdl, en conservant le reste.
pub fn merge_refreshed(text: &str, refreshed: &Value, login_time: i64) -> Result<String, String> {
    let mut root: Value =
        serde_json::from_str(text).map_err(|_| "session GOG illisible".to_string())?;
    let Value::Object(map) = &mut root else {
        return Err("session GOG illisible".into());
    };
    // Ancien format plat de gogdl : la session est à la racine du fichier.
    // Réécrire un objet sous `client_id` ferait perdre la session à gogdl.
    let flat = map.contains_key("access_token") && map.contains_key("refresh_token");
    let key = if flat {
        None
    } else if map.contains_key(CLIENT_ID) {
        Some(CLIENT_ID.to_string())
    } else {
        Some(
            map.keys()
                .find(|key| map.get(*key).is_some_and(Value::is_object))
                .cloned()
                .unwrap_or_else(|| CLIENT_ID.to_string()),
        )
    };
    let entry = match key {
        None => map,
        Some(key) => {
            let entry = map
                .entry(key)
                .or_insert_with(|| Value::Object(serde_json::Map::new()));
            let Value::Object(entry) = entry else {
                return Err("session GOG illisible".into());
            };
            entry
        }
    };
    for field in ["access_token", "expires_in", "scope", "token_type"] {
        if let Some(value) = refreshed.get(field) {
            entry.insert(field.to_string(), value.clone());
        }
    }
    // GOG ne renvoie pas toujours un nouveau refresh token : on garde l'ancien.
    if let Some(value) = refreshed.get("refresh_token") {
        entry.insert("refresh_token".to_string(), value.clone());
    }
    for field in ["user_id", "session_id"] {
        if let Some(value) = refreshed.get(field) {
            entry.insert(field.to_string(), value.clone());
        }
    }
    entry.insert("loginTime".to_string(), Value::from(login_time));
    serde_json::to_string(&root).map_err(|_| "session GOG non enregistrable".to_string())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".quark-gog-session-{}-{nonce}.tmp",
        std::process::id()
    ));
    #[cfg(unix)]
    let file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
    };
    #[cfg(not(unix))]
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp);
    let mut file = match file {
        Ok(file) => file,
        Err(_) => return Err("impossible d'écrire la session GOG".to_string()),
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
        return Err("impossible d'écrire la session GOG".to_string());
    }
    std::fs::rename(&temp, path).map_err(|_| {
        let _ = std::fs::remove_file(&temp);
        "impossible de remplacer la session GOG".to_string()
    })
}

/// Session utilisable pour interroger la bibliothèque, renouvelée et
/// enregistrée dans le fichier gogdl si nécessaire.
///
/// Deux requêtes simultanées (bibliothèque et succès, par exemple) ne doivent
/// pas renouveler le même jeton en parallèle : le verrou sérialise le
/// renouvellement et la seconde requête relit le fichier déjà mis à jour.
pub fn usable_tokens(auth_path: &Path, now: i64) -> Result<GogTokens, String> {
    static REFRESH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let read_error = || {
        "session GOG absente : connecte la boutique dans Paramètres → Boutiques & outils"
            .to_string()
    };
    let text = std::fs::read_to_string(auth_path).map_err(|_| read_error())?;
    let tokens = read_tokens(&text)?;
    if !tokens_are_expired(&tokens, now) {
        return Ok(tokens);
    }
    let _guard = REFRESH_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let text = std::fs::read_to_string(auth_path).map_err(|_| read_error())?;
    let tokens = read_tokens(&text)?;
    if !tokens_are_expired(&tokens, now) {
        return Ok(tokens);
    }
    let refreshed = refresh_request(&tokens.refresh_token)?;
    let merged = merge_refreshed(&text, &refreshed, now)?;
    write_atomic(auth_path, merged.as_bytes())?;
    read_tokens(&merged)
}

/// Titre GOG sans le suffixe d'édition « Amazon Prime » ajouté à certains
/// produits offerts. Sans ce nettoyage, la même fiche apparaissait deux fois :
/// une version normale et une version « Nom + Amazon Prime ».
pub fn clean_gog_title(title: &str) -> String {
    const SUFFIXES: [&str; 12] = [
        " - amazon prime gaming",
        " (amazon prime gaming)",
        " [amazon prime gaming]",
        " amazon prime gaming",
        " - prime gaming",
        " (prime gaming)",
        " [prime gaming]",
        " prime gaming",
        " - amazon prime",
        " (amazon prime)",
        " [amazon prime]",
        " + amazon prime",
    ];
    let trimmed = title.trim();
    for suffix in SUFFIXES {
        if let Some(stripped) = strip_suffix_ascii_case(trimmed, suffix) {
            let cleaned = stripped.trim();
            if !cleaned.is_empty() {
                return cleaned.to_string();
            }
        }
    }
    // Dernière forme observée : « Nom du jeu Amazon Prime » sans séparateur.
    if let Some(stripped) = strip_suffix_ascii_case(trimmed, " amazon prime") {
        let cleaned = stripped.trim();
        if !cleaned.is_empty() {
            return cleaned.to_string();
        }
    }
    trimmed.to_string()
}

/// Retire un suffixe ASCII sans minusculer tout le titre : `to_lowercase()`
/// peut changer la longueur en octets (`İ` devient deux octets), ce qui
/// décalait la découpe sur la chaîne d'origine.
fn strip_suffix_ascii_case<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = value.len().checked_sub(suffix.len())?;
    let tail = value.get(cut..)?;
    tail.eq_ignore_ascii_case(suffix).then(|| &value[..cut])
}

fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Priorité de conservation quand deux fiches portent le même titre : un jeu
/// installable passe avant un pack (Amazon Prime, bundle), qui n'a pas de
/// builds de contenu et ne peut pas être téléchargé par gogdl.
fn gog_product_rank(game_type: &str) -> u8 {
    match game_type {
        "game" => 0,
        "pack" => 1,
        _ => 2,
    }
}

/// Nettoie les titres et fusionne les doublons créés par Amazon Prime. La fiche
/// sans suffixe est gardée en priorité, avec son identifiant GOG d'origine.
fn dedupe_gog_titles(games: &mut Vec<OwnedGame>) {
    for game in games.iter_mut() {
        game.title = clean_gog_title(&game.title);
    }
    games.sort_by(|left, right| {
        title_key(&left.title)
            .cmp(&title_key(&right.title))
            .then_with(|| {
                gog_product_rank(&left.game_type).cmp(&gog_product_rank(&right.game_type))
            })
            .then_with(|| left.title.len().cmp(&right.title.len()))
            .then_with(|| left.id.cmp(&right.id))
    });
    games.dedup_by(|right, left| title_key(&right.title) == title_key(&left.title));
    games.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
}

/// Lit la réponse du catalogue GOG et retient le jeu de base dont le titre
/// correspond exactement au pack. Les packs Amazon Prime ne sont pas des jeux
/// téléchargeables par gogdl ; le catalogue publie, lui, la fiche `game` avec
/// les builds Windows. Un pack sans correspondance exacte reste un pack : on
/// ne devine jamais un autre jeu.
fn parse_catalog_game(body: &str, expected_title: &str) -> Option<OwnedGame> {
    let root: Value = serde_json::from_str(body).ok()?;
    let expected = title_key(expected_title);
    let products = root.get("products")?.as_array()?;
    products.iter().find_map(|entry| {
        if entry.get("productType").and_then(Value::as_str) != Some("game") {
            return None;
        }
        let title = entry.get("title").and_then(Value::as_str)?.trim();
        if title.is_empty() || title_key(title) != expected {
            return None;
        }
        let windows = entry
            .get("operatingSystems")
            .and_then(Value::as_array)
            .is_some_and(|systems| {
                systems.iter().any(|system| {
                    system
                        .as_str()
                        .is_some_and(|value| value.eq_ignore_ascii_case("windows"))
                })
            });
        if !windows {
            return None;
        }
        let id = match entry.get("id")? {
            Value::Number(number) => number.to_string(),
            Value::String(text) => text.clone(),
            _ => return None,
        };
        if id.is_empty() || !id.chars().all(|character| character.is_ascii_digit()) {
            return None;
        }
        let cover_url = entry
            .get("coverVertical")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
            .map(str::to_string);
        Some(OwnedGame {
            id,
            title: clean_gog_title(title),
            cover_url,
            game_type: "game".into(),
        })
    })
}

/// Résout un pack Amazon Prime vers sa fiche de jeu installable. Le compte GOG
/// ne publie parfois que l'identifiant du pack ; gogdl refuse alors de
/// télécharger (« Game doesn't support content system api »).
fn resolve_pack_game(pack: &OwnedGame) -> Option<OwnedGame> {
    if pack.game_type != "pack" {
        return None;
    }
    let response = client()
        .ok()?
        .get(CATALOG_URL)
        .query(&[
            ("countryCode", "US"),
            ("locale", LOCALE),
            ("limit", "10"),
            ("query", &format!("like:{}", pack.title)),
        ])
        .timeout(http_timeout())
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = crate::net::text(response, crate::net::MAX_JSON, "catalogue GOG").ok()?;
    parse_catalog_game(&body, &pack.title).or_else(|| {
        // Le titre du pack est nettoyé avant la recherche ; le catalogue peut
        // néanmoins retourner la fiche avec le suffixe d'origine.
        parse_catalog_game(&body, &clean_gog_title(&pack.title))
    })
}

/// Résout tous les packs d'une bibliothèque, puis refusionne les doublons : un
/// compte qui possède à la fois le pack et le jeu ne doit garder qu'une entrée.
fn resolve_pack_entries(mut games: Vec<OwnedGame>) -> Vec<OwnedGame> {
    games = games
        .into_iter()
        .map(|game| {
            if game.game_type == "pack" {
                resolve_pack_game(&game).unwrap_or(game)
            } else {
                game
            }
        })
        .collect();
    games.sort_by_key(|left| left.title.to_lowercase());
    games.dedup_by(|left, right| left.id == right.id);
    dedupe_gog_titles(&mut games);
    games
}

/// Identifiants des jeux possédés (`{"owned": [...]}`).
pub fn parse_owned_ids(body: &str) -> Result<Vec<String>, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| "réponse GOG illisible".to_string())?;
    let owned = root
        .get("owned")
        .and_then(Value::as_array)
        .ok_or_else(|| "réponse GOG illisible".to_string())?;
    let mut ids = Vec::with_capacity(owned.len());
    for entry in owned {
        let id = match entry {
            Value::Number(number) => number.to_string(),
            Value::String(text) => text.clone(),
            _ => continue,
        };
        if !id.is_empty() && id.chars().all(|character| character.is_ascii_digit()) {
            ids.push(id);
        }
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

/// Produits renvoyés par `api.gog.com/products?ids=…` (ou par la liste paginée).
pub fn parse_products(body: &str) -> Result<Vec<OwnedGame>, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| "fiches GOG illisibles".to_string())?;
    let entries = match &root {
        Value::Array(entries) => entries.clone(),
        Value::Object(map) => map
            .get("products")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| "fiches GOG illisibles".to_string())?,
        _ => return Err("fiches GOG illisibles".into()),
    };
    let mut games = Vec::new();
    for entry in entries {
        // Les DLC ne sont pas des jeux lançables. Les packs sont conservés
        // seulement comme repli : s'ils doublonnent un vrai jeu, la
        // déduplication garde le jeu, seul à posséder des builds de contenu.
        let game_type = entry
            .get("game_type")
            .and_then(Value::as_str)
            .unwrap_or("game")
            .to_string();
        if game_type == "dlc" {
            continue;
        }
        let id = match entry.get("id") {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(text)) => text.clone(),
            _ => continue,
        };
        let title = entry
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if title.is_empty() || id.is_empty() {
            continue;
        }
        games.push(OwnedGame {
            id,
            title: clean_gog_title(&title),
            cover_url: None,
            game_type,
        });
    }
    games.sort_by_key(|left| left.title.to_lowercase());
    games.dedup_by(|left, right| left.id == right.id);
    dedupe_gog_titles(&mut games);
    Ok(games)
}

fn authorized_get(url: &str, token: &str) -> Result<reqwest::blocking::Response, String> {
    client()?
        .get(url)
        .bearer_auth(token)
        .timeout(http_timeout())
        .send()
        .map_err(|_| "GOG injoignable pendant la synchronisation".to_string())
}

fn describe_status(status: reqwest::StatusCode) -> String {
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        "GOG a refusé la session enregistrée : reconnecte la boutique dans Paramètres → Boutiques & outils"
            .to_string()
    } else {
        format!("GOG a répondu {status} pendant la synchronisation")
    }
}

fn owned_ids(token: &str) -> Result<Vec<String>, String> {
    let response = authorized_get(&format!("{EMBED_URL}/user/data/games"), token)?;
    if !response.status().is_success() {
        return Err(describe_status(response.status()));
    }
    let body = crate::net::text(response, crate::net::MAX_JSON, "réponse GOG")
        .map_err(|_| "réponse GOG illisible".to_string())?;
    parse_owned_ids(&body)
}

/// Décision de pagination de `getFilteredProducts`. `complete` est faux
/// quand le plafond de pages est atteint alors que la page lue était pleine
/// et que l'API annonçait encore des pages (ou n'annonçait pas de total) : la
/// liste peut alors être tronquée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PageStep {
    stop: bool,
    complete: bool,
}

fn filtered_page_step(page: u32, entries: usize, total_pages: Option<u64>) -> PageStep {
    let announced_end = total_pages.is_some_and(|total| u64::from(page) >= total);
    if entries == 0 || announced_end {
        return PageStep {
            stop: true,
            complete: true,
        };
    }
    if page >= MAX_PAGES {
        return PageStep {
            stop: true,
            complete: false,
        };
    }
    PageStep {
        stop: false,
        complete: false,
    }
}

/// Liste paginée du compte : utilisée seulement si la liste d'identifiants est
/// indisponible, car elle demande un en-tête d'autorisation par page.
/// Renvoie la liste et sa complétude (voir [`filtered_page_step`]).
fn filtered_products(token: &str) -> Result<(Vec<OwnedGame>, bool), String> {
    let mut games = Vec::new();
    let mut page = 1;
    let complete = loop {
        let response = authorized_get(
            &format!("{EMBED_URL}/account/getFilteredProducts?mediaType=1&page={page}"),
            token,
        )?;
        if !response.status().is_success() {
            return Err(describe_status(response.status()));
        }
        let body = crate::net::text(response, crate::net::MAX_JSON, "réponse GOG")
            .map_err(|_| "réponse GOG illisible".to_string())?;
        let root: Value =
            serde_json::from_str(&body).map_err(|_| "réponse GOG illisible".to_string())?;
        let entries = root
            .get("products")
            .and_then(Value::as_array)
            .ok_or_else(|| "réponse GOG illisible".to_string())?;
        for entry in entries {
            let id = match entry.get("id") {
                Some(Value::Number(number)) => number.to_string(),
                Some(Value::String(text)) => text.clone(),
                _ => continue,
            };
            let title = entry
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let is_movie = entry
                .get("isMovie")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if title.is_empty() || id.is_empty() || is_movie {
                continue;
            }
            let game_type = entry
                .get("gameType")
                .or_else(|| entry.get("game_type"))
                .and_then(Value::as_str)
                .unwrap_or("game")
                .to_string();
            if game_type == "dlc" {
                continue;
            }
            games.push(OwnedGame {
                id,
                title: clean_gog_title(&title),
                cover_url: None,
                game_type,
            });
        }
        let total_pages = root.get("totalPages").and_then(Value::as_u64);
        let step = filtered_page_step(page, entries.len(), total_pages);
        if step.stop {
            break step.complete;
        }
        page += 1;
    };
    games.sort_by_key(|left| left.title.to_lowercase());
    games.dedup_by(|left, right| left.id == right.id);
    dedupe_gog_titles(&mut games);
    Ok((games, complete))
}

/// Résultat d'une synchronisation de bibliothèque GOG, avec sa complétude.
#[derive(Debug, Clone)]
pub struct LibrarySync {
    pub games: Vec<OwnedGame>,
    /// Vrai quand la liste des identifiants a été lue entièrement, ou quand
    /// la liste paginée de repli a atteint sa dernière page. Faux quand un
    /// plafond de pages a coupé la lecture.
    pub complete: bool,
}

/// Titres des jeux possédés, par lots d'identifiants.
pub fn library_report(token: &str) -> Result<LibrarySync, String> {
    let ids = match owned_ids(token) {
        Ok(ids) if !ids.is_empty() => ids,
        Ok(_) => {
            return Err(
                "bibliothèque GOG vide : aucune possession renvoyée par le compte".to_string(),
            );
        }
        Err(error) => {
            // Repli : la liste paginée reste disponible même quand l'endpoint
            // d'identifiants change de forme.
            let (games, complete) = filtered_products(token)?;
            if games.is_empty() {
                return Err(error);
            }
            return Ok(LibrarySync {
                games: resolve_pack_entries(games),
                complete,
            });
        }
    };
    let mut games = Vec::with_capacity(ids.len());
    for batch in ids.chunks(BATCH) {
        let query = batch.join(",");
        let response = client()?
            .get(format!("{API_URL}/products"))
            .query(&[("ids", query.as_str()), ("locale", "en-US")])
            .timeout(http_timeout())
            .send()
            .map_err(|_| "GOG injoignable pendant la lecture des fiches".to_string())?;
        if !response.status().is_success() {
            return Err(describe_status(response.status()));
        }
        let body = crate::net::text(response, crate::net::MAX_JSON, "fiches GOG")
            .map_err(|_| "fiches GOG illisibles".to_string())?;
        games.extend(parse_products(&body)?);
    }
    games.sort_by_key(|left| left.title.to_lowercase());
    games.dedup_by(|left, right| left.id == right.id);
    dedupe_gog_titles(&mut games);
    games = resolve_pack_entries(games);
    if games.is_empty() {
        return Err("aucune fiche GOG exploitable pour ce compte".to_string());
    }
    Ok(LibrarySync {
        games,
        complete: true,
    })
}

/// Titres des jeux possédés, sans l'information de complétude.
pub fn library(token: &str) -> Result<Vec<OwnedGame>, String> {
    library_report(token).map(|sync| sync.games)
}

// ---------------------------------------------------------------------------
// Succès
// ---------------------------------------------------------------------------

/// Lit la liste renvoyée par `gameplay.gog.com` : les succès masqués restent
/// cachés tant qu'ils ne sont pas débloqués.
pub fn parse_achievements(body: &str) -> Result<AchievementInfo, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| "succès GOG illisibles".to_string())?;
    let items = root
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| "succès GOG illisibles".to_string())?;
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        let key = item
            .get("achievement_key")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if name.is_empty() && key.is_empty() {
            continue;
        }
        let unlocked = item
            .get("date_unlocked")
            .map(|value| !value.is_null())
            .unwrap_or(false);
        let visible = item.get("visible").and_then(Value::as_bool).unwrap_or(true);
        if !visible && !unlocked {
            continue;
        }
        let icon_url = item
            .get(if unlocked {
                "image_url_unlocked"
            } else {
                "image_url_locked"
            })
            .or_else(|| item.get("image_url_unlocked"))
            .or_else(|| item.get("image_url_locked"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
            .map(str::to_string);
        rows.push(AchievementRow {
            key: if key.is_empty() { name.clone() } else { key },
            id: item
                .get("achievement_id")
                .map(|value| match value {
                    Value::Number(number) => number.to_string(),
                    Value::String(text) => text.clone(),
                    _ => String::new(),
                })
                .unwrap_or_default(),
            name: if name.is_empty() {
                "Succès masqué".to_string()
            } else {
                name
            },
            description: item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string(),
            unlocked,
            progress: if unlocked { 1.0 } else { 0.0 },
            session: false,
            rarity: super::achievements::rarity_percent(item.get("rarity")),
            icon_url,
            icon_path: None,
        });
    }
    let mut info = AchievementInfo {
        total: rows.len() as u32,
        unlocked: 0,
        rows,
    };
    info.normalize();
    Ok(info)
}

fn gameplay_get(url: &str, token: &str) -> Result<reqwest::blocking::Response, String> {
    client()?
        .get(url)
        .bearer_auth(token)
        .header("X-Gog-Lc", LOCALE)
        .timeout(http_timeout())
        .send()
        .map_err(|_| "GOG injoignable pendant la lecture".to_string())
}

/// Succès d'un jeu, lus avec la session gogdl. `product_id` est l'identifiant
/// du jeu ; GOG l'utilise aussi comme identifiant de client pour ses succès.
pub fn fetch_achievements(
    product_id: &str,
    token: &str,
    user_id: &str,
) -> Result<AchievementInfo, String> {
    if user_id.trim().is_empty() {
        return Err(
            "session GOG sans identifiant de compte : reconnecte la boutique dans \
             Paramètres → Boutiques & outils"
                .to_string(),
        );
    }
    let response = gameplay_get(
        &format!("{GAMEPLAY_URL}/clients/{product_id}/users/{user_id}/achievements"),
        token,
    )?;
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            401 | 403 => "GOG a refusé la session pour les succès : reconnecte la boutique dans \
                 Paramètres → Boutiques & outils"
                .to_string(),
            status => format!("GOG a répondu {status} pour les succès"),
        });
    }
    let body = crate::net::text(response, crate::net::MAX_JSON, "succès GOG")
        .map_err(|_| "succès GOG illisibles".to_string())?;
    parse_achievements(&body)
}

/// Nom d'utilisateur GOG du compte connecté, nécessaire à la page de profil
/// publique qui publie le temps de jeu total.
fn gog_username(tokens: &GogTokens) -> Result<String, String> {
    let response = client()?
        .get(format!("https://users.gog.com/users/{}", tokens.user_id))
        .bearer_auth(&tokens.access_token)
        .timeout(http_timeout())
        .send()
        .map_err(|_| "profil GOG injoignable pour le temps de jeu".to_string())?;
    if !response.status().is_success() {
        return Err("GOG a refusé le profil du compte pour le temps de jeu".to_string());
    }
    let body = crate::net::text(response, crate::net::MAX_JSON, "profil GOG")
        .map_err(|_| "profil GOG illisible".to_string())?;
    let root: Value =
        serde_json::from_str(&body).map_err(|_| "profil GOG illisible".to_string())?;
    root.get("username")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "profil GOG sans nom d'utilisateur".to_string())
}

fn encode_path_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Temps de jeu publié sur la page de profil publique du compte.
///
/// `gameplay.gog.com` ne documente pas de lecture agrégée des sessions ; la
/// page `/u/{pseudo}/game/{id}` publie en revanche `matchedGameStats`, avec
/// `playtime` en minutes. C'est la valeur affichée par GOG GALAXY, y compris
/// pour les parties commencées sur Windows.
fn profile_playtime(tokens: &GogTokens, product_id: &str) -> Result<u64, String> {
    let username = gog_username(tokens)?;
    let response = client()?
        .get(format!(
            "https://www.gog.com/u/{}/game/{}",
            encode_path_segment(&username),
            product_id
        ))
        .header("X-Gog-Lc", LOCALE)
        .timeout(http_timeout())
        .send()
        .map_err(|_| "profil GOG injoignable pour le temps de jeu".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "GOG a répondu {} pour le temps de jeu",
            response.status().as_u16()
        ));
    }
    let body = crate::net::text(response, crate::net::MAX_JSON, "profil GOG")
        .map_err(|_| "profil GOG illisible pour le temps de jeu".to_string())?;
    parse_profile_playtime(&body, &tokens.user_id)
}

/// Lit `window.profilesData.matchedGameStats = {"<user_id>": ...}`.
/// La valeur est un objet `{"playtime": minutes}` ou un tableau (vide si le
/// compte n'a jamais lancé le jeu).
pub fn parse_profile_playtime(html: &str, user_id: &str) -> Result<u64, String> {
    let marker = "matchedGameStats = ";
    let start = html
        .find(marker)
        .map(|index| index + marker.len())
        .ok_or_else(|| "GOG ne publie pas le temps de jeu sur ce profil".to_string())?;
    let rest = &html[start..];
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut end = None;
    for (index, character) in rest.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = Some(index + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end.ok_or_else(|| "temps de jeu GOG illisible".to_string())?;
    let root: Value =
        serde_json::from_str(&rest[..end]).map_err(|_| "temps de jeu GOG illisible".to_string())?;
    let Some(stats) = root.get(user_id) else {
        return Err("GOG ne publie pas le temps de jeu de ce compte".to_string());
    };
    let minutes = match stats {
        Value::Object(map) => map.get("playtime").and_then(Value::as_u64).unwrap_or(0),
        Value::Array(items) => items
            .iter()
            .find_map(|item| item.get("playtime").and_then(Value::as_u64))
            .unwrap_or(0),
        _ => 0,
    };
    Ok(minutes.saturating_mul(60))
}

/// Lit le temps de jeu sur les sessions authentifiées du compte. Le premier
/// appel qui répond remplace la page de profil publique.
fn sessions_playtime(
    tokens: &GogTokens,
    product_id: &str,
    fetch: &mut impl FnMut(&str, &str) -> Result<(u16, String), String>,
) -> Result<u64, String> {
    let urls = [
        format!(
            "{GAMEPLAY_URL}/games/{product_id}/users/{}/sessions",
            tokens.user_id
        ),
        format!(
            "{GAMEPLAY_URL}/clients/{product_id}/users/{}/sessions",
            tokens.user_id
        ),
    ];
    let mut last_error = None;
    for url in urls {
        match fetch(&url, &tokens.access_token) {
            Ok((status, body)) if (200..300).contains(&status) => {
                match parse_sessions_seconds(&body) {
                    Ok(seconds) => return Ok(seconds),
                    Err(error) => last_error = Some(error),
                }
            }
            Ok((401 | 403, _)) => {
                last_error = Some(
                    "GOG a refusé la session pour le temps de jeu : reconnecte la boutique \
                     dans Paramètres → Boutiques & outils"
                        .to_string(),
                );
            }
            Ok((status, _)) => {
                last_error = Some(format!("GOG a répondu {status} pour le temps de jeu"));
            }
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| "temps de jeu GOG introuvable".to_string()))
}

/// Les sessions du compte passent avant la page de profil publique. Si le
/// profil répond qu'il est privé ou n'est pas joignable, l'erreur des sessions
/// est plus utile ; un refus de session est conservé tel quel.
fn resolve_gog_playtime(
    sessions: Result<u64, String>,
    profile: impl FnOnce() -> Result<u64, String>,
) -> Result<u64, String> {
    match sessions {
        Ok(seconds) => Ok(seconds),
        Err(sessions_error) => match profile() {
            Ok(seconds) => Ok(seconds),
            Err(error) if error.contains("injoignable") => Err(sessions_error),
            Err(error) => Err(error),
        },
    }
}

/// Temps de jeu GOG, lu d'abord sur les sessions authentifiées du compte
/// (`gameplay.gog.com`, `time_sum` en minutes). Cette lecture dépend seulement
/// du jeton gogdl : elle fonctionne aussi quand le profil public est privé.
/// La page de profil publique reste un repli pour les comptes plus anciens.
pub fn gog_playtime(auth_path: &Path, product_id: &str, now: i64) -> Result<u64, String> {
    if product_id.trim().is_empty() {
        return Err("identifiant GOG vide".to_string());
    }
    let tokens = usable_tokens(auth_path, now)?;
    if tokens.user_id.trim().is_empty() {
        return Err(
            "session GOG sans identifiant de compte : reconnecte la boutique dans \
             Paramètres → Boutiques & outils"
                .to_string(),
        );
    }
    let sessions = sessions_playtime(&tokens, product_id, &mut |url, token| {
        let response = gameplay_get(url, token)?;
        let status = response.status().as_u16();
        let body = if (200..300).contains(&status) {
            crate::net::text(response, crate::net::MAX_JSON, "temps de jeu GOG")
                .map_err(|_| "temps de jeu GOG illisible".to_string())?
        } else {
            String::new()
        };
        Ok((status, body))
    });
    resolve_gog_playtime(sessions, || profile_playtime(&tokens, product_id))
}

/// Charge utile d'une session GOG, comme Heroic : début en secondes Unix et
/// durée en minutes. Les parties de moins d'une minute ne sont pas publiées.
pub fn playtime_session_payload(session_date: i64, seconds: u64) -> Option<(i64, u64)> {
    let minutes = seconds / 60;
    (minutes > 0 && session_date > 0).then_some((session_date, minutes))
}

/// Publie une session terminée sur `gameplay.gog.com`, avec la même requête
/// que Heroic. Le temps de jeu GOG reste ainsi à jour sur le compte, au lieu
/// d'être seulement relu à la prochaine ouverture de la fiche.
pub fn post_playtime_session(
    auth_path: &Path,
    product_id: &str,
    session_date: i64,
    seconds: u64,
) -> Result<(), String> {
    let Some((session_date, minutes)) = playtime_session_payload(session_date, seconds) else {
        return Ok(());
    };
    let tokens = usable_tokens(auth_path, crate::config::now_ts())?;
    if tokens.user_id.trim().is_empty() {
        return Err("session GOG sans identifiant de compte".to_string());
    }
    let response = client()?
        .post(format!(
            "{GAMEPLAY_URL}/games/{product_id}/users/{}/sessions",
            tokens.user_id
        ))
        .bearer_auth(&tokens.access_token)
        .header("X-Gog-Lc", LOCALE)
        .json(&serde_json::json!({ "session_date": session_date, "time": minutes }))
        .timeout(http_timeout())
        .send()
        .map_err(|_| "GOG injoignable pendant l'envoi de la session".to_string())?;
    let status = response.status();
    if status.is_success() {
        Ok(())
    } else if matches!(status.as_u16(), 401 | 403) {
        Err("GOG a refusé la session : reconnecte la boutique dans Paramètres".to_string())
    } else {
        Err(format!("GOG a répondu {status} pour l'envoi de la session"))
    }
}

/// Somme les sessions publiées par GOG. `time` et `time_sum` sont en minutes ;
/// `seconds` et `duration` restent acceptés tels quels.
pub fn parse_sessions_seconds(body: &str) -> Result<u64, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| "temps de jeu GOG illisible".to_string())?;
    if let Some(minutes) = root.get("time_sum").and_then(Value::as_u64) {
        return Ok(minutes.saturating_mul(60));
    }
    for pointer in ["/total_time", "/totalTime", "/playtime", "/total_playtime"] {
        if let Some(value) = root.pointer(pointer).and_then(Value::as_u64) {
            return Ok(value);
        }
    }
    let entries = root
        .get("items")
        .or_else(|| root.get("sessions"))
        .and_then(Value::as_array)
        .or_else(|| root.as_array())
        .ok_or_else(|| "temps de jeu GOG introuvable".to_string())?;
    let mut seconds: u64 = 0;
    for entry in entries {
        if let Some(value) = entry.get("seconds").and_then(Value::as_u64) {
            seconds = seconds.saturating_add(value);
            continue;
        }
        if let Some(value) = entry.get("duration").and_then(Value::as_u64) {
            seconds = seconds.saturating_add(value);
            continue;
        }
        if let Some(minutes) = entry
            .get("time")
            .or_else(|| entry.get("time_minutes"))
            .and_then(Value::as_u64)
        {
            seconds = seconds.saturating_add(minutes.saturating_mul(60));
        }
    }
    Ok(seconds)
}

fn iso8601(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let seconds = epoch.rem_euclid(86_400);
    let (year, month, day) = crate::session::civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}+00:00",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Débloque un succès GOG (`achievement_id`) au nom du compte connecté.
pub fn unlock_achievement(
    product_id: &str,
    token: &str,
    user_id: &str,
    achievement_id: &str,
    now: i64,
) -> Result<(), String> {
    if achievement_id.trim().is_empty() {
        return Err("succès GOG sans identifiant".to_string());
    }
    let response = client()?
        .post(format!(
            "{GAMEPLAY_URL}/clients/{product_id}/users/{user_id}/achievements/{achievement_id}"
        ))
        .bearer_auth(token)
        .header("X-Gog-Lc", LOCALE)
        .json(&serde_json::json!({ "date_unlocked": iso8601(now) }))
        .timeout(http_timeout())
        .send()
        .map_err(|_| "GOG injoignable pendant le déblocage du succès".to_string())?;
    if response.status().is_success() {
        return Ok(());
    }
    Err(format!(
        "GOG a refusé le déblocage du succès (HTTP {})",
        response.status().as_u16()
    ))
}

/// Succès d'un jeu GOG possesseur d'une session gogdl, renouvelée si besoin.
pub fn game_achievements(
    auth_path: &Path,
    product_id: &str,
    now: i64,
) -> Result<AchievementInfo, String> {
    let tokens = usable_tokens(auth_path, now)?;
    fetch_achievements(product_id, &tokens.access_token, &tokens.user_id)
}

/// Déblocage demandé par une session de jeu : le pont local ne connaît que la
/// clé (`ACH_WIN_THE_GAME`), la liste fournit l'identifiant numérique.
pub fn unlock_for_session(
    auth_path: &Path,
    product_id: &str,
    key: &str,
    now: i64,
) -> Result<Option<String>, String> {
    let tokens = usable_tokens(auth_path, now)?;
    let info = fetch_achievements(product_id, &tokens.access_token, &tokens.user_id)?;
    let needle = key.trim();
    let found = info.rows.iter().find(|row| {
        (!needle.is_empty() && row.key.eq_ignore_ascii_case(needle))
            || (!needle.is_empty() && row.name.eq_ignore_ascii_case(needle))
    });
    let row = found.ok_or_else(|| format!("GOG ne liste pas le succès « {needle} »"))?;
    if row.unlocked {
        return Ok(None);
    }
    unlock_achievement(
        product_id,
        &tokens.access_token,
        &tokens.user_id,
        &row.id,
        now,
    )?;
    Ok(Some(row.name.clone()))
}

pub fn to_games(entries: &[OwnedGame], fetched_at: i64) -> Vec<ProviderGame> {
    entries
        .iter()
        .map(|entry| ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Gog,
                product_id: entry.id.clone(),
            },
            title: entry.title.clone(),
            owned: true,
            install_path: None,
            install_root: None,
            custom_save_paths: Vec::new(),
            install_language: None,
            install_dlcs: Vec::new(),
            cover_url: entry.cover_url.clone(),
            install_exe: None,
            install_state: InstallState::NotInstalled,
            quark_game_id: None,
            capabilities: GameCapabilities {
                achievements: CapabilityState::Supported,
                // `gogdl save-sync` est disponible avec la session GOG.
                cloud_saves: CapabilityState::Supported,
            },
            last_synced: Some(fetched_at),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = r#"{
      "46899977096215655": {
        "access_token": "access-1",
        "expires_in": 3600,
        "token_type": "bearer",
        "scope": "",
        "session_id": "123",
        "user_id": "456",
        "refresh_token": "refresh-1",
        "loginTime": 1700000000.5
      }
    }"#;

    #[test]
    fn une_session_gog_est_publiee_en_minutes_entieres() {
        assert_eq!(
            playtime_session_payload(1_700_000_000, 125),
            Some((1_700_000_000, 2))
        );
        // Moins d'une minute ou date absente : rien à publier.
        assert_eq!(playtime_session_payload(1_700_000_000, 59), None);
        assert_eq!(playtime_session_payload(0, 3600), None);
    }

    #[test]
    fn le_temps_de_jeu_gog_somme_les_sessions_et_accepte_plusieurs_formes() {
        let body = r#"{"items":[
            {"session_date":1700000000,"time":90},
            {"session_date":1700003600,"time":30},
            {"seconds":45}
        ]}"#;
        assert_eq!(
            parse_sessions_seconds(body).unwrap(),
            90 * 60 + 30 * 60 + 45
        );
        assert_eq!(
            parse_sessions_seconds(r#"{"sessions":[{"duration":120}]}"#).unwrap(),
            120
        );
        assert_eq!(
            parse_sessions_seconds(r#"{"total_time":7200}"#).unwrap(),
            7200
        );
        assert!(parse_sessions_seconds(r#"{"items":[]}"#).unwrap() == 0);
        // Réponse agrégée de `gameplay.gog.com` : minutes, lisible avec un
        // profil privé puisque la requête porte le jeton du compte.
        assert_eq!(
            parse_sessions_seconds(r#"{"time_sum":2966}"#).unwrap(),
            2966 * 60
        );
        assert_eq!(parse_sessions_seconds(r#"{"time_sum":0}"#).unwrap(), 0);
        assert!(parse_sessions_seconds(r#"{"autre":1}"#).is_err());
    }

    #[test]
    fn la_lecture_gog_des_sessions_utilise_le_jeu_authentifie_avant_le_profil() {
        let tokens = read_tokens(SESSION).unwrap();
        let mut seen = Vec::new();
        let mut fetch = |url: &str, token: &str| {
            assert_eq!(token, "access-1");
            seen.push(url.to_string());
            if url.ends_with("/games/1207664643/users/456/sessions") {
                Ok((200, r#"{"time_sum": 120}"#.to_string()))
            } else {
                Ok((404, String::new()))
            }
        };
        assert_eq!(
            sessions_playtime(&tokens, "1207664643", &mut fetch).unwrap(),
            120 * 60
        );
        assert_eq!(seen.len(), 1);
        assert!(seen[0].contains("/games/1207664643/users/456/sessions"));
    }

    #[test]
    fn la_lecture_gog_des_sessions_signale_une_session_refusee() {
        let tokens = read_tokens(SESSION).unwrap();
        let mut fetch = |_url: &str, _token: &str| Ok((403, String::new()));
        let error = sessions_playtime(&tokens, "1207664643", &mut fetch).unwrap_err();
        assert!(error.contains("reconnecte la boutique"), "{error}");
    }

    #[test]
    fn le_temps_gog_bascule_sur_le_profil_public_si_les_sessions_manquent() {
        assert_eq!(
            resolve_gog_playtime(Err("indisponible".to_string()), || Ok(3600)).unwrap(),
            3600
        );
        assert_eq!(
            resolve_gog_playtime(Ok(120), || panic!("le profil ne doit pas être lu")).unwrap(),
            120
        );
        assert_eq!(
            resolve_gog_playtime(Err("sessions".to_string()), || Err(
                "GOG ne publie pas le temps de jeu sur ce profil".to_string()
            ))
            .unwrap_err(),
            "GOG ne publie pas le temps de jeu sur ce profil"
        );
        assert_eq!(
            resolve_gog_playtime(Err("sessions".to_string()), || Err(
                "profil GOG injoignable pour le temps de jeu".to_string()
            ))
            .unwrap_err(),
            "sessions"
        );
    }

    #[test]
    fn le_profil_gog_donne_le_temps_total_en_minutes() {
        let html = r#"<script>
            window.profilesData.matchedGameStats = {"456":{"playtime":2966,"lastSession":"2020-05-28T21:28:01+00:00"}};
        </script>"#;
        assert_eq!(parse_profile_playtime(html, "456").unwrap(), 2966 * 60);
        let vide = r#"window.profilesData.matchedGameStats = {"456":[]};"#;
        assert_eq!(parse_profile_playtime(vide, "456").unwrap(), 0);
        assert!(parse_profile_playtime(html, "999").is_err());
        assert!(parse_profile_playtime("<html></html>", "456").is_err());
    }

    #[test]
    fn session_du_fichier_gogdl_est_lue_par_client() {
        let tokens = read_tokens(SESSION).unwrap();
        assert_eq!(tokens.access_token, "access-1");
        assert_eq!(tokens.refresh_token, "refresh-1");
        assert_eq!(tokens.login_time, 1_700_000_000);
        assert_eq!(tokens.expires_in, 3600);
        assert_eq!(tokens.user_id, "456");
    }

    #[test]
    fn la_jaquette_gog_derive_de_l_image_de_boitier_et_pas_de_l_arriere_plan() {
        assert_eq!(
            cover_from_boxart(
                "https://images.gog-statics.com/32385c2c39b8715a9ccfb159ed481b55503b96526b00866f75a4af48461615a5.jpg"
            )
            .unwrap(),
            "https://images.gog-statics.com/32385c2c39b8715a9ccfb159ed481b55503b96526b00866f75a4af48461615a5_glx_vertical_cover.webp"
        );
        assert_eq!(
            cover_from_boxart("//images.gog-statics.com/abc.png").unwrap(),
            "https://images.gog-statics.com/abc_glx_vertical_cover.webp"
        );
        assert!(cover_from_boxart("pas une url").is_none());

        let body = r#"{"_links":{"boxArtImage":{"href":"https://images.gog-statics.com/hash.jpg"},"backgroundImage":{"href":"https://images.gog-statics.com/bg.jpg"}}}"#;
        assert!(
            parse_cover(body)
                .unwrap()
                .ends_with("_glx_vertical_cover.webp")
        );
        // Sans boîtier, l'illustration large reste la bonne œuvre.
        let fallback =
            r#"{"_links":{"backgroundImage":{"href":"https://images.gog-statics.com/bg.jpg"}}}"#;
        assert_eq!(
            parse_cover(fallback).unwrap(),
            "https://images.gog-statics.com/bg.jpg"
        );
        assert!(parse_cover(r#"{"_links":{}}"#).is_err());
        assert!(cover_url("pas-un-id").is_err());
        // La bannière est l'illustration large, jamais la jaquette dérivée.
        assert_eq!(
            parse_hero(body).unwrap(),
            "https://images.gog-statics.com/bg.jpg"
        );
        assert!(parse_hero(r#"{"_links":{}}"#).is_err());
        assert!(hero_url("pas-un-id").is_err());
    }

    #[test]
    fn les_succes_gog_masques_ne_sortent_qu_une_fois_debloques() {
        let body = r#"{
          "total_count": 3,
          "items": [
            {"achievement_id": "11", "achievement_key": "ACH_FIRST", "name": "Premier", "description": "Fini le niveau 1", "visible": true, "date_unlocked": "2026-01-01T00:00:00+00:00", "image_url_unlocked": "", "rarity": 42.5},
            {"achievement_id": "12", "achievement_key": "ACH_SECOND", "name": "Deuxième", "description": "Fini le niveau 2", "visible": true, "date_unlocked": null, "image_url_unlocked": "", "rarity": 7.25},
            {"achievement_id": "13", "achievement_key": "ACH_SECRET", "name": "Secret", "description": "Caché", "visible": false, "date_unlocked": null, "image_url_unlocked": ""},
            {"achievement_id": "14", "achievement_key": "ACH_SECRET_2", "name": "Secret débloqué", "description": "Caché", "visible": false, "date_unlocked": "2026-01-02T00:00:00+00:00", "image_url_unlocked": ""}
          ]
        }"#;
        let info = parse_achievements(body).unwrap();
        // Le total publié inclut les succès masqués non débloqués, mais la
        // liste ne les affiche pas : la barre suit les lignes visibles.
        assert_eq!(info.total, 3);
        assert_eq!(info.unlocked, 2);
        assert!(info.rows.iter().all(|row| row.name != "Secret"));
        assert!(
            info.rows
                .iter()
                .any(|row| row.name == "Secret débloqué" && row.id == "14")
        );
        assert_eq!(
            info.rows
                .iter()
                .find(|row| row.name == "Premier")
                .and_then(|row| row.rarity),
            Some(42.5)
        );
        assert_eq!(
            info.rows
                .iter()
                .find(|row| row.name == "Deuxième")
                .and_then(|row| row.rarity),
            Some(7.25)
        );
        assert!(parse_achievements("pas du json").is_err());
        assert!(parse_achievements("{}").is_err());
    }

    #[test]
    fn le_total_des_succes_gog_suit_les_lignes_retournees() {
        let body = r#"{
          "total_count": 4294967297,
          "items": [
            {"achievement_id": "A", "name": "A", "visible": true, "date_unlocked": null}
          ]
        }"#;
        let info = parse_achievements(body).unwrap();
        assert_eq!(info.total, 1);
        assert_eq!(info.unlocked, 0);
    }

    #[test]
    fn session_plate_et_session_absente_sont_distinguees() {
        let flat = r#"{"access_token":"a","refresh_token":"r","expires_in":3600,"loginTime":1}"#;
        assert_eq!(read_tokens(flat).unwrap().access_token, "a");
        assert!(read_tokens("{}").unwrap_err().contains("absente"));
        assert!(read_tokens("pas du json").is_err());
        // Un refus de gogdl (`{"error": true}`) n'est pas une session.
        assert!(
            read_tokens(r#"{"error": true}"#)
                .unwrap_err()
                .contains("absente")
        );
    }

    #[test]
    fn expiration_suit_login_time_et_expires_in() {
        let tokens = read_tokens(SESSION).unwrap();
        assert!(!tokens_are_expired(&tokens, 1_700_000_100));
        assert!(!tokens_are_expired(&tokens, 1_700_003_000));
        assert!(tokens_are_expired(&tokens, 1_700_003_541));
        let mut legacy = tokens.clone();
        legacy.expires_in = 0;
        assert!(!tokens_are_expired(&legacy, 2_000_000_000));
    }

    #[test]
    fn renouvellement_conserve_le_reste_du_fichier() {
        let refreshed = serde_json::json!({
            "access_token": "access-2",
            "refresh_token": "refresh-2",
            "expires_in": 3600,
            "token_type": "bearer",
            "user_id": "456",
            "session_id": "789"
        });
        let merged = merge_refreshed(SESSION, &refreshed, 1_800_000_000).unwrap();
        let tokens = read_tokens(&merged).unwrap();
        assert_eq!(tokens.access_token, "access-2");
        assert_eq!(tokens.refresh_token, "refresh-2");
        assert_eq!(tokens.login_time, 1_800_000_000);
        let root: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(
            root[CLIENT_ID].get("user_id").and_then(Value::as_str),
            Some("456")
        );
    }

    #[test]
    fn renouvellement_garde_le_format_plat_de_gogdl() {
        let flat = r#"{"access_token":"a1","refresh_token":"r1","expires_in":3600,"loginTime":1}"#;
        let refreshed = serde_json::json!({
            "access_token": "a2",
            "refresh_token": "r2",
            "expires_in": 3600,
            "user_id": "456"
        });
        let merged = merge_refreshed(flat, &refreshed, 1_800_000_000).unwrap();
        let tokens = read_tokens(&merged).unwrap();
        assert_eq!(tokens.access_token, "a2");
        assert_eq!(tokens.refresh_token, "r2");
        assert_eq!(tokens.login_time, 1_800_000_000);
        let root: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(root.get("access_token").and_then(Value::as_str), Some("a2"));
        assert!(root.get(CLIENT_ID).is_none());
    }

    #[test]
    fn la_pagination_gog_distingue_une_lecture_complete_d_une_lecture_tronquee() {
        // Dernière page annoncée par l'API : lecture complète.
        assert_eq!(
            filtered_page_step(3, 12, Some(3)),
            PageStep {
                stop: true,
                complete: true
            }
        );
        // Page vide : fin de la liste, lecture complète.
        assert_eq!(
            filtered_page_step(2, 0, None),
            PageStep {
                stop: true,
                complete: true
            }
        );
        // Page pleine avant le plafond : on continue.
        assert_eq!(
            filtered_page_step(1, 50, Some(4)),
            PageStep {
                stop: false,
                complete: false
            }
        );
        // Plafond atteint avec une page pleine et des pages annoncées :
        // la liste peut être tronquée.
        assert_eq!(
            filtered_page_step(MAX_PAGES, 50, Some(MAX_PAGES as u64 + 3)),
            PageStep {
                stop: true,
                complete: false
            }
        );
        // Sans total annoncé, une page pleine au plafond n'est pas une preuve
        // de fin : la lecture reste incomplète.
        assert_eq!(
            filtered_page_step(MAX_PAGES, 50, None),
            PageStep {
                stop: true,
                complete: false
            }
        );
    }

    #[test]
    fn identifiants_possedes_sont_numeriques_tries_et_uniques() {
        let body = r#"{"owned":[1207658924,"1423049311",1423049311,"x",null,7]}"#;
        assert_eq!(
            parse_owned_ids(body).unwrap(),
            vec!["1207658924", "1423049311", "7"]
        );
        assert!(parse_owned_ids(r#"{"owned":"nope"}"#).is_err());
        assert!(parse_owned_ids("[]").is_err());
    }

    #[test]
    fn fiches_produits_ignorent_les_dlc_et_trient_par_titre() {
        let body = r#"[
          {"id": 1, "title": "Zebra", "game_type": "game"},
          {"id": 2, "title": "alpha", "game_type": "game"},
          {"id": 3, "title": "DLC", "game_type": "dlc"},
          {"id": 4, "title": "   ", "game_type": "game"}
        ]"#;
        let games = parse_products(body).unwrap();
        assert_eq!(
            games,
            vec![
                OwnedGame {
                    id: "2".into(),
                    title: "alpha".into(),
                    cover_url: None,
                    game_type: "game".into()
                },
                OwnedGame {
                    id: "1".into(),
                    title: "Zebra".into(),
                    cover_url: None,
                    game_type: "game".into()
                }
            ]
        );
        // La liste paginée arrive sous la clé `products`.
        let page = r#"{"totalPages":1,"products":[{"id":"9","title":"Page Game"}]}"#;
        assert_eq!(
            parse_products(page).unwrap(),
            vec![OwnedGame {
                id: "9".into(),
                title: "Page Game".into(),
                cover_url: None,
                game_type: "game".into()
            }]
        );
        assert!(parse_products("nope").is_err());
    }

    #[test]
    fn les_doublons_amazon_prime_sont_nettoyes_et_fusionnes() {
        assert_eq!(
            clean_gog_title("Call of Juarez Amazon Prime"),
            "Call of Juarez"
        );
        assert_eq!(
            clean_gog_title("Call of Juarez + Amazon Prime"),
            "Call of Juarez"
        );
        assert_eq!(
            clean_gog_title("Call of Juarez (Prime Gaming)"),
            "Call of Juarez"
        );
        assert_eq!(clean_gog_title("Amazon Prime"), "Amazon Prime");
        // La minuscule de `İ` occupe deux octets : comparer la chaîne
        // minusculée puis découper l'original décalait la coupe.
        assert_eq!(clean_gog_title("İstanbul Amazon Prime"), "İstanbul");
        assert_eq!(clean_gog_title("ẞtra Jeu Prime Gaming"), "ẞtra Jeu");
        let body = r#"[
          {"id": 1, "title": "Call of Juarez", "game_type": "game"},
          {"id": 2, "title": "Call of Juarez Amazon Prime", "game_type": "game"},
          {"id": 3, "title": "Autre jeu", "game_type": "game"}
        ]"#;
        let games = parse_products(body).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "Autre jeu");
        assert_eq!(games[1].title, "Call of Juarez");
        assert_eq!(games[1].id, "1");
    }

    #[test]
    fn une_fiche_pack_ne_masque_pas_le_jeu_installable() {
        // Cas réel : Call of Juarez: Gunslinger possède une fiche « jeu » avec
        // builds et une fiche « pack » Amazon Prime sans builds. Le pack a un
        // identifiant plus petit et était conservé en premier par le tri.
        let body = r#"[
          {"id": 1662043288, "title": "Call of Juarez: Gunslinger - Amazon Prime", "game_type": "pack"},
          {"id": 2015389384, "title": "Call of Juarez: Gunslinger", "game_type": "game"}
        ]"#;
        let games = parse_products(body).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "2015389384");
        assert_eq!(games[0].title, "Call of Juarez: Gunslinger");
        assert_eq!(games[0].game_type, "game");
    }

    #[test]
    fn le_catalogue_resout_un_pack_amazon_prime_vers_le_jeu_windows() {
        // Réponse réelle du catalogue pour « Call of Juarez: Gunslinger ».
        let body = r#"{
          "products": [
            {"id": "2015389384", "title": "Call of Juarez: Gunslinger", "productType": "game", "operatingSystems": ["windows"], "coverVertical": "https://images.gog-statics.com/cover.jpg"},
            {"id": "1662043288", "title": "Call of Juarez: Gunslinger - Amazon Prime", "productType": "pack", "operatingSystems": ["windows"]}
          ]
        }"#;
        let game = parse_catalog_game(body, "Call of Juarez: Gunslinger").unwrap();
        assert_eq!(game.id, "2015389384");
        assert_eq!(game.game_type, "game");
        assert_eq!(game.title, "Call of Juarez: Gunslinger");
        assert_eq!(
            game.cover_url.as_deref(),
            Some("https://images.gog-statics.com/cover.jpg")
        );
        // Un pack de bundle ne doit jamais être confondu avec un jeu.
        assert!(parse_catalog_game(body, "Amazon Prime Bundle").is_none());
        // Pas de correspondance exacte : on ne devine pas un autre épisode.
        assert!(parse_catalog_game(body, "Call of Juarez").is_none());
    }

    #[test]
    #[ignore = "nécessite le réseau GOG"]
    fn le_vrai_pack_amazon_prime_est_resolu_vers_le_jeu_installable() {
        let pack = OwnedGame {
            id: "1662043288".into(),
            title: "Call of Juarez: Gunslinger".into(),
            cover_url: None,
            game_type: "pack".into(),
        };
        let games = resolve_pack_entries(vec![pack.clone()]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "2015389384");
        assert_eq!(games[0].game_type, "game");
        // Pack et jeu dans la même bibliothèque : une seule fiche, le jeu.
        let mut direct = pack;
        direct.id = "2015389384".into();
        direct.game_type = "game".into();
        let games = resolve_pack_entries(vec![games[0].clone(), direct]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "2015389384");
    }

    #[test]
    fn conversion_produit_une_entree_gog_sans_etat_d_installation() {
        let games = to_games(
            &[OwnedGame {
                id: "42".into(),
                title: "Game".into(),
                cover_url: None,
                game_type: "game".into(),
            }],
            99,
        );
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].key.provider, Provider::Gog);
        assert_eq!(games[0].key.product_id, "42");
        assert_eq!(games[0].install_state, InstallState::NotInstalled);
        assert_eq!(
            games[0].capabilities.achievements,
            CapabilityState::Supported
        );
        assert_eq!(games[0].last_synced, Some(99));
    }

    #[test]
    fn l_ecriture_de_session_remplace_le_fichier_avec_les_droits_utilisateur() {
        let root = std::env::temp_dir().join(format!(
            "quark-gog-session-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("gogdl-auth.json");
        write_atomic(&path, SESSION.as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SESSION);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
