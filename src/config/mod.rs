//! Configuration, bibliothèque de jeux et persistance de Quark.
//!
//! Tout vit dans deux dossiers :
//!   * `~/.config/quark/config.json`      -> réglages + jeux (lisible/éditable à la main)
//!   * `~/.local/share/quark/`            -> artworks mis en cache + préfixes Proton par défaut
//!
//! Le code est rangé par rôle dans des sous-modules ; tous les noms publics
//! restent accessibles par `quark::config::*`.

mod game;
mod library;
mod paths;
mod settings;
mod theme;
mod types;

#[cfg(test)]
mod tests;

pub use self::game::*;
pub use self::library::*;
pub use self::paths::*;
pub use self::settings::*;
pub use self::theme::*;
pub use self::types::*;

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
