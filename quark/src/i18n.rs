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

/// Repli statique d'une clé absente des catalogues : aucune allocation ni
/// fuite mémoire, même si une clé dynamique inconnue est demandée à chaque
/// image.
const MISSING_KEY: &str = "?";

pub fn tr_in(language: UiLanguage, key: &str) -> &'static str {
    lookup(language, key).unwrap_or(MISSING_KEY)
}

/// Traduit une clé dans la langue active. Retombe sur l'anglais puis le
/// français, puis sur un repli neutre (`?`) sans allouer.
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
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    #[test]
    fn les_six_catalogues_ont_les_memes_cles_et_des_textes_non_vides() {
        let catalogs = [
            (UiLanguage::French, RAW_FR),
            (UiLanguage::English, RAW_EN),
            (UiLanguage::Spanish, RAW_ES),
            (UiLanguage::German, RAW_DE),
            (UiLanguage::Portuguese, RAW_PT),
            (UiLanguage::Russian, RAW_RU),
        ];
        let mut reference: Option<BTreeSet<String>> = None;
        for (language, raw) in catalogs {
            let table: HashMap<String, String> = serde_json::from_str(raw)
                .unwrap_or_else(|error| panic!("catalogue {language:?} illisible : {error}"));
            assert!(
                table.len() > 850,
                "catalogue {language:?} trop court ({})",
                table.len()
            );
            for (key, value) in &table {
                assert!(
                    !value.trim().is_empty(),
                    "texte vide pour {key} en {language:?}"
                );
            }
            // Les catalogues suivent la règle du dépôt : clés triées en
            // ordre ASCII et indentation de deux espaces.
            let file_keys: Vec<String> = raw
                .lines()
                .filter_map(|line| {
                    let rest = line.strip_prefix("  \"")?;
                    let end = rest.find("\": ")?;
                    Some(rest[..end].to_string())
                })
                .collect();
            assert_eq!(
                file_keys.len(),
                table.len(),
                "catalogue {language:?} : clés de premier niveau mal indentées"
            );
            assert!(
                file_keys.windows(2).all(|pair| pair[0] <= pair[1]),
                "catalogue {language:?} : clés non triées"
            );
            let keys: BTreeSet<String> = table.keys().cloned().collect();
            match &reference {
                Some(expected) => assert_eq!(
                    &keys, expected,
                    "les clés de {language:?} diffèrent de celles du français"
                ),
                None => reference = Some(keys),
            }
        }
    }

    fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_sources(&path, out);
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    /// Retire les modules de test : leurs clés servent à vérifier les replis.
    fn without_tests(text: &str) -> &str {
        match text.find("\n#[cfg(test)]") {
            Some(position) => &text[..position],
            None => text,
        }
    }

    /// Extrait les clés littérales passées à `tr`, `tf`, `tr_in` et `tf_in`.
    /// Les clés construites par `format!` sont ignorées.
    fn literal_keys(text: &str) -> Vec<String> {
        let mut keys = Vec::new();
        let bytes = text.as_bytes();
        for name in ["tr_in(", "tf_in(", "tr(", "tf("] {
            let mut search = 0;
            while let Some(found) = text[search..].find(name) {
                let start = search + found;
                search = start + name.len();
                // `quark::i18n::tr` vise le catalogue du cœur (phrases sources),
                // pas les clés de l'interface native.
                if text[..start].ends_with("quark::i18n::") {
                    continue;
                }
                if start > 0 {
                    let previous = bytes[start - 1];
                    if previous.is_ascii_alphanumeric() || previous == b'_' {
                        continue;
                    }
                }
                let mut cursor = start + name.len();
                if name.starts_with("tr_in") || name.starts_with("tf_in") {
                    // Saute le premier argument (langue) jusqu'à la virgule de tête.
                    let mut depth = 0usize;
                    let mut in_string = false;
                    let mut escaped = false;
                    let mut found_comma = false;
                    while cursor < bytes.len() {
                        let byte = bytes[cursor];
                        if in_string {
                            if escaped {
                                escaped = false;
                            } else if byte == b'\\' {
                                escaped = true;
                            } else if byte == b'"' {
                                in_string = false;
                            }
                        } else if byte == b'"' {
                            in_string = true;
                        } else if matches!(byte, b'(' | b'[' | b'{') {
                            depth += 1;
                        } else if matches!(byte, b')' | b']' | b'}') {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        } else if byte == b',' && depth == 0 {
                            cursor += 1;
                            found_comma = true;
                            break;
                        }
                        cursor += 1;
                    }
                    if !found_comma {
                        continue;
                    }
                }
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if bytes.get(cursor) != Some(&b'"') {
                    continue;
                }
                cursor += 1;
                let mut raw = String::new();
                while cursor < bytes.len() {
                    let byte = bytes[cursor];
                    if byte == b'\\' && cursor + 1 < bytes.len() {
                        raw.push('\\');
                        raw.push(bytes[cursor + 1] as char);
                        cursor += 2;
                        continue;
                    }
                    if byte == b'"' {
                        break;
                    }
                    raw.push(byte as char);
                    cursor += 1;
                }
                keys.push(
                    raw.replace("\\\"", "\"")
                        .replace("\\\\", "\\")
                        .replace("\\n", "\n"),
                );
            }
        }
        keys
    }

    const CATALOGS: [(UiLanguage, &str); 6] = [
        (UiLanguage::French, RAW_FR),
        (UiLanguage::English, RAW_EN),
        (UiLanguage::Spanish, RAW_ES),
        (UiLanguage::German, RAW_DE),
        (UiLanguage::Portuguese, RAW_PT),
        (UiLanguage::Russian, RAW_RU),
    ];

    fn catalog(language: UiLanguage, raw: &str) -> HashMap<String, String> {
        serde_json::from_str(raw)
            .unwrap_or_else(|error| panic!("catalogue {language:?} illisible : {error}"))
    }

    /// Noms de variables `{nom}` d'un texte, dans l'ordre d'apparition.
    fn placeholders(text: &str) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                break;
            };
            let name = &after[..end];
            if !name.is_empty()
                && name
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                names.insert(name.to_string());
            }
            rest = &after[end + 1..];
        }
        names
    }

    /// Motifs `tr(&format!("…"))` et `tf(&format!("…"))` hors tests.
    fn dynamic_patterns(text: &str) -> Vec<String> {
        let mut patterns = Vec::new();
        for name in ["tr_in(", "tf_in(", "tr(", "tf("] {
            let mut search = 0;
            while let Some(found) = text[search..].find(name) {
                let start = search + found;
                search = start + name.len();
                if start > 0 {
                    let previous = text.as_bytes()[start - 1];
                    if previous.is_ascii_alphanumeric() || previous == b'_' {
                        continue;
                    }
                }
                if text[..start].ends_with("quark::i18n::") {
                    continue;
                }
                let rest = text[search..].trim_start();
                let Some(after_amp) = rest.strip_prefix("&format!(") else {
                    continue;
                };
                let after = after_amp.trim_start();
                let Some(body) = after.strip_prefix('"') else {
                    continue;
                };
                let Some(end) = body.find('"') else {
                    continue;
                };
                patterns.push(body[..end].to_string());
            }
        }
        patterns
    }

    /// Compare un motif à jokers `{…}` à une clé réelle : chaque joker couvre
    /// au moins un caractère.
    fn wildcard_match(pattern: &str, key: &str) -> bool {
        let chunks: Vec<&str> = pattern
            .split(['{', '}'])
            .enumerate()
            .filter(|(index, _)| index % 2 == 0)
            .map(|(_, chunk)| chunk)
            .collect();
        let Some((first, rest)) = chunks.split_first() else {
            return false;
        };
        let Some((last, middle)) = rest.split_last() else {
            return pattern == key && !pattern.contains('{');
        };
        let Some(mut position) = key.strip_prefix(first).map(|_| first.len()) else {
            return false;
        };
        for chunk in middle {
            let Some(found) = key[position..].find(chunk) else {
                return false;
            };
            position += found + chunk.len() + 1;
            if position > key.len() {
                return false;
            }
        }
        key.len() > position + last.len() && key.ends_with(last)
    }

    #[test]
    fn les_placeholders_sont_identiques_dans_les_six_catalogues() {
        let reference = catalog(UiLanguage::French, RAW_FR);
        let mut checked = 0usize;
        for (key, value) in &reference {
            let expected = placeholders(value);
            if expected.is_empty() {
                continue;
            }
            checked += 1;
            for (language, raw) in CATALOGS {
                let table = catalog(language, raw);
                let translated = table
                    .get(key)
                    .unwrap_or_else(|| panic!("clé {key} absente en {language:?}"));
                assert_eq!(
                    placeholders(translated),
                    expected,
                    "placeholders différents pour {key} en {language:?}"
                );
            }
        }
        assert!(checked > 100, "trop peu de clés à placeholders ({checked})");
    }

    #[test]
    fn les_cles_dynamiques_du_code_existent_dans_les_six_catalogues() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_sources(&root, &mut files);
        let mut patterns = BTreeSet::new();
        for file in &files {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            for pattern in dynamic_patterns(without_tests(&text)) {
                patterns.insert(pattern);
            }
        }
        assert!(
            patterns.len() >= 5,
            "trop peu de motifs dynamiques trouvés ({})",
            patterns.len()
        );
        for pattern in &patterns {
            for (language, raw) in CATALOGS {
                let table = catalog(language, raw);
                assert!(
                    table.keys().any(|key| wildcard_match(pattern, key)),
                    "motif dynamique {pattern:?} sans aucune clé en {language:?}"
                );
            }
        }
    }

    #[test]
    fn chaque_cle_litterale_du_code_existe_dans_les_six_catalogues() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_sources(&root, &mut files);
        assert!(!files.is_empty(), "aucun fichier source trouvé");
        let mut checked = 0usize;
        for file in &files {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            for key in literal_keys(without_tests(&text)) {
                for (language, _) in languages() {
                    assert!(
                        table(language).contains_key(&key),
                        "clé {key:?} utilisée dans {} mais absente en {language:?}",
                        file.display()
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 500, "trop peu de clés vérifiées ({checked})");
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
    fn une_cle_inconnue_retombe_sur_un_repli_statique_sans_fuite() {
        let first = tr_in(UiLanguage::French, "cle.inexistante");
        let second = tr_in(UiLanguage::English, "autre.cle.absente");
        assert_eq!(first, "?");
        assert_eq!(second, "?");
        // Même adresse à chaque appel : aucune chaîne allouée ni fuitée.
        assert!(std::ptr::eq(first, second));
    }
}
