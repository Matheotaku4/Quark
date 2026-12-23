//! Statistiques de jeu, calculées à partir de l'historique des sessions.
//!
//! Quark garde chaque session terminée (`Game::sessions` : début + durée) en
//! plus du temps total : c'est ce qui permet les heures par semaine, le
//! calendrier de chaleur et la série de jours consécutifs, sans aucun service
//! externe.

use crate::config::{Library, PlaySession, now_ts};
use crate::session::civil_from_days;
use serde::Serialize;

/// Noms de mois abrégés, pour les libellés du calendrier.
pub const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

pub const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const MONTHS_ES: [&str; 12] = [
    "ene.", "feb.", "mar.", "abr.", "may.", "jun.", "jul.", "ago.", "sept.", "oct.", "nov.", "dic.",
];

const MONTHS_DE: [&str; 12] = [
    "Jan", "Feb", "März", "Apr", "Mai", "Juni", "Juli", "Aug", "Sept", "Okt", "Nov", "Dez",
];

const MONTHS_PT: [&str; 12] = [
    "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez.",
];

const MONTHS_RU: [&str; 12] = [
    "янв.",
    "февр.",
    "март",
    "апр.",
    "май",
    "июнь",
    "июль",
    "авг.",
    "сент.",
    "окт.",
    "нояб.",
    "дек.",
];

fn months() -> &'static [&'static str; 12] {
    match crate::i18n::language() {
        crate::config::UiLanguage::French => &MONTHS,
        crate::config::UiLanguage::English => &MONTHS_EN,
        crate::config::UiLanguage::Spanish => &MONTHS_ES,
        crate::config::UiLanguage::German => &MONTHS_DE,
        crate::config::UiLanguage::Portuguese => &MONTHS_PT,
        crate::config::UiLanguage::Russian => &MONTHS_RU,
    }
}

/// Numéro du jour depuis l'époque Unix (UTC).
pub fn day_of(ts: i64) -> i64 {
    ts.div_euclid(86_400)
}

/// Jour de la semaine d'un numéro de jour (0 = lundi, 6 = dimanche).
pub fn weekday(day: i64) -> usize {
    // Le 1er janvier 1970 était un jeudi (3 en comptant lundi = 0).
    (day + 3).rem_euclid(7) as usize
}

pub fn weekday_label(day: usize) -> &'static str {
    let labels = match crate::i18n::language() {
        crate::config::UiLanguage::French => ["L", "M", "M", "J", "V", "S", "D"],
        crate::config::UiLanguage::English => ["M", "T", "W", "T", "F", "S", "S"],
        crate::config::UiLanguage::Spanish => ["L", "M", "X", "J", "V", "S", "D"],
        crate::config::UiLanguage::German => ["M", "D", "M", "D", "F", "S", "S"],
        crate::config::UiLanguage::Portuguese => ["S", "T", "Q", "Q", "S", "S", "D"],
        crate::config::UiLanguage::Russian => ["П", "В", "С", "Ч", "П", "С", "В"],
    };
    labels[day.min(6)]
}

/// « 28 oct. » / « Oct 28 » / « 28 oct. » / « 28. Okt » pour un numéro de jour.
pub fn date_label(day: i64) -> String {
    let (_, month, dom) = civil_from_days(day);
    let month = (month as usize).clamp(1, 12) - 1;
    let name = months()[month];
    if crate::i18n::is_english() {
        format!("{name} {dom}")
    } else if crate::i18n::language() == crate::config::UiLanguage::German {
        format!("{dom}. {name}")
    } else {
        format!("{dom} {name}")
    }
}

/// « oct. 2026 » : libellé court pour l'axe du calendrier.
pub fn month_short(day: i64) -> String {
    let (year, month, _) = civil_from_days(day);
    let month = (month as usize).clamp(1, 12) - 1;
    format!("{} {year}", months()[month])
}

/// Durée par jour : la session est comptée le jour où elle a commencé.
pub fn per_day(sessions: &[PlaySession]) -> std::collections::HashMap<i64, u64> {
    let mut days = std::collections::HashMap::new();
    for session in sessions {
        *days.entry(day_of(session.start)).or_insert(0) += session.secs;
    }
    days
}

/// Lundi du jour donné.
pub fn week_start(day: i64) -> i64 {
    day - weekday(day) as i64
}

/// Durée par semaine (lundi de la semaine, durée), de la plus ancienne à la
/// plus récente, `count` semaines en tout.
pub fn weeks(sessions: &[PlaySession], count: usize) -> Vec<(i64, u64)> {
    let count = count.max(1);
    let current = week_start(day_of(now_ts()));
    let first = current - (count as i64 - 1) * 7;
    let mut buckets = vec![0u64; count];
    for session in sessions {
        let start = week_start(day_of(session.start));
        if start < first || start > current {
            continue;
        }
        let index = ((start - first) / 7) as usize;
        if let Some(bucket) = buckets.get_mut(index) {
            *bucket += session.secs;
        }
    }
    (0..count)
        .map(|index| (first + index as i64 * 7, buckets[index]))
        .collect()
}

/// Calendrier de chaleur : `weeks` colonnes de 7 jours, la dernière colonne
/// étant la semaine en cours.
pub struct Heatmap {
    /// `cells[week][weekday]`, en secondes jouées.
    pub cells: Vec<Vec<u64>>,
    /// Numéro de jour du lundi de la première colonne.
    pub first_day: i64,
    /// Durée maximale d'une case, pour l'échelle de couleur.
    pub max: u64,
}

pub fn heatmap(sessions: &[PlaySession], weeks: usize) -> Heatmap {
    let weeks = weeks.max(1);
    let current = week_start(day_of(now_ts()));
    let first_day = current - (weeks as i64 - 1) * 7;
    let mut cells = vec![vec![0u64; 7]; weeks];
    let mut max = 0u64;
    for session in sessions {
        let day = day_of(session.start);
        if day < first_day || day > current + 6 {
            continue;
        }
        let week = ((day - first_day) / 7) as usize;
        let slot = weekday(day);
        if let Some(cell) = cells.get_mut(week).and_then(|week| week.get_mut(slot)) {
            *cell += session.secs;
            max = max.max(*cell);
        }
    }
    Heatmap {
        cells,
        first_day,
        max,
    }
}

/// Jours consécutifs avec au moins une session, en remontant depuis
/// aujourd'hui. Un jour sans session terminé la série ; aujourd'hui peut être
/// vide sans la casser (on joue rarement avant midi).
pub fn streak(sessions: &[PlaySession]) -> u32 {
    let days = per_day(sessions);
    if days.is_empty() {
        return 0;
    }
    let today = day_of(now_ts());
    let mut cursor = if days.contains_key(&today) {
        today
    } else {
        today - 1
    };
    let mut count = 0;
    while days.contains_key(&cursor) {
        count += 1;
        cursor -= 1;
    }
    count
}

/// Jeux les plus joués de la bibliothèque (nom, secondes), décroissant.
pub fn top_games(lib: &Library, limit: usize) -> Vec<(String, u64)> {
    let mut games: Vec<(String, u64)> = lib
        .games
        .iter()
        .filter(|game| game.playtime_secs > 0)
        .map(|game| (game.name.clone(), game.playtime_secs))
        .collect();
    games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    games.truncate(limit.max(1));
    games
}

/// Un jeu dans le récapitulatif annuel.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WrappedGame {
    pub id: String,
    pub name: String,
    pub secs: u64,
    pub sessions: u64,
}

/// Données du « Quark Wrapped » : un bilan d'une année de jeu, calculé
/// uniquement depuis l'historique local des sessions.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Wrapped {
    pub year: i64,
    /// Années qui ont au moins une session, de la plus récente à la plus
    /// ancienne. Sert au sélecteur de l'interface.
    pub years: Vec<i64>,
    pub total_secs: u64,
    pub sessions: u64,
    pub games_played: u64,
    pub days_played: u64,
    pub best_streak: u64,
    pub top_games: Vec<WrappedGame>,
    pub top_genre: String,
    pub best_day_secs: u64,
    /// Minuit du meilleur jour, pour un libellé local dans l'interface.
    pub best_day_ts: i64,
    pub longest_secs: u64,
    pub longest_game: String,
    pub months: Vec<u64>,
}

pub fn year_of(ts: i64) -> i64 {
    civil_from_days(day_of(ts)).0
}

fn current_year() -> i64 {
    year_of(now_ts())
}

/// Années présentes dans l'historique, la plus récente d'abord.
pub fn wrapped_years(lib: &Library) -> Vec<i64> {
    let mut years: Vec<i64> = lib
        .games
        .iter()
        .flat_map(|game| game.sessions.iter())
        .map(|session| year_of(session.start))
        .collect();
    years.sort_unstable_by(|left, right| right.cmp(left));
    years.dedup();
    years
}

fn longest_streak(mut days: Vec<i64>) -> u64 {
    days.sort_unstable();
    days.dedup();
    let mut best = 0u64;
    let mut current = 0u64;
    let mut previous = None;
    for day in days {
        current = if previous.is_some_and(|last| day == last + 1) {
            current + 1
        } else {
            1
        };
        previous = Some(day);
        best = best.max(current);
    }
    best
}

/// Bilan de l'année demandée, ou de l'année la plus récente de l'historique.
pub fn wrapped(lib: &Library, year: Option<i64>) -> Wrapped {
    let years = wrapped_years(lib);
    let year = year.unwrap_or_else(|| years.first().copied().unwrap_or_else(current_year));
    let mut total_secs = 0u64;
    let mut sessions = 0u64;
    let mut months = vec![0u64; 12];
    let mut days = Vec::new();
    let mut per_day: std::collections::HashMap<i64, u64> = std::collections::HashMap::new();
    let mut games: std::collections::HashMap<&str, (u64, u64)> = std::collections::HashMap::new();
    let mut genres: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();
    let mut longest_secs = 0u64;
    let mut longest_game = String::new();
    for game in &lib.games {
        for session in &game.sessions {
            if year_of(session.start) != year {
                continue;
            }
            let day = day_of(session.start);
            total_secs += session.secs;
            sessions += 1;
            days.push(day);
            *per_day.entry(day).or_insert(0) += session.secs;
            let month = (civil_from_days(day).1 as usize).clamp(1, 12) - 1;
            months[month] += session.secs;
            let entry = games.entry(game.id.as_str()).or_insert((0, 0));
            entry.0 += session.secs;
            entry.1 += 1;
            if let Some(genre) = game.genres.first().filter(|genre| !genre.trim().is_empty()) {
                *genres.entry(genre.as_str()).or_insert(0) += session.secs;
            }
            if session.secs > longest_secs {
                longest_secs = session.secs;
                longest_game = game.name.clone();
            }
        }
    }
    let mut top_games: Vec<WrappedGame> = games
        .into_iter()
        .filter_map(|(id, (secs, count))| {
            let game = lib.get(id)?;
            Some(WrappedGame {
                id: id.to_string(),
                name: game.name.clone(),
                secs,
                sessions: count,
            })
        })
        .collect();
    top_games.sort_by(|left, right| {
        right
            .secs
            .cmp(&left.secs)
            .then_with(|| left.name.cmp(&right.name))
    });
    let games_played = top_games.len() as u64;
    top_games.truncate(5);
    let top_genre = genres
        .into_iter()
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(left.0)))
        .map(|(genre, _)| genre.to_string())
        .unwrap_or_default();
    let (best_day, best_day_secs) = per_day
        .into_iter()
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
        .unwrap_or((0, 0));
    days.sort_unstable();
    days.dedup();
    let days_played = days.len() as u64;
    let best_streak = longest_streak(days);
    Wrapped {
        year,
        years,
        total_secs,
        sessions,
        games_played,
        days_played,
        best_streak,
        top_games,
        top_genre,
        best_day_secs,
        best_day_ts: best_day * 86_400,
        longest_secs,
        longest_game,
        months,
    }
}

/// « 2 h 15 » : durée lisible pour une case de calendrier.
pub fn human(secs: u64) -> String {
    if secs < 60 {
        format!("{} s", secs)
    } else if secs < 3600 {
        format!("{} min", secs / 60)
    } else {
        let hours = secs / 3600;
        let minutes = (secs % 3600) / 60;
        if minutes == 0 {
            format!("{hours} h")
        } else {
            format!("{hours} h {minutes:02}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day_offset: i64, secs: u64) -> PlaySession {
        PlaySession {
            start: now_ts() + day_offset * 86_400,
            secs,
            fps_avg: None,
        }
    }

    #[test]
    fn le_lundi_commence_la_semaine() {
        // 1er janvier 1970 = jeudi.
        assert_eq!(weekday(0), 3);
        assert_eq!(weekday(4), 0);
        assert_eq!(week_start(4), 4);
        assert_eq!(week_start(6), 4);
    }

    #[test]
    fn les_heures_par_semaine_regroupent_les_sessions() {
        // 8 semaines = 56 jours : la session d'il y a 70 jours est hors fenêtre.
        let sessions = vec![at(0, 3600), at(-1, 1800), at(-70, 7200)];
        let buckets = weeks(&sessions, 8);
        assert_eq!(buckets.len(), 8);
        let total: u64 = buckets.iter().map(|(_, secs)| *secs).sum();
        assert_eq!(total, 5400);
    }

    #[test]
    fn la_serie_compte_les_jours_consecutifs() {
        assert_eq!(streak(&[]), 0);
        // Deux jours de suite jusqu'à aujourd'hui, puis un trou.
        assert_eq!(streak(&[at(0, 60), at(-1, 60), at(-3, 60)]), 2);
        // Rien aujourd'hui : hier compte encore, la série n'est pas cassée.
        assert_eq!(streak(&[at(-1, 60), at(-2, 60)]), 2);
        // Trou d'un jour : la série s'arrête.
        assert_eq!(streak(&[at(0, 60), at(-2, 60)]), 1);
    }

    #[test]
    fn la_chaleur_place_les_jours_dans_la_bonne_case() {
        let map = heatmap(&[at(0, 120)], 4);
        assert_eq!(map.cells.len(), 4);
        let today = day_of(now_ts());
        assert!(map.first_day <= today);
        assert_eq!(today - map.first_day, 3 * 7 + weekday(today) as i64);
        assert_eq!(map.max, 120);
        assert_eq!(map.cells[3][weekday(today)], 120);
    }

    #[test]
    fn le_wrapped_regroupe_une_annee_de_sessions() {
        use crate::config::{Game, Library};
        let now = now_ts();
        let year = year_of(now);
        let mut hades = Game {
            id: "hades".into(),
            name: "Hades".into(),
            genres: vec!["Roguelike".into()],
            ..Game::default()
        };
        hades.sessions = vec![
            PlaySession {
                start: now,
                secs: 3600,
                fps_avg: None,
            },
            PlaySession {
                start: now,
                secs: 1800,
                fps_avg: None,
            },
        ];
        let mut celeste = Game {
            id: "celeste".into(),
            name: "Celeste".into(),
            genres: vec!["Platformer".into()],
            ..Game::default()
        };
        celeste.sessions = vec![PlaySession {
            start: now,
            secs: 7200,
            fps_avg: None,
        }];
        let lib = Library {
            games: vec![hades, celeste],
            ..Library::default()
        };
        let report = wrapped(&lib, Some(year));
        assert_eq!(report.total_secs, 12_600);
        assert_eq!(report.sessions, 3);
        assert_eq!(report.games_played, 2);
        assert_eq!(report.days_played, 1);
        assert_eq!(report.top_games[0].name, "Celeste");
        assert_eq!(report.top_genre, "Platformer");
        assert_eq!(report.best_day_secs, 12_600);
        assert_eq!(report.months.iter().sum::<u64>(), 12_600);
        assert!(report.years.contains(&year));
        assert!(wrapped_years(&lib).contains(&year));
    }

    #[test]
    fn les_libelles_de_date_sont_lisibles() {
        use crate::config::UiLanguage;
        let _guard = crate::i18n::language_test_lock();
        // 28 octobre 2026 = jour 20754 (1 793 196 300 / 86 400).
        crate::i18n::set_language(UiLanguage::French);
        assert_eq!(date_label(20_754), "28 oct.");
        assert_eq!(month_short(20_754), "oct. 2026");
        crate::i18n::set_language(UiLanguage::English);
        assert_eq!(date_label(20_754), "Oct 28");
        assert_eq!(month_short(20_754), "Oct 2026");
        crate::i18n::set_language(UiLanguage::Spanish);
        assert_eq!(date_label(20_754), "28 oct.");
        crate::i18n::set_language(UiLanguage::German);
        assert_eq!(date_label(20_754), "28. Okt");
        assert_eq!(month_short(20_754), "Okt 2026");
        crate::i18n::set_language(UiLanguage::Portuguese);
        assert_eq!(date_label(20_754), "28 out.");
        crate::i18n::set_language(UiLanguage::French);
        assert_eq!(human(7_500), "2 h 05");
    }
}
