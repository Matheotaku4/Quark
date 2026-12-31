//! Traduction de l'interface, sans dépendance externe.
//!
//! Les textes français restent la source dans le code : une chaîne inconnue
//! s'affiche telle quelle, ce qui évite qu'un nouveau libellé disparaisse avant
//! sa traduction. Le catalogue anglais est embarqué dans le binaire, et la
//! langue choisie est appliquée immédiatement à toute l'interface.

use crate::config::UiLanguage;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

const EN: &str = include_str!("../assets/i18n/en.json");
const ES: &str = include_str!("../assets/i18n/es.json");
const DE: &str = include_str!("../assets/i18n/de.json");
const PT: &str = include_str!("../assets/i18n/pt.json");
const RU: &str = include_str!("../assets/i18n/ru.json");

static LANGUAGE: AtomicU8 = AtomicU8::new(0);

fn catalog(text: &str) -> HashMap<String, String> {
    let pairs: HashMap<String, String> = serde_json::from_str(text).unwrap_or_default();
    pairs
        .into_iter()
        .map(|(key, value)| (normalize_key(&key), value))
        .collect()
}

static CATALOG_EN: LazyLock<HashMap<String, String>> = LazyLock::new(|| catalog(EN));
static CATALOG_ES: LazyLock<HashMap<String, String>> = LazyLock::new(|| catalog(ES));
static CATALOG_DE: LazyLock<HashMap<String, String>> = LazyLock::new(|| catalog(DE));
static CATALOG_PT: LazyLock<HashMap<String, String>> = LazyLock::new(|| catalog(PT));
static CATALOG_RU: LazyLock<HashMap<String, String>> = LazyLock::new(|| catalog(RU));

pub fn set_language(language: UiLanguage) {
    LANGUAGE.store(
        match language {
            UiLanguage::French => 0,
            UiLanguage::English => 1,
            UiLanguage::Spanish => 2,
            UiLanguage::German => 3,
            UiLanguage::Portuguese => 4,
            UiLanguage::Russian => 5,
        },
        Ordering::Relaxed,
    );
}

pub fn language() -> UiLanguage {
    match LANGUAGE.load(Ordering::Relaxed) {
        1 => UiLanguage::English,
        2 => UiLanguage::Spanish,
        3 => UiLanguage::German,
        4 => UiLanguage::Portuguese,
        5 => UiLanguage::Russian,
        _ => UiLanguage::French,
    }
}

pub fn is_english() -> bool {
    language() == UiLanguage::English
}

/// Le français, l'espagnol, l'allemand, le portugais et le russe utilisent la
/// virgule décimale ; l'anglais garde le point.
pub fn decimal_comma() -> bool {
    language() != UiLanguage::English
}

/// Formate un nombre avec un séparateur décimal adapté à la langue.
pub fn format_decimal(value: f64, decimals: usize) -> String {
    let formatted = format!("{value:.precision$}", precision = decimals);
    if decimal_comma() {
        formatted.replace('.', ",")
    } else {
        formatted
    }
}

fn current_catalog() -> Option<&'static HashMap<String, String>> {
    match language() {
        UiLanguage::French => None,
        UiLanguage::English => Some(&CATALOG_EN),
        UiLanguage::Spanish => Some(&CATALOG_ES),
        UiLanguage::German => Some(&CATALOG_DE),
        UiLanguage::Portuguese => Some(&CATALOG_PT),
        UiLanguage::Russian => Some(&CATALOG_RU),
    }
}

/// Normalise les espaces (les chaînes Rust multilignes sont repliées par le
/// compilateur) pour que la même phrase trouve toujours sa traduction.
fn normalize_key(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Traduit un texte déjà construit. En français, la chaîne est renvoyée
/// inchangée ; en anglais, le catalogue est consulté puis quelques formes
/// dynamiques courantes sont adaptées.
pub fn tr(text: &str) -> String {
    if text.is_empty() {
        return text.to_string();
    }
    let Some(catalog) = current_catalog() else {
        return text.to_string();
    };
    let key = normalize_key(text);
    if let Some(value) = catalog.get(&key) {
        return value.clone();
    }
    // Une clé absente d'une traduction secondaire retombe sur l'anglais, puis
    // sur le français : aucun libellé ne disparaît.
    if let Some(value) = CATALOG_EN.get(&key) {
        return value.clone();
    }
    if language() != UiLanguage::French {
        return dynamic_english(&key);
    }
    text.to_string()
}

/// Traduit un modèle d'interface dont les `{}` sont remplis ensuite par des
/// données. Seul le modèle est traduit : les valeurs (noms de jeux, chemins)
/// sont insérées après coup, donc jamais altérées. Les `{}` sont remplacés dans
/// l'ordre ; une valeur en trop est ignorée, un `{}` sans valeur est conservé.
pub fn tr_with(template: &str, values: &[&str]) -> String {
    let translated = tr(template);
    let mut out =
        String::with_capacity(translated.len() + values.iter().map(|v| v.len()).sum::<usize>());
    let mut rest = translated.as_str();
    for value in values {
        match rest.split_once("{}") {
            Some((before, after)) => {
                out.push_str(before);
                out.push_str(value);
                rest = after;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Quelques formes produites par `format!` ne peuvent pas figurer telles
/// quelles dans le catalogue. Ces règles restent volontairement conservatrices :
/// elles ne touchent qu'aux mots français isolés, jamais aux noms de jeux.
fn dynamic_english(text: &str) -> String {
    let mut out = text.to_string();
    let rules: [(&str, &str); 63] = [
        ("Steam Store a répondu ", "Steam Store returned "),
        ("Aucun jeu sélectionné", "No game selected"),
        ("Aucun jeu ne correspond", "No game matches"),
        ("Aucun résultat", "No results"),
        ("Aucune session enregistrée", "No session recorded"),
        ("Aucune sauvegarde", "No backup"),
        ("Aucun tag", "No tags"),
        ("Aucun téléchargement en cours", "No download in progress"),
        ("Aucun runtime trouvé", "No runtime found"),
        ("Aucun artwork", "No artwork"),
        ("Aucun exécutable", "No executable"),
        ("Aucune correspondance", "No match"),
        ("Aucune proposition", "No suggestion"),
        ("Aucune image", "No image"),
        ("Aucune variable", "No variable"),
        ("Aucune archive", "No archive"),
        ("Aucune mise à jour", "No update"),
        ("Aucune erreur", "No error"),
        ("Aucune installation", "No installation"),
        ("Aucune session", "No session"),
        ("Aucune activité", "No activity"),
        ("Aucune nouveauté", "No news"),
        ("Aucune actualité", "No news"),
        ("Dernière session", "Last session"),
        ("Dernière mise à jour", "Last update"),
        ("Temps de jeu", "Playtime"),
        ("temps de jeu", "playtime"),
        ("de jeu", "played"),
        ("en jeu", "in game"),
        ("En jeu", "In game"),
        (" heures", " hours"),
        (" heure", " hour"),
        (" minutes", " minutes"),
        (" seconde", " second"),
        (" secondes", " seconds"),
        ("Tout", "All"),
        ("Tri : ", "Sort: "),
        ("Grouper : ", "Group: "),
        ("correspondance(s)", "match(es)"),
        ("résultat(s)", "result(s)"),
        ("joueurs simultanés", "concurrent players"),
        ("jeu(x)", "game(s)"),
        ("jeux retirés", "games removed"),
        ("succès débloqués", "achievements unlocked"),
        ("sélectionné", "selected"),
        ("Mémoire résidente", "Resident memory"),
        ("Taille à télécharger", "Download size"),
        ("Taille non communiquée", "Size not provided"),
        ("Taille : calcul en cours", "Size: calculating"),
        ("calcul en cours", "calculating"),
        ("Dossier analysé : ", "Scanned folder: "),
        ("Image disque : ", "Disc image: "),
        ("Détecté : ", "Detected: "),
        (
            "Lecture du dossier impossible : ",
            "Could not read folder: ",
        ),
        ("Temps ", "Time "),
        ("Vue «", "View “"),
        (" » appliquée", "” applied"),
        (" » enregistrée", "” saved"),
        (" » supprimée", "” deleted"),
        ("Aucune ", "No "),
        ("Aucun ", "No "),
        ("Aucune", "No"),
        ("Aucun", "No"),
    ];
    for (from, to) in rules {
        if out.contains(from) {
            out = out.replace(from, to);
        }
    }
    // Formes dynamiques « 7 jeux », « 7 jeu(x) », « 1 jeu », où qu'elles
    // soient dans la chaîne. Le mot précédent doit être un nombre.
    let mut words: Vec<String> = out.split(' ').map(str::to_string).collect();
    for index in 1..words.len() {
        let count = words[index - 1]
            .trim_matches(|character: char| !character.is_ascii_digit())
            .parse::<u64>();
        let Ok(count) = count else { continue };
        let token = &words[index];
        let end = token
            .trim_end_matches(|character: char| character.is_ascii_punctuation())
            .len();
        let (suffix, punctuation) = token.split_at(end);
        let replacement = match suffix {
            "jeux" | "jeu(x)" | "jeu" => {
                if count == 1 {
                    "game"
                } else {
                    "games"
                }
            }
            _ => continue,
        };
        words[index] = format!("{replacement}{punctuation}");
    }
    out = words.join(" ");
    if out.starts_with("1 ")
        && (out.contains(" hours") || out.contains(" minutes") || out.contains(" seconds"))
    {
        out = out.replacen(" hours", " hour", 1);
        out = out.replacen(" minutes", " minute", 1);
        out = out.replacen(" seconds", " second", 1);
    }
    // Formes « N game(s) », « N match(es) », « N result(s) » : le catalogue
    // ne peut pas connaître le nombre, on choisit donc le singulier/pluriel.
    if let Some(count) = out
        .split(' ')
        .next()
        .and_then(|word| word.parse::<u64>().ok())
    {
        for (suffix, singular, plural) in [
            (" game(s)", " game", " games"),
            (" match(es)", " match", " matches"),
            (" result(s)", " result", " results"),
            (" texture(s)", " texture", " textures"),
        ] {
            if let Some(prefix) = out.strip_suffix(suffix) {
                out = format!("{prefix}{}", if count == 1 { singular } else { plural });
                break;
            }
        }
    }
    out
}

/// Résumé concret de la version courante, affiché une fois après une mise à
/// jour. Il est volontairement court : quelques phrases, pas un journal de commit.
pub fn release_summary() -> [&'static str; 6] {
    if !matches!(language(), UiLanguage::French) {
        [
            "Cloud sync keeps a journal per game and snapshots can be restored in one click, including Epic games without a custom save folder.",
            "A global search finds settings from the settings page and from the command palette.",
            "A startup health check lists configuration, folder, tool and Proton issues with guided repair actions.",
            "Installed mods can check and apply updates from Thunderstore, GameBanana and Nexus Mods while keeping their enabled state.",
            "New Steam games are imported automatically; the feature can be turned off in Settings, and a game removed from the library is not imported again.",
            "The settings page now lets you clear saved API keys, cloud conflicts are detected before launch, and the interface text follows the selected language.",
        ]
    } else {
        [
            "La synchronisation cloud tient un journal par jeu et les instantanés se restaurent en un clic, y compris pour les jeux Epic sans dossier de sauvegarde personnalisé.",
            "Une recherche globale trouve les réglages depuis la page Réglages et depuis la palette de commandes.",
            "Un bilan de santé au démarrage liste les problèmes de configuration, de dossiers, d'outils et de Proton, avec des actions de réparation guidée.",
            "Les mods installés vérifient et appliquent leurs mises à jour Thunderstore, GameBanana et Nexus Mods en gardant leur état activé ou désactivé.",
            "Les nouveaux jeux Steam sont importés automatiquement ; l'option se désactive dans les Réglages et un jeu retiré de la bibliothèque n'est pas réimporté.",
            "La page Réglages permet d'effacer les clés API enregistrées, les conflits cloud sont détectés avant le lancement et les textes de l'interface suivent la langue choisie.",
        ]
    }
}

pub fn release_title() -> String {
    if is_english() {
        format!("What's new in Quark {}", env!("CARGO_PKG_VERSION"))
    } else {
        format!("Nouveautés de Quark {}", env!("CARGO_PKG_VERSION"))
    }
}

/// Verrou partagé par tous les tests qui lisent ou changent la langue, quel que
/// soit leur module. Sans lui, un test de `game_search` pouvait lire « MB » au
/// lieu de « Mo » pendant qu'un test d'`i18n` passait brièvement en anglais.
#[cfg(test)]
pub(crate) fn language_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::MutexGuard;

    // La langue est globale au processus : les tests qui la changent doivent
    // s'exécuter l'un après l'autre, sinon l'un lit la langue posée par l'autre.
    fn language_lock() -> MutexGuard<'static, ()> {
        language_test_lock()
    }

    #[test]
    fn le_catalogue_francais_reste_complet_et_identique_a_la_source() {
        let _guard = language_lock();
        let english: HashMap<String, String> = serde_json::from_str(EN).expect("catalogue anglais");
        let french: HashMap<String, String> =
            serde_json::from_str(include_str!("../assets/i18n/fr.json"))
                .expect("catalogue français");
        assert_eq!(
            french.keys().collect::<std::collections::BTreeSet<_>>(),
            english.keys().collect::<std::collections::BTreeSet<_>>(),
            "fr.json n'a pas les mêmes clés que l'anglais"
        );
        for (key, value) in &french {
            assert_eq!(key, value, "le français doit garder la chaîne source");
        }
    }

    #[test]
    fn les_catalogues_secondaires_sont_complets() {
        let _guard = language_lock();
        let english: HashMap<String, String> = serde_json::from_str(EN).expect("catalogue anglais");
        for (nom, texte) in [
            ("espagnol", ES),
            ("allemand", DE),
            ("portugais", PT),
            ("russe", RU),
        ] {
            let catalogue: HashMap<String, String> = serde_json::from_str(texte)
                .unwrap_or_else(|error| panic!("catalogue {nom} : {error}"));
            assert_eq!(
                catalogue.keys().collect::<std::collections::BTreeSet<_>>(),
                english.keys().collect::<std::collections::BTreeSet<_>>(),
                "le catalogue {nom} n'a pas les mêmes clés que l'anglais"
            );
        }
    }

    #[test]
    fn les_titres_de_jeux_ne_sont_jamais_reecrits() {
        let _guard = language_lock();
        let titres = [
            "Tout seul",
            "Aucun regret",
            "Dernière session de nuit",
            "Temps mort",
            "Les jeux",
            "Mon jeu",
            "Un jeu de rôle",
            "7 jeux",
        ];
        for langue in [
            UiLanguage::English,
            UiLanguage::Spanish,
            UiLanguage::German,
            UiLanguage::Portuguese,
            UiLanguage::Russian,
        ] {
            set_language(langue);
            for titre in titres {
                // Les données passent par `tr_with` : aucune règle dynamique.
                assert_eq!(tr_with("{}", &[titre]), titre, "tr_with {langue:?}");
                assert_eq!(
                    tr_with("Journal · {}", &[titre])
                        .split_once(" · ")
                        .map(|(_, nom)| nom),
                    Some(titre),
                    "tr_with {langue:?}"
                );
            }
        }
        set_language(UiLanguage::French);
    }

    #[test]
    fn tr_with_traduit_le_modele_et_garde_les_valeurs() {
        let _guard = language_lock();
        set_language(UiLanguage::English);
        // Le modèle est traduit par les règles dynamiques, la valeur reste intacte.
        assert_eq!(
            tr_with("Aucun résultat pour {}", &["Tout seul"]),
            "No results pour Tout seul"
        );
        // Plusieurs valeurs, dans l'ordre ; un `{}` sans valeur est conservé.
        assert_eq!(tr_with("{} puis {}", &["A", "B"]), "A puis B");
        assert_eq!(tr_with("{} puis {}", &["A"]), "A puis {}");
        // En français, le modèle est rempli tel quel.
        set_language(UiLanguage::French);
        assert_eq!(
            tr_with("Journal · {}", &["Tout seul"]),
            "Journal · Tout seul"
        );
    }

    #[test]
    fn les_nouvelles_langues_sont_traduites() {
        let _guard = language_lock();
        set_language(UiLanguage::Spanish);
        assert_eq!(tr("Ajouter un jeu"), "Añadir un juego");
        set_language(UiLanguage::German);
        assert_eq!(tr("Ajouter un jeu"), "Spiel hinzufügen");
        set_language(UiLanguage::Portuguese);
        assert_eq!(tr("Ajouter un jeu"), "Adicionar um jogo");
        set_language(UiLanguage::Russian);
        assert_eq!(tr("Ajouter un jeu"), "Добавить игру");
        set_language(UiLanguage::French);
    }

    #[test]
    fn le_francais_reste_la_source() {
        let _guard = language_lock();
        set_language(UiLanguage::French);
        assert_eq!(tr("Ajouter un jeu"), "Ajouter un jeu");
    }

    #[test]
    fn le_catalogue_traduit_les_libelles_connus() {
        let _guard = language_lock();
        set_language(UiLanguage::English);
        assert_eq!(tr("Ajouter un jeu"), "Add a game");
        assert_eq!(tr("Paramètres"), "Settings");
        set_language(UiLanguage::French);
    }

    #[test]
    fn les_espaces_multilignes_sont_normalises() {
        let _guard = language_lock();
        assert_eq!(normalize_key("  un   texte\n   replié "), "un texte replié");
    }

    #[test]
    fn le_resume_de_version_suit_la_langue() {
        let _guard = language_lock();
        set_language(UiLanguage::French);
        assert!(release_summary()[0].starts_with("La synchronisation cloud"));
        assert!(release_summary()[1].starts_with("Une recherche globale"));
        set_language(UiLanguage::English);
        assert!(release_summary()[0].starts_with("Cloud sync keeps a journal"));
        assert!(release_summary()[1].starts_with("A global search finds settings"));
        assert!(release_title().starts_with("What's new"));
        set_language(UiLanguage::French);
    }

    #[test]
    fn les_durees_suivent_la_langue() {
        let _guard = language_lock();
        set_language(UiLanguage::English);
        assert_eq!(crate::config::human_playtime(483_120), "134.2 h");
        set_language(UiLanguage::French);
        assert_eq!(crate::config::human_playtime(483_120), "134,2 h");
    }

    #[test]
    fn une_chaine_inconnue_ne_disparait_pas() {
        let _guard = language_lock();
        set_language(UiLanguage::English);
        assert_eq!(tr("Hollow Knight"), "Hollow Knight");
        assert_eq!(tr("7 jeux"), "7 games");
        assert_eq!(tr("1 jeu"), "1 game");
        assert_eq!(tr("Bibliothèque : 12 jeux"), "Bibliothèque : 12 games");
        set_language(UiLanguage::French);
    }

    /// Clés atteintes par un `tr` dont l'argument n'est pas un littéral.
    /// `InstallProgress::label` traduit `self.stage`, et le lancement traduit
    /// le message du manifeste Ludusavi construit plus haut.
    const DYNAMIC_KEYS: &[&str] = &[
        "Préparation…",
        "Manifeste Ludusavi absent : pas de sauvegarde automatique tant qu'il n'est pas téléchargé.",
    ];

    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    /// Retire les modules `#[cfg(test)]` : leurs chaînes servent à vérifier le
    /// repli et ne sont pas des clés du catalogue.
    fn without_tests(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(position) = rest.find("#[cfg(test)]") {
            out.push_str(&rest[..position]);
            let tail = &rest[position..];
            match tail.find("\n}\n") {
                Some(end) => rest = &tail[end + 3..],
                None => rest = "",
            }
        }
        out.push_str(rest);
        out
    }

    /// Tous les littéraux d'une expression Rust (les arguments d'un `tr`).
    fn string_literals(expression: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut chars = expression.chars().peekable();
        while let Some(character) = chars.next() {
            if character != '"' {
                continue;
            }
            let mut raw = String::new();
            while let Some(next) = chars.next() {
                if next == '\\' {
                    if let Some(escaped) = chars.next() {
                        raw.push('\\');
                        raw.push(escaped);
                    }
                } else if next == '"' {
                    break;
                } else {
                    raw.push(next);
                }
            }
            out.push(decode_literal(&raw));
        }
        out
    }

    fn decode_literal(raw: &str) -> String {
        let mut out = String::new();
        let mut chars = raw.chars();
        while let Some(character) = chars.next() {
            if character != '\\' {
                out.push(character);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('u') => {
                    if chars.next() == Some('{') {
                        let hex: String = chars.by_ref().take_while(|c| *c != '}').collect();
                        if let Some(character) =
                            u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                        {
                            out.push(character);
                        }
                    }
                }
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    }

    /// Repère les appels `tr(...)` et `tr_with(...)` et renvoie leurs littéraux.
    /// `first_only` ne garde que l'appel dont l'argument commence par `"`.
    fn tr_literals(source: &str, first_only: bool) -> Vec<String> {
        let mut out = Vec::new();
        for name in ["tr_with(", "tr("] {
            let mut search = 0;
            while let Some(found) = source[search..].find(name) {
                let start = search + found;
                search = start + name.len();
                if start > 0 {
                    let previous = source.as_bytes()[start - 1];
                    if previous.is_ascii_alphanumeric() || previous == b'_' {
                        continue;
                    }
                }
                if name == "tr(" && source[start..].starts_with("tr_with(") {
                    continue;
                }
                let argument_start = start + name.len();
                let mut cursor = argument_start;
                let mut depth = 1;
                let mut in_string = false;
                let mut escaped = false;
                while cursor < source.len() && depth > 0 {
                    let character = source.as_bytes()[cursor];
                    if in_string {
                        if escaped {
                            escaped = false;
                        } else if character == b'\\' {
                            escaped = true;
                        } else if character == b'"' {
                            in_string = false;
                        }
                    } else if character == b'"' {
                        in_string = true;
                    } else if character == b'(' {
                        depth += 1;
                    } else if character == b')' {
                        depth -= 1;
                    }
                    cursor += 1;
                }
                let expression = &source[argument_start..cursor.saturating_sub(1)];
                let literals = string_literals(expression);
                if first_only {
                    if expression.trim_start().starts_with('"')
                        && let Some(first) = literals.first()
                    {
                        out.push(first.clone());
                    }
                } else {
                    out.extend(literals);
                }
            }
        }
        out
    }

    #[test]
    fn chaque_cle_traduite_est_utilisee() {
        let _guard = language_lock();
        let mut core_files = Vec::new();
        rust_files(std::path::Path::new("src"), &mut core_files);
        assert!(!core_files.is_empty(), "aucun fichier Rust trouvé");
        // L'application native appelle aussi le catalogue du cœur
        // (`quark::i18n::tr`) : ses littéraux comptent comme utilisés.
        let mut native_files = Vec::new();
        rust_files(std::path::Path::new("quark/src"), &mut native_files);

        let mut found = std::collections::BTreeSet::new();
        let mut direct = std::collections::BTreeSet::new();
        for file in core_files.iter().chain(native_files.iter()) {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            found.extend(tr_literals(&text, false));
        }
        for file in &core_files {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            direct.extend(tr_literals(&without_tests(&text), true));
        }
        assert!(!direct.is_empty(), "aucun tr(\"littéral\") trouvé");

        let catalogs: [(&str, HashMap<String, String>); 6] = [
            (
                "fr",
                serde_json::from_str(include_str!("../assets/i18n/fr.json")).unwrap(),
            ),
            ("en", serde_json::from_str(EN).unwrap()),
            ("es", serde_json::from_str(ES).unwrap()),
            ("de", serde_json::from_str(DE).unwrap()),
            ("pt", serde_json::from_str(PT).unwrap()),
            ("ru", serde_json::from_str(RU).unwrap()),
        ];
        for key in &direct {
            for (name, catalog) in &catalogs {
                assert!(
                    catalog.contains_key(key),
                    "clé {key:?} utilisée par tr() mais absente de {name}.json"
                );
            }
        }
        for key in catalogs[0].1.keys() {
            assert!(
                found.contains(key) || DYNAMIC_KEYS.contains(&key.as_str()),
                "clé morte dans les catalogues : {key:?}"
            );
        }
    }
}
