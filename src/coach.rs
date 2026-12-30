//! Coach backlog : propose un jeu installé et non terminé selon un budget de
//! temps, une humeur et une envie de nouveauté ou de reprise, avec les raisons
//! de la suggestion. Le tirage reste déterministe pour un même contexte et une
//! même graine ; l'interface incrémente la graine pour proposer « un autre »
//! jeu.

use crate::collections::{CollectionRule, DAY_SECS};
use crate::config::{Game, GameStatus, Library, normalized_search, now_ts};
use serde::{Deserialize, Serialize};

/// Budget de temps disponible pour une session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimeBudget {
    #[default]
    Short,
    Hour,
    Evening,
}

impl TimeBudget {
    pub fn minutes(self) -> u32 {
        match self {
            TimeBudget::Short => 30,
            TimeBudget::Hour => 60,
            TimeBudget::Evening => 180,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            TimeBudget::Short => "short",
            TimeBudget::Hour => "hour",
            TimeBudget::Evening => "evening",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "short" => Some(TimeBudget::Short),
            "hour" => Some(TimeBudget::Hour),
            "evening" => Some(TimeBudget::Evening),
            _ => None,
        }
    }
}

/// Humeur recherchée. Les mots-clés sont comparés au texte normalisé de la
/// fiche (nom, développeur, genres, tags, description), en français comme en
/// anglais car les métadonnées viennent des deux langues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    #[default]
    Any,
    Relaxed,
    Challenge,
    Story,
    Multiplayer,
}

impl Mood {
    pub fn key(self) -> &'static str {
        match self {
            Mood::Any => "any",
            Mood::Relaxed => "relaxed",
            Mood::Challenge => "challenge",
            Mood::Story => "story",
            Mood::Multiplayer => "multiplayer",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "any" => Some(Mood::Any),
            "relaxed" => Some(Mood::Relaxed),
            "challenge" => Some(Mood::Challenge),
            "story" => Some(Mood::Story),
            "multiplayer" => Some(Mood::Multiplayer),
            _ => None,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Mood::Any => "coach.mood.any",
            Mood::Relaxed => "coach.mood.relaxed",
            Mood::Challenge => "coach.mood.challenge",
            Mood::Story => "coach.mood.story",
            Mood::Multiplayer => "coach.mood.multiplayer",
        }
    }
}

/// Envie de nouveauté ou de reprise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    #[default]
    Any,
    New,
    Replay,
}

impl Freshness {
    pub fn key(self) -> &'static str {
        match self {
            Freshness::Any => "any",
            Freshness::New => "new",
            Freshness::Replay => "replay",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "any" => Some(Freshness::Any),
            "new" => Some(Freshness::New),
            "replay" => Some(Freshness::Replay),
            _ => None,
        }
    }
}

/// Contexte choisi dans l'interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CoachContext {
    pub time: TimeBudget,
    pub mood: Mood,
    pub freshness: Freshness,
}

/// Raison lisible d'une suggestion ; les libellés sont traduits par l'UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoachReason {
    Installed,
    Backlog,
    InProgress,
    Favorite,
    NeverPlayed,
    DaysSinceLastPlay(u32),
    /// Durée moyenne des dernières sessions, en minutes.
    TypicalSession(u32),
    /// La session typique tient dans le budget, en minutes.
    FitsBudget(u32),
    Mood(Mood),
    Fresh,
    Replay,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachSuggestion {
    pub game_id: String,
    pub score: i64,
    pub reasons: Vec<CoachReason>,
}

/// Compteurs du backlog affichés à côté du coach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BacklogStats {
    pub backlog: usize,
    pub installed: usize,
    pub never_played: usize,
}

pub fn stats(library: &Library) -> BacklogStats {
    let mut stats = BacklogStats::default();
    for game in &library.games {
        if game.status == GameStatus::Backlog {
            stats.backlog += 1;
        }
        if CollectionRule::game_installed(game) {
            stats.installed += 1;
        }
        if CollectionRule::never_played(game) {
            stats.never_played += 1;
        }
    }
    stats
}

/// Durée moyenne des dernières sessions non nulles, en minutes.
pub fn typical_session_minutes(game: &Game) -> Option<u32> {
    let sessions: Vec<u64> = game
        .sessions
        .iter()
        .rev()
        .filter(|session| session.secs > 0)
        .take(10)
        .map(|session| session.secs)
        .collect();
    if sessions.is_empty() {
        return None;
    }
    let total: u64 = sessions.iter().sum();
    let average = (total + sessions.len() as u64 / 2) / sessions.len() as u64;
    Some((average / 60).max(1) as u32)
}

fn mood_matches(game: &Game, mood: Mood) -> bool {
    let keywords: &[&str] = match mood {
        Mood::Any => return false,
        Mood::Relaxed => &[
            "casual",
            "puzzle",
            "simulation",
            "platformer",
            "adventure",
            "relax",
            "cozy",
            "family",
            "familial",
            "detente",
            "contemplatif",
            "narrative",
            "visual novel",
            "point and click",
            "walking simulator",
            "gestion",
            "calme",
            "solo",
        ],
        Mood::Challenge => &[
            "action",
            "souls",
            "roguelike",
            "roguelite",
            "shooter",
            "fighting",
            "hard",
            "difficile",
            "challenge",
            "defi",
            "arcade",
            "bullet",
            "boss",
            "speedrun",
            "combat",
            "metroidvania",
            "strategy",
            "strategie",
            "tactical",
            "tactique",
        ],
        Mood::Story => &[
            "rpg",
            "adventure",
            "aventure",
            "narrative",
            "story",
            "histoire",
            "visual novel",
            "point and click",
            "walking simulator",
            "jrpg",
            "role playing",
            "mystere",
            "enquete",
            "drame",
            "recit",
        ],
        Mood::Multiplayer => &[
            "multiplayer",
            "multijoueur",
            "co-op",
            "coop",
            "cooperative",
            "cooperatif",
            "online",
            "en ligne",
            "pvp",
            "versus",
            "party",
            "competitif",
            "battle royale",
            "lan",
        ],
    };
    let haystack = normalized_search(&format!(
        "{} {} {} {} {}",
        game.name,
        game.developer,
        game.genres.join(" "),
        game.tags.join(" "),
        game.description
    ));
    keywords.iter().any(|keyword| haystack.contains(keyword))
}

fn is_candidate(game: &Game) -> bool {
    matches!(
        game.status,
        GameStatus::None | GameStatus::Backlog | GameStatus::Playing
    ) && CollectionRule::game_installed(game)
}

/// Évalue un jeu candidat : score et raisons, ou `None` s'il n'est pas éligible
/// (terminé, abandonné ou non installé).
pub fn score_game(game: &Game, context: CoachContext, now: i64) -> Option<(i64, Vec<CoachReason>)> {
    if !is_candidate(game) {
        return None;
    }
    let mut score: i64 = 0;
    let mut reasons = vec![CoachReason::Installed];
    match game.status {
        GameStatus::Backlog => {
            score += 40;
            reasons.push(CoachReason::Backlog);
        }
        GameStatus::Playing => {
            score += 25;
            reasons.push(CoachReason::InProgress);
        }
        _ => score += 20,
    }
    if game.favorite {
        score += 20;
        reasons.push(CoachReason::Favorite);
    }
    let never = CollectionRule::never_played(game);
    match context.freshness {
        Freshness::Any => {}
        Freshness::New => {
            if never || (game.status == GameStatus::Backlog && game.playtime_secs < 3600) {
                score += 30;
                reasons.push(CoachReason::Fresh);
            } else {
                score -= 10;
            }
        }
        Freshness::Replay => {
            if !never {
                score += 30;
                reasons.push(CoachReason::Replay);
            } else {
                score -= 10;
            }
        }
    }
    if never {
        score += 10;
        reasons.push(CoachReason::NeverPlayed);
    } else if let Some(last) = game.last_played {
        let days = (now.saturating_sub(last) / DAY_SECS).max(0) as u32;
        if days >= 60 {
            score += 10;
            reasons.push(CoachReason::DaysSinceLastPlay(days));
        }
    }
    if let Some(minutes) = typical_session_minutes(game) {
        reasons.push(CoachReason::TypicalSession(minutes));
        let budget = context.time.minutes();
        if minutes <= budget {
            score += 25;
            reasons.push(CoachReason::FitsBudget(budget));
        } else if minutes <= budget.saturating_mul(2) {
            score += 5;
        } else {
            score -= 15;
        }
    }
    if context.mood != Mood::Any {
        if mood_matches(game, context.mood) {
            score += 25;
            reasons.push(CoachReason::Mood(context.mood));
        } else {
            score -= 10;
        }
    }
    Some((score, reasons))
}

fn hash_str(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut mixed = value;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

/// Meilleure suggestion pour ce contexte. Le bruit déterministe dérivé de la
/// graine fait tourner les jeux de tête quand l'utilisateur demande un autre
/// choix.
pub fn recommend(
    library: &Library,
    context: CoachContext,
    seed: u64,
    now: i64,
) -> Option<CoachSuggestion> {
    recommend_excluding(library, context, seed, now, None)
}

/// Comme [`recommend`], en écartant un jeu (utilisé par « Un autre » pour
/// garantir un autre choix dès qu'un autre jeu éligible existe).
pub fn recommend_excluding(
    library: &Library,
    context: CoachContext,
    seed: u64,
    now: i64,
    exclude: Option<&str>,
) -> Option<CoachSuggestion> {
    let mut best: Option<CoachSuggestion> = None;
    for game in &library.games {
        if exclude == Some(game.id.as_str()) {
            continue;
        }
        let Some((base, reasons)) = score_game(game, context, now) else {
            continue;
        };
        let jitter = (splitmix64(seed ^ hash_str(&game.id)) % 24) as i64;
        let score = base + jitter;
        let candidate = CoachSuggestion {
            game_id: game.id.clone(),
            score,
            reasons,
        };
        let better = match &best {
            None => true,
            Some(current) => {
                score > current.score
                    || (score == current.score && candidate.game_id < current.game_id)
            }
        };
        if better {
            best = Some(candidate);
        }
    }
    best
}

/// Suggestion avec la date courante.
pub fn recommend_now(
    library: &Library,
    context: CoachContext,
    seed: u64,
) -> Option<CoachSuggestion> {
    recommend(library, context, seed, now_ts())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Installation, PlaySession};

    fn installed_game(id: &str) -> Game {
        let mut game = Game::new(id, "/bin/true");
        game.id = id.to_string();
        game
    }

    #[test]
    fn un_jeu_termine_abandonne_ou_non_installe_n_est_jamais_propose() {
        let mut finished = installed_game("finished");
        finished.status = GameStatus::Finished;
        let mut dropped = installed_game("dropped");
        dropped.status = GameStatus::Dropped;
        let mut missing = installed_game("missing");
        missing.exe.clear();
        missing.installations = vec![Installation {
            installed: false,
            ..Installation::default()
        }];
        let lib = Library {
            games: vec![finished, dropped, missing],
            ..Library::default()
        };
        assert!(recommend(&lib, CoachContext::default(), 0, 0).is_none());
    }

    #[test]
    fn le_jeu_installe_du_backlog_passe_devant_un_jeu_joue() {
        let mut backlog = installed_game("backlog");
        backlog.status = GameStatus::Backlog;
        let mut played = installed_game("played");
        played.status = GameStatus::Playing;
        played.playtime_secs = 3600;
        played.last_played = Some(1_000);
        played.sessions = vec![PlaySession {
            start: 1_000,
            secs: 3600,
            fps_avg: None,
        }];
        let lib = Library {
            games: vec![played, backlog],
            ..Library::default()
        };
        let suggestion = recommend(&lib, CoachContext::default(), 0, 10_000).unwrap();
        assert_eq!(suggestion.game_id, "backlog");
        assert!(suggestion.reasons.contains(&CoachReason::Backlog));
        assert!(suggestion.reasons.contains(&CoachReason::NeverPlayed));
    }

    #[test]
    fn le_budget_de_temps_et_la_session_typique_donnent_des_raisons() {
        let mut short = installed_game("short");
        short.sessions = vec![PlaySession {
            start: 0,
            secs: 20 * 60,
            fps_avg: None,
        }];
        short.last_played = Some(1);
        short.playtime_secs = 20 * 60;
        let mut long = installed_game("long");
        long.sessions = vec![PlaySession {
            start: 0,
            secs: 4 * 3600,
            fps_avg: None,
        }];
        long.last_played = Some(1);
        long.playtime_secs = 4 * 3600;
        let lib = Library {
            games: vec![long, short],
            ..Library::default()
        };
        let context = CoachContext {
            time: TimeBudget::Short,
            ..CoachContext::default()
        };
        let suggestion = recommend(&lib, context, 0, 10).unwrap();
        assert_eq!(suggestion.game_id, "short");
        assert!(
            suggestion
                .reasons
                .contains(&CoachReason::TypicalSession(20))
        );
        assert!(suggestion.reasons.contains(&CoachReason::FitsBudget(30)));
        assert_eq!(typical_session_minutes(&lib.games[0]), Some(240));
    }

    #[test]
    fn l_humeur_et_l_envie_orientent_la_suggestion() {
        let mut cozy = installed_game("cozy");
        cozy.genres = vec!["Puzzle".to_string()];
        cozy.description = "Un jeu de détente contemplatif".to_string();
        let mut tense = installed_game("tense");
        tense.genres = vec!["Action".to_string(), "Roguelike".to_string()];
        tense.description = "Un shooter difficile".to_string();
        let lib = Library {
            games: vec![tense, cozy],
            ..Library::default()
        };
        let relaxed = CoachContext {
            mood: Mood::Relaxed,
            ..CoachContext::default()
        };
        let suggestion = recommend(&lib, relaxed, 0, 0).unwrap();
        assert_eq!(suggestion.game_id, "cozy");
        assert!(
            suggestion
                .reasons
                .contains(&CoachReason::Mood(Mood::Relaxed))
        );
        let challenge = CoachContext {
            mood: Mood::Challenge,
            ..CoachContext::default()
        };
        let suggestion = recommend(&lib, challenge, 0, 0).unwrap();
        assert_eq!(suggestion.game_id, "tense");

        let mut old = installed_game("old");
        old.last_played = Some(1_000);
        old.playtime_secs = 60;
        old.sessions = vec![PlaySession {
            start: 1_000,
            secs: 60,
            fps_avg: None,
        }];
        let fresh = installed_game("fresh");
        let lib = Library {
            games: vec![old, fresh],
            ..Library::default()
        };
        let replay = CoachContext {
            freshness: Freshness::Replay,
            ..CoachContext::default()
        };
        let suggestion = recommend(&lib, replay, 0, 2_000_000_000).unwrap();
        assert_eq!(suggestion.game_id, "old");
        assert!(suggestion.reasons.contains(&CoachReason::Replay));
        assert!(
            suggestion
                .reasons
                .iter()
                .any(|reason| matches!(reason, CoachReason::DaysSinceLastPlay(_)))
        );
        let discovery = CoachContext {
            freshness: Freshness::New,
            ..CoachContext::default()
        };
        let suggestion = recommend(&lib, discovery, 0, 2_000_000_000).unwrap();
        assert_eq!(suggestion.game_id, "fresh");
        assert!(suggestion.reasons.contains(&CoachReason::Fresh));
    }

    #[test]
    fn le_tirage_est_deterministe_et_varie_avec_la_graine() {
        let lib = Library {
            games: vec![
                installed_game("a"),
                installed_game("b"),
                installed_game("c"),
                installed_game("d"),
            ],
            ..Library::default()
        };
        let first = recommend(&lib, CoachContext::default(), 0, 0).unwrap();
        let again = recommend(&lib, CoachContext::default(), 0, 0).unwrap();
        assert_eq!(first, again);
        let seen: std::collections::HashSet<String> = (0..24)
            .filter_map(|seed| recommend(&lib, CoachContext::default(), seed, 0))
            .map(|suggestion| suggestion.game_id)
            .collect();
        assert!(
            seen.len() >= 2,
            "les graines doivent proposer plusieurs jeux"
        );
        // « Un autre » écarte le jeu courant quand un autre jeu est éligible.
        let excluded =
            recommend_excluding(&lib, CoachContext::default(), 0, 0, Some(&first.game_id))
                .expect("autre suggestion");
        assert_ne!(excluded.game_id, first.game_id);
        assert!(recommend_excluding(&lib, CoachContext::default(), 0, 0, Some("a")).is_some());
        let single = Library {
            games: vec![installed_game("seul")],
            ..Library::default()
        };
        assert!(
            recommend_excluding(&single, CoachContext::default(), 0, 0, Some("seul")).is_none()
        );
    }

    #[test]
    fn les_statistiques_comptent_backlog_installes_et_jamais_lances() {
        let mut backlog = installed_game("backlog");
        backlog.status = GameStatus::Backlog;
        let mut played = installed_game("played");
        played.last_played = Some(5);
        played.playtime_secs = 60;
        let mut missing = installed_game("missing");
        missing.exe.clear();
        let lib = Library {
            games: vec![backlog, played, missing],
            ..Library::default()
        };
        let stats = stats(&lib);
        assert_eq!(stats.backlog, 1);
        assert_eq!(stats.installed, 2);
        assert_eq!(stats.never_played, 2);
    }
}
