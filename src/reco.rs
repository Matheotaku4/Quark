//! Recommandations locales : « Les joueurs qui ont aimé X ont aussi joué à Y ».
//!
//! Tout est calculé depuis la bibliothèque locale, sans réseau : genres, tags,
//! développeur commun et sessions jouées à la même période.

use crate::config::{Game, Library};
use std::collections::HashSet;

const SESSION_WINDOW_SECS: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recommendation {
    pub id: String,
    pub name: String,
    pub score: u32,
    pub shared_genres: Vec<String>,
    pub shared_tags: Vec<String>,
    pub session_bonus: bool,
}

fn key_list(values: &[String]) -> HashSet<String> {
    values
        .iter()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| !value.is_empty())
        .collect()
}

fn shared(a: &HashSet<String>, b: &HashSet<String>, original: &[String]) -> Vec<String> {
    let mut out: Vec<String> = original
        .iter()
        .filter(|value| {
            a.contains(&value.trim().to_lowercase()) && b.contains(&value.trim().to_lowercase())
        })
        .cloned()
        .collect();
    // Tri insensible à la casse puis dédoublonnage sur la même clé : « RPG »
    // et « rpg » ne doivent pas rester tous les deux.
    out.sort_by_key(|value| value.to_lowercase());
    let mut seen = HashSet::new();
    out.retain(|value| seen.insert(value.trim().to_lowercase()));
    out
}

/// Fin d'une session, bornée : une durée énorme dans la configuration ne doit
/// ni déborder ni rendre le calcul négatif.
fn session_end(start: i64, secs: u64) -> i64 {
    let seconds = i64::try_from(secs).unwrap_or(i64::MAX).max(0);
    start.saturating_add(seconds)
}

fn sessions_close(a: &Game, b: &Game) -> bool {
    for first in &a.sessions {
        let start = first.start;
        let end = session_end(first.start, first.secs);
        for second in &b.sessions {
            let other_start = second.start;
            let other_end = session_end(second.start, second.secs);
            if start <= other_end.saturating_add(SESSION_WINDOW_SECS)
                && other_start <= end.saturating_add(SESSION_WINDOW_SECS)
            {
                return true;
            }
        }
    }
    false
}

/// Classe les autres jeux de la bibliothèque par proximité avec `id`.
/// Seuls les jeux qui partagent au moins un signal sont retournés.
pub fn recommend(library: &Library, id: &str, limit: usize) -> Vec<Recommendation> {
    let Some(target) = library.get(id) else {
        return Vec::new();
    };
    let target_genres = key_list(&target.genres);
    let target_tags = key_list(&target.tags);
    let target_developer = target.developer.trim().to_lowercase();
    let mut out = Vec::new();
    for other in &library.games {
        if other.id == target.id {
            continue;
        }
        // « ont aussi joué » : un jeu seulement possédé n'a pas sa place ici.
        if other.playtime_secs == 0 && other.sessions.is_empty() {
            continue;
        }
        let genres = key_list(&other.genres);
        let tags = key_list(&other.tags);
        let shared_genres = shared(&target_genres, &genres, &target.genres);
        let shared_tags = shared(&target_tags, &tags, &other.tags);
        let mut score = (shared_genres.len() as u32) * 3 + (shared_tags.len() as u32) * 2;
        if !target_developer.is_empty() && other.developer.trim().to_lowercase() == target_developer
        {
            score += 1;
        }
        let session_bonus = sessions_close(target, other);
        if session_bonus {
            score += 4;
        }
        if score == 0 {
            continue;
        }
        // Un jeu effectivement joué passe devant un simple possesseur du même genre.
        if other.playtime_secs > 0 || !other.sessions.is_empty() {
            score += 1;
        }
        out.push(Recommendation {
            id: other.id.clone(),
            name: other.name.clone(),
            score,
            shared_genres,
            shared_tags,
            session_bonus,
        });
    }
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| {
                library
                    .get(&b.id)
                    .map(|g| g.playtime_secs)
                    .unwrap_or(0)
                    .cmp(&library.get(&a.id).map(|g| g.playtime_secs).unwrap_or(0))
            })
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out.truncate(limit.min(8));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PlaySession;

    fn game(id: &str, name: &str, genres: &[&str], tags: &[&str]) -> Game {
        Game {
            id: id.to_string(),
            name: name.to_string(),
            genres: genres.iter().map(|g| g.to_string()).collect(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            ..Game::default()
        }
    }

    #[test]
    fn les_jeux_qui_partagent_genres_et_tags_sont_recommandes() {
        let mut lib = Library::default();
        let mut a = game("a", "Alpha", &["RPG", "Monde ouvert"], &["Histoires"]);
        a.playtime_secs = 3600;
        let mut b = game("b", "Beta", &["rpg"], &["histoires", "Difficile"]);
        b.playtime_secs = 7200;
        let c = game("c", "Gamma", &["Course"], &[]);
        lib.games = vec![a, b, c];
        let out = recommend(&lib, "a", 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "b");
        assert_eq!(out[0].shared_genres, vec!["RPG"]);
        assert_eq!(out[0].shared_tags, vec!["histoires"]);
        assert!(out[0].score >= 5);
    }

    #[test]
    fn deux_jeux_joues_a_la_meme_periode_se_rapprochent() {
        let mut lib = Library::default();
        let mut a = game("a", "Alpha", &["Action"], &[]);
        a.sessions.push(PlaySession {
            start: 1_700_000_000,
            secs: 3600,
            fps_avg: None,
        });
        let mut b = game("b", "Beta", &["Aventure"], &[]);
        b.sessions.push(PlaySession {
            start: 1_700_200_000,
            secs: 3600,
            fps_avg: None,
        });
        let mut c = game("c", "Gamma", &["Aventure"], &[]);
        c.sessions.push(PlaySession {
            start: 1_500_000_000,
            secs: 3600,
            fps_avg: None,
        });
        lib.games = vec![a, b, c];
        let out = recommend(&lib, "a", 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "b");
        assert!(out[0].session_bonus);
    }

    #[test]
    fn le_jeu_courant_et_les_jeux_sans_rapport_sont_exclus() {
        let lib = Library {
            games: vec![
                game("a", "Alpha", &["RPG"], &["Long"]),
                game("b", "Beta", &["Sport"], &["Court"]),
            ],
            ..Library::default()
        };
        assert!(recommend(&lib, "a", 4).is_empty());
        assert!(recommend(&lib, "absent", 4).is_empty());
    }

    #[test]
    fn une_duree_enorme_ne_fait_pas_deborder_la_fenetre() {
        let mut lib = Library::default();
        let mut a = game("a", "Alpha", &["Action"], &[]);
        a.sessions.push(PlaySession {
            start: i64::MAX - 10,
            secs: u64::MAX,
            fps_avg: None,
        });
        let mut b = game("b", "Beta", &["Action"], &[]);
        b.sessions.push(PlaySession {
            start: 0,
            secs: 60,
            fps_avg: None,
        });
        let mut c = game("c", "Gamma", &["Action"], &[]);
        c.sessions.push(PlaySession {
            start: 1_700_000_000,
            secs: 60,
            fps_avg: None,
        });
        lib.games = vec![a, b, c];
        let out = recommend(&lib, "a", 4);
        assert_eq!(out.len(), 2);
        assert!(!out.iter().any(|item| item.id == "b" && item.session_bonus));
        assert!(!out.iter().any(|item| item.id == "c" && item.session_bonus));
    }

    #[test]
    fn les_tags_partages_ne_sont_pas_doublonnes_par_la_casse() {
        let mut lib = Library::default();
        let mut a = game("a", "Alpha", &["Action"], &["RPG", "rpg"]);
        a.playtime_secs = 10;
        let mut b = game("b", "Beta", &["Action"], &["rpg"]);
        b.playtime_secs = 10;
        lib.games = vec![a, b];
        let out = recommend(&lib, "a", 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].shared_tags.len(), 1);
    }

    #[test]
    fn le_meme_developpeur_est_un_signal() {
        let mut lib = Library::default();
        let mut a = game("a", "Alpha", &["Action"], &[]);
        a.developer = "Studio Test".to_string();
        let mut b = game("b", "Beta", &["Sport"], &[]);
        b.developer = "studio test".to_string();
        b.playtime_secs = 60;
        lib.games = vec![a, b];
        let out = recommend(&lib, "a", 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].score, 2);
    }
}
