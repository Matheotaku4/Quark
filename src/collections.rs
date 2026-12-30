//! Collections intelligentes : des règles déclaratives (boutique, statut,
//! favori, tag, genre, installation, temps de jeu, ancienneté) évaluées à la
//! demande sur la bibliothèque, sans jamais dupliquer les fiches de jeu.
//!
//! Une collection vide ne correspond à aucun jeu. Les règles se combinent en
//! ET (`All`) ou en OU (`Any`). Les noms de tags et de genres sont comparés
//! avec la même normalisation que la recherche (casse et accents ignorés).

use crate::config::{Game, GameStatus, Library, new_id, normalized_search, now_ts};
use crate::providers::Provider;
use serde::{Deserialize, Serialize};

/// Durée d'une journée en secondes, pour les règles d'ancienneté.
pub const DAY_SECS: i64 = 86_400;

/// Clés des boutiques reconnues par la règle `Store`, dans l'ordre d'affichage.
pub const STORES: [&str; 5] = ["steam", "epic", "gog", "itch", "local"];

/// Clés des types de règles, dans l'ordre du sélecteur.
pub const RULE_KINDS: [&str; 10] = [
    "store",
    "status",
    "favorite",
    "tag",
    "genre",
    "installed",
    "min_playtime",
    "max_playtime",
    "not_played_for",
    "never_played",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CollectionMode {
    /// Toutes les règles doivent correspondre.
    #[default]
    All,
    /// Au moins une règle suffit.
    Any,
}

impl CollectionMode {
    pub fn key(self) -> &'static str {
        match self {
            CollectionMode::All => "all",
            CollectionMode::Any => "any",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "all" => Some(CollectionMode::All),
            "any" => Some(CollectionMode::Any),
            _ => None,
        }
    }
}

/// Une règle de collection. Le tag serde `kind` rend le format lisible et
/// stable dans `config.json` et les profils exportés.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CollectionRule {
    /// Édition provenant d'une boutique (`steam`, `epic`, `gog`, `itch`) ou
    /// ajoutée à la main (`local`).
    Store {
        value: String,
    },
    Status {
        value: GameStatus,
    },
    Favorite {
        value: bool,
    },
    Tag {
        value: String,
    },
    Genre {
        value: String,
    },
    Installed {
        value: bool,
    },
    /// Temps de jeu cumulé minimal, en minutes.
    MinPlaytime {
        minutes: u32,
    },
    /// Temps de jeu cumulé maximal, en minutes.
    MaxPlaytime {
        minutes: u32,
    },
    /// Dernier lancement il y a au moins `days` jours. Un jeu jamais lancé
    /// correspond aussi (aucune session dans la période).
    NotPlayedFor {
        days: u32,
    },
    /// Jeu jamais lancé (aucune session, aucun temps de jeu enregistré).
    NeverPlayed,
}

impl CollectionRule {
    pub fn kind(&self) -> &'static str {
        match self {
            CollectionRule::Store { .. } => "store",
            CollectionRule::Status { .. } => "status",
            CollectionRule::Favorite { .. } => "favorite",
            CollectionRule::Tag { .. } => "tag",
            CollectionRule::Genre { .. } => "genre",
            CollectionRule::Installed { .. } => "installed",
            CollectionRule::MinPlaytime { .. } => "min_playtime",
            CollectionRule::MaxPlaytime { .. } => "max_playtime",
            CollectionRule::NotPlayedFor { .. } => "not_played_for",
            CollectionRule::NeverPlayed => "never_played",
        }
    }

    /// Règle par défaut proposée quand l'utilisateur ajoute un type de règle.
    pub fn from_kind(kind: &str) -> Option<Self> {
        Some(match kind {
            "store" => CollectionRule::Store {
                value: "steam".to_string(),
            },
            "status" => CollectionRule::Status {
                value: GameStatus::Backlog,
            },
            "favorite" => CollectionRule::Favorite { value: true },
            "tag" => CollectionRule::Tag {
                value: String::new(),
            },
            "genre" => CollectionRule::Genre {
                value: String::new(),
            },
            "installed" => CollectionRule::Installed { value: true },
            "min_playtime" => CollectionRule::MinPlaytime { minutes: 60 },
            "max_playtime" => CollectionRule::MaxPlaytime { minutes: 600 },
            "not_played_for" => CollectionRule::NotPlayedFor { days: 180 },
            "never_played" => CollectionRule::NeverPlayed,
            _ => return None,
        })
    }

    /// Un jeu est installé s'il a au moins une édition marquée installée, ou
    /// à défaut (fiche ancienne sans installations) un exécutable renseigné.
    pub fn game_installed(game: &Game) -> bool {
        if game.installations.is_empty() {
            return !game.exe.trim().is_empty();
        }
        game.installations
            .iter()
            .any(|installation| installation.installed)
    }

    /// Un jeu n'a jamais été lancé s'il n'a ni session, ni temps de jeu, ni
    /// date de dernier lancement.
    pub fn never_played(game: &Game) -> bool {
        game.last_played.is_none() && game.playtime_secs == 0 && game.sessions.is_empty()
    }

    pub fn matches(&self, game: &Game, now: i64) -> bool {
        match self {
            CollectionRule::Store { value } => {
                let wanted = value.trim().to_ascii_lowercase();
                if game.installations.is_empty() {
                    return wanted == "local";
                }
                game.installations
                    .iter()
                    .any(|installation| installation.slug() == wanted)
            }
            CollectionRule::Status { value } => game.status == *value,
            CollectionRule::Favorite { value } => game.favorite == *value,
            CollectionRule::Tag { value } => {
                let wanted = normalized_search(value.trim());
                !wanted.is_empty()
                    && game
                        .tags
                        .iter()
                        .any(|tag| normalized_search(tag.trim()) == wanted)
            }
            CollectionRule::Genre { value } => {
                let wanted = normalized_search(value.trim());
                !wanted.is_empty()
                    && game
                        .genres
                        .iter()
                        .any(|genre| normalized_search(genre.trim()) == wanted)
            }
            CollectionRule::Installed { value } => Self::game_installed(game) == *value,
            CollectionRule::MinPlaytime { minutes } => {
                game.playtime_secs >= u64::from(*minutes) * 60
            }
            CollectionRule::MaxPlaytime { minutes } => {
                game.playtime_secs <= u64::from(*minutes) * 60
            }
            CollectionRule::NotPlayedFor { days } => game
                .last_played
                .is_none_or(|last| now.saturating_sub(last) >= i64::from(*days) * DAY_SECS),
            CollectionRule::NeverPlayed => Self::never_played(game),
        }
    }
}

/// Une collection enregistrée : nom, combinaison de règles et éventuel
/// épinglage dans la barre latérale de la bibliothèque.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GameCollection {
    pub id: String,
    pub name: String,
    pub mode: CollectionMode,
    pub rules: Vec<CollectionRule>,
    pub pinned: bool,
}

impl Default for GameCollection {
    fn default() -> Self {
        Self {
            id: new_id(),
            name: String::new(),
            mode: CollectionMode::All,
            rules: Vec::new(),
            pinned: false,
        }
    }
}

impl GameCollection {
    pub fn matches(&self, game: &Game, now: i64) -> bool {
        if self.rules.is_empty() {
            return false;
        }
        match self.mode {
            CollectionMode::All => self.rules.iter().all(|rule| rule.matches(game, now)),
            CollectionMode::Any => self.rules.iter().any(|rule| rule.matches(game, now)),
        }
    }

    pub fn matches_game(&self, game: &Game) -> bool {
        self.matches(game, now_ts())
    }

    /// Libellé affiché, ou un nom de secours si la collection n'est pas nommée.
    pub fn display_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            "Collection"
        } else {
            trimmed
        }
    }
}

/// Modèles de collection proposés à la création. Les libellés sont traduits
/// par l'interface ; le cœur ne fournit que les règles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionPreset {
    InstalledBacklog,
    Forgotten,
    InstalledFavorites,
    Finished,
}

pub const PRESETS: [CollectionPreset; 4] = [
    CollectionPreset::InstalledBacklog,
    CollectionPreset::Forgotten,
    CollectionPreset::InstalledFavorites,
    CollectionPreset::Finished,
];

impl CollectionPreset {
    pub fn key(self) -> &'static str {
        match self {
            CollectionPreset::InstalledBacklog => "installed_backlog",
            CollectionPreset::Forgotten => "forgotten",
            CollectionPreset::InstalledFavorites => "installed_favorites",
            CollectionPreset::Finished => "finished",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        PRESETS.into_iter().find(|preset| preset.key() == key)
    }

    pub fn rules(self) -> (CollectionMode, Vec<CollectionRule>) {
        match self {
            CollectionPreset::InstalledBacklog => (
                CollectionMode::All,
                vec![
                    CollectionRule::Installed { value: true },
                    CollectionRule::Status {
                        value: GameStatus::Backlog,
                    },
                ],
            ),
            CollectionPreset::Forgotten => (
                CollectionMode::All,
                vec![CollectionRule::NotPlayedFor { days: 180 }],
            ),
            CollectionPreset::InstalledFavorites => (
                CollectionMode::All,
                vec![
                    CollectionRule::Favorite { value: true },
                    CollectionRule::Installed { value: true },
                ],
            ),
            CollectionPreset::Finished => (
                CollectionMode::All,
                vec![CollectionRule::Status {
                    value: GameStatus::Finished,
                }],
            ),
        }
    }

    pub fn collection(self, name: impl Into<String>) -> GameCollection {
        let (mode, rules) = self.rules();
        GameCollection {
            name: name.into(),
            mode,
            rules,
            ..GameCollection::default()
        }
    }
}

/// Clé de boutique d'une édition (`steam`, `epic`, `gog`, `itch`, `local`).
pub fn store_key(provider: Option<Provider>) -> &'static str {
    match provider {
        None => "local",
        Some(Provider::Steam) => "steam",
        Some(Provider::Epic) => "epic",
        Some(Provider::Gog) => "gog",
        Some(Provider::Itch) => "itch",
    }
}

impl Library {
    pub fn collection(&self, id: &str) -> Option<&GameCollection> {
        self.collections
            .iter()
            .find(|collection| collection.id == id)
    }

    pub fn collection_games(&self, collection: &GameCollection) -> Vec<&Game> {
        self.collection_games_at(collection, now_ts())
    }

    pub fn collection_games_at(&self, collection: &GameCollection, now: i64) -> Vec<&Game> {
        self.games
            .iter()
            .filter(|game| collection.matches(game, now))
            .collect()
    }

    pub fn collection_count(&self, collection: &GameCollection) -> usize {
        self.collection_count_at(collection, now_ts())
    }

    pub fn collection_count_at(&self, collection: &GameCollection, now: i64) -> usize {
        self.games
            .iter()
            .filter(|game| collection.matches(game, now))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Installation, PlaySession};
    use crate::providers::Provider;

    fn game(id: &str) -> Game {
        let mut game = Game::new(id, "/bin/true");
        game.id = id.to_string();
        game
    }

    #[test]
    fn une_collection_vide_ne_correspond_a_aucun_jeu() {
        let collection = GameCollection::default();
        assert!(!collection.matches_game(&game("a")));
        assert!(
            !GameCollection {
                mode: CollectionMode::Any,
                ..GameCollection::default()
            }
            .matches_game(&game("a"))
        );
    }

    #[test]
    fn les_regles_de_statut_favori_tag_et_genre_correspondent() {
        let mut a = game("a");
        a.status = GameStatus::Backlog;
        a.favorite = true;
        a.tags = vec!["Détente".to_string(), "Coop".to_string()];
        a.genres = vec!["RPG".to_string()];
        let now = 1_000_000;

        assert!(
            CollectionRule::Status {
                value: GameStatus::Backlog
            }
            .matches(&a, now)
        );
        assert!(
            !CollectionRule::Status {
                value: GameStatus::Finished
            }
            .matches(&a, now)
        );
        assert!(CollectionRule::Favorite { value: true }.matches(&a, now));
        assert!(!CollectionRule::Favorite { value: false }.matches(&a, now));
        assert!(
            CollectionRule::Tag {
                value: "detente".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            CollectionRule::Tag {
                value: "  COOP ".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            !CollectionRule::Tag {
                value: String::new()
            }
            .matches(&a, now)
        );
        assert!(
            !CollectionRule::Tag {
                value: "absent".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            CollectionRule::Genre {
                value: "rpg".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            !CollectionRule::Genre {
                value: "puzzle".to_string()
            }
            .matches(&a, now)
        );
    }

    #[test]
    fn les_regles_de_boutique_et_d_installation_lisent_les_editions() {
        let mut a = game("a");
        a.exe.clear();
        a.installations = vec![
            Installation {
                provider: Some(Provider::Epic),
                installed: true,
                ..Installation::default()
            },
            Installation {
                provider: Some(Provider::Gog),
                installed: false,
                ..Installation::default()
            },
        ];
        let now = 0;
        assert!(
            CollectionRule::Store {
                value: "epic".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            CollectionRule::Store {
                value: "gog".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            !CollectionRule::Store {
                value: "steam".to_string()
            }
            .matches(&a, now)
        );
        assert!(
            !CollectionRule::Store {
                value: "local".to_string()
            }
            .matches(&a, now)
        );
        assert!(CollectionRule::Installed { value: true }.matches(&a, now));

        a.installations
            .retain(|installation| !installation.installed);
        assert!(
            CollectionRule::Store {
                value: "local".to_string()
            }
            .matches(&game("local"), now)
        );
        assert!(!CollectionRule::Installed { value: true }.matches(&a, now));
        assert!(CollectionRule::Installed { value: false }.matches(&a, now));
    }

    #[test]
    fn les_regles_de_temps_et_d_anciennete_utilisent_les_sessions() {
        let now = 2_000_000_000;
        let mut a = game("a");
        a.playtime_secs = 3600;
        a.last_played = Some(now - 100 * DAY_SECS);
        a.sessions = vec![PlaySession {
            start: now - 100 * DAY_SECS,
            secs: 3600,
            fps_avg: None,
        }];
        assert!(CollectionRule::MinPlaytime { minutes: 60 }.matches(&a, now));
        assert!(!CollectionRule::MinPlaytime { minutes: 61 }.matches(&a, now));
        assert!(CollectionRule::MaxPlaytime { minutes: 60 }.matches(&a, now));
        assert!(!CollectionRule::MaxPlaytime { minutes: 59 }.matches(&a, now));
        assert!(CollectionRule::NotPlayedFor { days: 90 }.matches(&a, now));
        assert!(!CollectionRule::NotPlayedFor { days: 120 }.matches(&a, now));
        assert!(!CollectionRule::NeverPlayed.matches(&a, now));

        let mut fresh = game("fresh");
        fresh.playtime_secs = 120;
        fresh.last_played = Some(now - 5 * DAY_SECS);
        fresh.sessions = vec![PlaySession {
            start: now - 5 * DAY_SECS,
            secs: 120,
            fps_avg: None,
        }];
        assert!(!CollectionRule::NotPlayedFor { days: 90 }.matches(&fresh, now));
        assert!(!CollectionRule::NeverPlayed.matches(&fresh, now));

        let never = game("never");
        assert!(CollectionRule::NeverPlayed.matches(&never, now));
        assert!(CollectionRule::NotPlayedFor { days: 365 }.matches(&never, now));
    }

    #[test]
    fn les_modes_et_ou_combines_les_regles() {
        let mut a = game("a");
        a.status = GameStatus::Backlog;
        a.favorite = true;
        let now = 0;
        let all = GameCollection {
            mode: CollectionMode::All,
            rules: vec![
                CollectionRule::Status {
                    value: GameStatus::Backlog,
                },
                CollectionRule::Installed { value: true },
            ],
            ..GameCollection::default()
        };
        let any = GameCollection {
            mode: CollectionMode::Any,
            ..all.clone()
        };
        let other = GameCollection {
            mode: CollectionMode::All,
            rules: vec![
                CollectionRule::Status {
                    value: GameStatus::Backlog,
                },
                CollectionRule::Favorite { value: false },
            ],
            ..GameCollection::default()
        };
        assert!(all.matches(&a, now));
        assert!(any.matches(&a, now));
        assert!(!other.matches(&a, now));
        a.status = GameStatus::Finished;
        a.favorite = false;
        assert!(!all.matches(&a, now));
        assert!(any.matches(&a, now));
    }

    #[test]
    fn les_modeles_produisent_des_regles_valides() {
        let lib = Library {
            games: vec![
                {
                    let mut a = game("backlog");
                    a.status = GameStatus::Backlog;
                    a.last_played = Some(now_ts());
                    a
                },
                {
                    let mut b = game("forgotten");
                    b.last_played = Some(now_ts() - 200 * DAY_SECS);
                    b
                },
                {
                    let mut c = game("fav");
                    c.favorite = true;
                    c.last_played = Some(now_ts());
                    c
                },
                {
                    let mut d = game("done");
                    d.status = GameStatus::Finished;
                    d.last_played = Some(now_ts());
                    d
                },
            ],
            ..Library::default()
        };
        let backlog = CollectionPreset::InstalledBacklog.collection("Backlog");
        assert_eq!(lib.collection_count(&backlog), 1);
        let forgotten = CollectionPreset::Forgotten.collection("Oubliés");
        assert_eq!(lib.collection_count(&forgotten), 1);
        let favorites = CollectionPreset::InstalledFavorites.collection("Favoris");
        assert_eq!(lib.collection_count(&favorites), 1);
        let finished = CollectionPreset::Finished.collection("Terminés");
        assert_eq!(lib.collection_count(&finished), 1);
        assert_eq!(
            CollectionPreset::from_key("forgotten"),
            Some(CollectionPreset::Forgotten)
        );
    }

    #[test]
    fn les_regles_se_serialisent_et_se_relisent() {
        let collection = GameCollection {
            name: "À essayer".to_string(),
            pinned: true,
            mode: CollectionMode::Any,
            rules: vec![
                CollectionRule::Store {
                    value: "steam".to_string(),
                },
                CollectionRule::NotPlayedFor { days: 30 },
                CollectionRule::NeverPlayed,
            ],
            ..GameCollection::default()
        };
        let json = serde_json::to_string(&collection).unwrap();
        assert!(json.contains("\"kind\":\"never_played\""));
        let back: GameCollection = serde_json::from_str(&json).unwrap();
        assert_eq!(back, collection);
        assert_eq!(
            CollectionRule::from_kind("store"),
            Some(CollectionRule::Store {
                value: "steam".to_string()
            })
        );
        for kind in RULE_KINDS {
            let rule = CollectionRule::from_kind(kind).unwrap();
            assert_eq!(rule.kind(), kind);
        }
    }

    #[test]
    fn une_collection_sans_champ_nouveau_reste_lisible() {
        let lib: Library = serde_json::from_str(r#"{"settings":{}}"#).unwrap();
        assert!(lib.collections.is_empty());
    }
}
