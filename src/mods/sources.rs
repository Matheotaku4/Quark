use super::gamebanana::parse_gamebanana_match;
use super::nexus::parse_nexus_games;
use super::normalize_name;
use crate::config::{Game, ModSources};
use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use std::io::Read;
use std::time::Duration;

/// Communautés Thunderstore et domaines Nexus des jeux les plus moddés.
pub(super) const KNOWN_SOURCES: &[(&str, &str, &str)] = &[
    ("lethalcompany", "lethal-company", "lethalcompany"),
    ("riskofrain2", "riskofrain2", "riskofrain2"),
    ("valheim", "valheim", "valheim"),
    ("vrising", "vrising", "vrising"),
    ("rounds", "rounds", "rounds"),
    ("contentwarning", "content-warning", "contentwarning"),
    ("sonsoftheforest", "sons-of-the-forest", "sonsoftheforest"),
    ("palworld", "palworld", "palworld"),
    ("baldursgate3", "baldurs-gate-3", "baldursgate3"),
    ("cultofthelamb", "cult-of-the-lamb", "cultofthelamb"),
    ("peak", "peak", "peak"),
    ("schedulei", "schedule-i", "schedulei"),
    ("repo", "repo", "repo"),
    ("gtfo", "gtfo", "gtfo"),
    ("deeprockgalactic", "deep-rock-galactic", "deeprockgalactic"),
    ("subnautica", "subnautica", "subnautica"),
    ("ultrakill", "ultrakill", "ultrakill"),
    ("bonelab", "bonelab", "bonelab"),
    ("boneworks", "boneworks", "boneworks"),
    ("timberborn", "timberborn", "timberborn"),
    ("corekeeper", "core-keeper", "corekeeper"),
    ("necesse", "necesse", "necesse"),
    ("sunhaven", "sun-haven", "sunhaven"),
    ("theplanetcrafter", "the-planet-crafter", "theplanetcrafter"),
    ("northstar", "northstar", "northstar"),
    ("crabgame", "crab-game", "crabgame"),
    ("muck", "muck", "muck"),
    ("stardewvalley", "stardew-valley", "stardewvalley"),
    ("terraria", "tmodloader", "terraria"),
    ("ravenfield", "ravenfield", "ravenfield"),
    ("peopleplayground", "people-playground", "peopleplayground"),
    ("melonplayground", "melon-playground", "melonplayground"),
    ("teardown", "teardown", "teardown"),
    ("clonehero", "clone-hero", "clonehero"),
    ("beatsaber", "beat-saber", "beatsaber"),
    ("bladeandsorcery", "blade-and-sorcery", "bladeandsorcery"),
    ("intotheradius", "into-the-radius", "intotheradius"),
    ("vtolvr", "vtol-vr", "vtolvr"),
    ("derailvalley", "derail-valley", "derailvalley"),
    ("citiesskylinesii", "cities-skylines-2", "citiesskylines2"),
    ("againstthestorm", "against-the-storm", "againstthestorm"),
    (
        "dysonsphereprogram",
        "dyson-sphere-program",
        "dysonsphereprogram",
    ),
    (
        "oxygennotincluded",
        "oxygen-not-included",
        "oxygennotincluded",
    ),
    ("rimworld", "rimworld", "rimworld"),
    ("projectzomboid", "project-zomboid", "projectzomboid"),
    ("7daystodie", "7-days-to-die", "7daystodie"),
    ("thesims4", "the-sims-4", "thesims4"),
    (
        "skyrimspecialedition",
        "skyrimspecialedition",
        "skyrimspecialedition",
    ),
    ("fallout4", "fallout4", "fallout4"),
    ("eldenring", "eldenring", "eldenring"),
    ("darksoulsiii", "darksouls3", "darksouls3"),
    ("cyberpunk2077", "cyberpunk2077", "cyberpunk2077"),
    ("thewitcher3", "thewitcher3", "thewitcher3"),
    ("hollowknight", "hollowknight", "hollowknight"),
    ("celeste", "celeste", "celeste"),
];

pub(super) fn known_sources(name: &str) -> Option<(&'static str, &'static str)> {
    let key = normalize_name(name);
    KNOWN_SOURCES
        .iter()
        .find(|(game, _, _)| *game == key)
        .map(|(_, thunderstore, nexus)| (*thunderstore, *nexus))
}

pub(super) fn known_thunderstore(name: &str) -> Option<String> {
    known_sources(name).map(|(thunderstore, _)| thunderstore.to_string())
}

pub(crate) fn thunderstore_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            if separator && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(ch);
            separator = false;
        } else {
            separator = true;
        }
    }
    slug
}

#[cfg(test)]
pub(crate) fn pick_gamebanana_id(sources: &ModSources, _name: &str) -> String {
    sources.gamebanana.trim().to_string()
}

/// Complète les identifiants de mods manquants sans bloquer l'onglet.
pub fn resolve_sources_for(game: &Game, nexus_key: &str) -> ModSources {
    let Ok(client) =
        crate::net::public_client(Duration::from_secs(25), &crate::artwork::user_agent())
    else {
        return game.mod_sources.clone();
    };
    resolve_sources(&client, game, nexus_key)
}

pub(crate) fn resolve_sources(client: &Client, game: &Game, nexus_key: &str) -> ModSources {
    let mut sources = game.mod_sources.clone();
    if sources.thunderstore.trim().is_empty() {
        sources.thunderstore =
            known_thunderstore(&game.name).unwrap_or_else(|| thunderstore_slug(&game.name));
    }
    if sources.gamebanana.trim().is_empty()
        && let Ok(response) = client
            .get("https://gamebanana.com/apiv11/Util/Game/NameMatch")
            .query(&[("_sName", game.name.as_str())])
            .send()
        && response.status().is_success()
        && let Ok(text) = crate::net::text(response, crate::net::MAX_JSON, "jeu GameBanana")
        && let Some(id) = parse_gamebanana_match(&text, &game.name)
    {
        sources.gamebanana = id;
    }
    if sources.nexus.trim().is_empty()
        && !nexus_key.trim().is_empty()
        && let Ok(response) = client
            .get("https://api.nexusmods.com/v1/games.json")
            .header("apikey", nexus_key)
            .send()
        && response.status().is_success()
        && let Ok(text) = crate::net::text(response, crate::net::MAX_JSON, "jeux Nexus Mods")
        && let Some(domain) = parse_nexus_games(&text, &game.name)
    {
        sources.nexus = domain;
    }
    sources
}

pub(super) fn gunzip(bytes: &[u8]) -> Result<String, String> {
    let mut text = String::new();
    GzDecoder::new(bytes)
        .read_to_string(&mut text)
        .map_err(|error| format!("archive Thunderstore illisible : {error}"))?;
    Ok(text)
}

pub(super) fn get_bytes(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("{url} injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!("{url} a répondu {}", response.status().as_u16()));
    }
    crate::net::bytes(response, 16 * 1024 * 1024, url)
        .map_err(|error| format!("{url} illisible : {error}"))
}
