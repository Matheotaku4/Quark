//! Traductions de l'interface native (six langues).
//!
//! Les catalogues JSON embarquent les libellés de Quark. La langue active est
//! stockée dans un entier atomique et reste synchronisée avec le cœur métier
//! (`quark::i18n`) pour les messages qui en proviennent.

use quark::config::UiLanguage;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

static ACTIVE: AtomicU8 = AtomicU8::new(0);

const RAW_FR: &str = include_str!("../assets/locales/fr.json");
const RAW_EN: &str = include_str!("../assets/locales/en.json");
const RAW_ES: &str = include_str!("../assets/locales/es.json");
const RAW_DE: &str = include_str!("../assets/locales/de.json");
const RAW_PT: &str = include_str!("../assets/locales/pt.json");
const RAW_RU: &str = include_str!("../assets/locales/ru.json");

static FR: OnceLock<HashMap<String, String>> = OnceLock::new();
static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
static ES: OnceLock<HashMap<String, String>> = OnceLock::new();
static DE: OnceLock<HashMap<String, String>> = OnceLock::new();
static PT: OnceLock<HashMap<String, String>> = OnceLock::new();
static RU: OnceLock<HashMap<String, String>> = OnceLock::new();

fn index(language: UiLanguage) -> usize {
    match language {
        UiLanguage::French => 0,
        UiLanguage::English => 1,
        UiLanguage::Spanish => 2,
        UiLanguage::German => 3,
        UiLanguage::Portuguese => 4,
        UiLanguage::Russian => 5,
    }
}

fn table(language: UiLanguage) -> &'static HashMap<String, String> {
    let (cell, raw) = match language {
        UiLanguage::French => (&FR, RAW_FR),
        UiLanguage::English => (&EN, RAW_EN),
        UiLanguage::Spanish => (&ES, RAW_ES),
        UiLanguage::German => (&DE, RAW_DE),
        UiLanguage::Portuguese => (&PT, RAW_PT),
        UiLanguage::Russian => (&RU, RAW_RU),
    };
    cell.get_or_init(|| serde_json::from_str(raw).unwrap_or_default())
}

pub fn language() -> UiLanguage {
    match ACTIVE.load(Ordering::Relaxed) {
        0 => UiLanguage::French,
        1 => UiLanguage::English,
        2 => UiLanguage::Spanish,
        3 => UiLanguage::German,
        4 => UiLanguage::Portuguese,
        _ => UiLanguage::Russian,
    }
}

pub fn set_language(language: UiLanguage) {
    ACTIVE.store(index(language) as u8, Ordering::Relaxed);
    quark::i18n::set_language(language);
}

pub fn code(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::French => "fr",
        UiLanguage::English => "en",
        UiLanguage::Spanish => "es",
        UiLanguage::German => "de",
        UiLanguage::Portuguese => "pt",
        UiLanguage::Russian => "ru",
    }
}

pub fn from_code(code: &str) -> UiLanguage {
    match code.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => UiLanguage::English,
        "es" | "spanish" => UiLanguage::Spanish,
        "de" | "german" => UiLanguage::German,
        "pt" | "portuguese" => UiLanguage::Portuguese,
        "ru" | "russian" => UiLanguage::Russian,
        _ => UiLanguage::French,
    }
}

/// Langues proposées dans les réglages : (valeur de configuration, nom natif).
pub fn languages() -> Vec<(UiLanguage, &'static str)> {
    vec![
        (UiLanguage::French, "Français"),
        (UiLanguage::English, "English"),
        (UiLanguage::Spanish, "Español"),
        (UiLanguage::German, "Deutsch"),
        (UiLanguage::Portuguese, "Português"),
        (UiLanguage::Russian, "Русский"),
    ]
}

fn lookup(language: UiLanguage, key: &str) -> Option<&'static str> {
    if let Some(value) = table(language).get(key) {
        return Some(value.as_str());
    }
    if let Some(value) = table(UiLanguage::English).get(key) {
        return Some(value.as_str());
    }
    if let Some(value) = table(UiLanguage::French).get(key) {
        return Some(value.as_str());
    }
    None
}

pub fn tr_in(language: UiLanguage, key: &str) -> &'static str {
    lookup(language, key).unwrap_or_else(|| Box::leak(key.to_string().into_boxed_str()))
}

/// Traduit une clé dans la langue active. Retombe sur l'anglais puis le
/// français, puis sur la clé elle-même.
pub fn tr(key: &str) -> &'static str {
    tr_in(language(), key)
}

fn interpolate(mut text: String, args: &[(&str, &str)]) -> String {
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn tf_in(language: UiLanguage, key: &str, args: &[(&str, &str)]) -> String {
    interpolate(tr_in(language, key).to_string(), args)
}

pub fn tf(key: &str, args: &[(&str, &str)]) -> String {
    tf_in(language(), key, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_six_catalogues_sont_complets() {
        for (language, _) in languages() {
            let table = table(language);
            for key in [
                "nav.home",
                "settings.title",
                "detail.play",
                "add.title",
                "tab.overview",
            ] {
                assert!(
                    table.get(key).is_some_and(|value| !value.is_empty()),
                    "clé {key} absente en {language:?}"
                );
            }
            assert!(table.len() > 850);
        }
    }

    #[test]
    fn les_variables_sont_remplacees() {
        set_language(UiLanguage::French);
        assert_eq!(tf("library.countOne", &[("n", "1")]), "1 jeu");
        assert_eq!(tf("library.countMany", &[("n", "14")]), "14 jeux");
    }

    #[test]
    fn le_russe_est_bien_charge() {
        let ru = tr_in(UiLanguage::Russian, "detail.play");
        assert_ne!(ru, tr_in(UiLanguage::English, "detail.play"));
        assert!(ru.chars().any(|ch| ch as u32 > 1000));
    }

    #[test]
    fn une_cle_inconnue_retombe_sur_elle_meme() {
        assert_eq!(
            tr_in(UiLanguage::French, "cle.inexistante"),
            "cle.inexistante"
        );
    }
}
