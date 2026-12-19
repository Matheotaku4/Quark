use super::downloads::{
    download_gamebanana, installed_mods, manifest_path, mods_root, nexus_download_for, safe_mod_id,
};
use super::gamebanana::{fetch_gamebanana_profile, gamebanana_items};
use super::install::{install_archive, install_one};
use super::nexus::{fetch_nexus_mod, nexus_items};
use super::thunderstore::{
    fetch_latest_thunderstore, fetch_thunderstore_package, thunderstore_full_name,
};
use super::{InstalledMod, ModItem, ModUpdate, ModUpdateReport};
use crate::config::Game;
use reqwest::blocking::Client;
use std::collections::HashSet;
use std::time::Duration;

pub(super) fn mod_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|error| error.to_string())
}

pub(super) fn normalize_version_number(value: &str) -> String {
    let trimmed = value.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum VersionToken {
    Number(String),
    Word(String),
}

pub(super) fn version_tokens(raw: &str) -> Vec<VersionToken> {
    let lower = raw.trim().to_lowercase();
    let main = lower.split('+').next().unwrap_or("").trim();
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut digit: Option<bool> = None;
    let flush = |current: &mut String, digit: Option<bool>, tokens: &mut Vec<VersionToken>| {
        if current.is_empty() {
            return;
        }
        if digit == Some(true) {
            tokens.push(VersionToken::Number(normalize_version_number(current)));
        } else {
            tokens.push(VersionToken::Word(current.clone()));
        }
        current.clear();
    };
    for ch in main.chars() {
        if ch.is_ascii_alphanumeric() {
            let is_digit = ch.is_ascii_digit();
            if digit.is_some_and(|kind| kind != is_digit) {
                flush(&mut current, digit, &mut tokens);
            }
            digit = Some(is_digit);
            current.push(ch);
        } else {
            flush(&mut current, digit, &mut tokens);
            digit = None;
        }
    }
    flush(&mut current, digit, &mut tokens);
    if tokens.len() > 1
        && matches!(&tokens[0], VersionToken::Word(word) if word == "v")
        && matches!(tokens.get(1), Some(VersionToken::Number(_)))
    {
        tokens.remove(0);
    }
    tokens
}

/// Indique si `latest` est une version plus récente que `current`.
pub fn version_is_newer(latest: &str, current: &str) -> bool {
    use std::cmp::Ordering;
    let latest = latest.trim();
    let current = current.trim();
    if latest.is_empty() {
        return false;
    }
    if current.is_empty() {
        return true;
    }
    if latest.eq_ignore_ascii_case(current) {
        return false;
    }
    let left = version_tokens(latest);
    let right = version_tokens(current);
    if left.is_empty() || right.is_empty() {
        return true;
    }
    let compare_numbers = |a: &str, b: &str| a.len().cmp(&b.len()).then_with(|| a.cmp(b));
    for index in 0..left.len().max(right.len()) {
        let ordering = match (left.get(index), right.get(index)) {
            (Some(VersionToken::Number(a)), Some(VersionToken::Number(b))) => compare_numbers(a, b),
            (Some(VersionToken::Word(a)), Some(VersionToken::Word(b))) => a.cmp(b),
            (Some(VersionToken::Number(_)), Some(VersionToken::Word(_))) => Ordering::Greater,
            (Some(VersionToken::Word(_)), Some(VersionToken::Number(_))) => Ordering::Less,
            (Some(VersionToken::Number(a)), None) => {
                if a == "0" {
                    Ordering::Equal
                } else {
                    Ordering::Greater
                }
            }
            // Un suffixe alphabétique (1.2.3-beta) est plus ancien que la
            // version finale qui ne le porte pas.
            (Some(VersionToken::Word(_)), None) => Ordering::Less,
            (None, Some(VersionToken::Number(b))) => {
                if b == "0" {
                    Ordering::Equal
                } else {
                    Ordering::Less
                }
            }
            (None, Some(VersionToken::Word(_))) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        if ordering != Ordering::Equal {
            return ordering == Ordering::Greater;
        }
    }
    false
}

pub(super) fn numeric_url_id(url: &str) -> Option<String> {
    let last = url.trim_end_matches('/').rsplit('/').next()?.trim();
    (!last.is_empty() && last.chars().all(|ch| ch.is_ascii_digit())).then(|| last.to_string())
}
pub(super) fn find_matching_item(items: &[ModItem], installed: &InstalledMod) -> Option<ModItem> {
    let wanted_id = numeric_url_id(&installed.page_url);
    let by_url = wanted_id.as_deref().and_then(|wanted| {
        items.iter().find(|item| {
            item.source == installed.source && numeric_url_id(&item.url).as_deref() == Some(wanted)
        })
    });
    let found = by_url.or_else(|| {
        items
            .iter()
            .find(|item| item.source == installed.source && safe_mod_id(&item.name) == installed.id)
    })?;
    let mut item = found.clone();
    if safe_mod_id(&item.name) != installed.id {
        item.name = installed.name.clone();
    }
    Some(item)
}

pub(super) fn fetch_gamebanana_latest(
    client: &Client,
    game: &Game,
    installed: &InstalledMod,
) -> Result<ModItem, String> {
    if let Some(id) = numeric_url_id(&installed.page_url) {
        return fetch_gamebanana_profile(client, &id, installed);
    }
    let items = gamebanana_items(client, game)?;
    find_matching_item(&items, installed)
        .ok_or_else(|| "Mod introuvable sur GameBanana.".to_string())
}

pub(super) fn fetch_nexus_latest(
    client: &Client,
    game: &Game,
    installed: &InstalledMod,
    key: &str,
) -> Result<ModItem, String> {
    if key.trim().is_empty() {
        return Err(
            "Une clé API Nexus Mods est requise pour vérifier les mises à jour.".to_string(),
        );
    }
    if numeric_url_id(&installed.page_url).is_some() {
        return fetch_nexus_mod(client, game, installed, key);
    }
    let items = nexus_items(client, game, key)?;
    find_matching_item(&items, installed)
        .ok_or_else(|| "Mod introuvable sur Nexus Mods.".to_string())
}

pub(super) fn latest_item_for(
    client: &Client,
    game: &Game,
    installed: &InstalledMod,
    nexus_key: &str,
) -> Result<ModItem, String> {
    match installed.source.as_str() {
        "thunderstore" => {
            let full_name = thunderstore_full_name(installed)
                .ok_or_else(|| "Nom de paquet Thunderstore introuvable.".to_string())?;
            fetch_latest_thunderstore(&full_name)
        }
        "gamebanana" => fetch_gamebanana_latest(client, game, installed),
        "nexus" => fetch_nexus_latest(client, game, installed, nexus_key),
        other => Err(format!("Source de mod inconnue : {other}")),
    }
}

pub(super) fn collect_mod_updates(
    installed: &[InstalledMod],
    mut latest: impl FnMut(&InstalledMod) -> Result<ModItem, String>,
) -> ModUpdateReport {
    let mut report = ModUpdateReport::default();
    for entry in installed {
        match latest(entry) {
            Ok(mut item) => {
                if safe_mod_id(&item.name) != entry.id {
                    item.name = entry.name.clone();
                }
                if version_is_newer(&item.version, &entry.version) {
                    report.updates.push(ModUpdate {
                        id: entry.id.clone(),
                        name: entry.name.clone(),
                        source: entry.source.clone(),
                        current_version: entry.version.clone(),
                        latest_version: item.version.clone(),
                        enabled: entry.enabled,
                    });
                }
            }
            Err(error) => report.errors.push(format!("{} : {error}", entry.name)),
        }
    }
    report
        .updates
        .sort_by_key(|update| update.name.to_lowercase());
    report
}

/// Vérifie les mises à jour disponibles pour les mods installés d'un jeu,
/// avec les erreurs par mod pour que l'interface ne masque pas un échec
/// partiel derrière un faux « tout est à jour ».
pub fn check_updates_report(game: &Game, nexus_key: &str) -> Result<ModUpdateReport, String> {
    let root = mods_root(game)?;
    let installed = installed_mods(&root);
    if installed.is_empty() {
        return Ok(ModUpdateReport::default());
    }
    let client = mod_client()?;
    Ok(collect_mod_updates(&installed, |entry| {
        latest_item_for(&client, game, entry, nexus_key)
    }))
}

/// Version simple de `check_updates_report` : renvoie seulement les mises à
/// jour, ou une erreur si aucune vérification n'a abouti.
pub fn check_updates(game: &Game, nexus_key: &str) -> Result<Vec<ModUpdate>, String> {
    let report = check_updates_report(game, nexus_key)?;
    if report.updates.is_empty() && !report.errors.is_empty() {
        return Err(report.errors.join(" · "));
    }
    Ok(report.updates)
}

pub(super) fn install_thunderstore_dependencies(game: &Game, item: &ModItem) {
    let root = match mods_root(game) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("[quark] dépendances de mod ignorées : {error}");
            return;
        }
    };
    let mut queue: Vec<ModItem> = Vec::new();
    for dependency in &item.dependencies {
        match fetch_thunderstore_package(dependency) {
            Ok(package) => queue.push(package),
            Err(error) => eprintln!("[quark] dépendance {dependency} ignorée : {error}"),
        }
    }
    let mut seen = HashSet::new();
    seen.insert(safe_mod_id(&item.name));
    while let Some(current) = queue.pop() {
        let id = safe_mod_id(&current.name);
        if !seen.insert(id.clone()) {
            continue;
        }
        if installed_mods(&root)
            .iter()
            .any(|entry| entry.id == id && entry.source == current.source)
        {
            continue;
        }
        match install_one(game, &current) {
            Ok(_) => {
                for dependency in &current.dependencies {
                    match fetch_thunderstore_package(dependency) {
                        Ok(package) => queue.push(package),
                        Err(error) => {
                            eprintln!("[quark] dépendance {dependency} ignorée : {error}")
                        }
                    }
                }
            }
            Err(error) => eprintln!(
                "[quark] dépendance {} non installée : {error}",
                current.name
            ),
        }
    }
}

/// Applique la mise à jour d'un mod installé vers sa dernière version, en
/// conservant son état activé ou désactivé.
pub fn apply_update(game: &Game, mod_id: &str, nexus_key: &str) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    let id = safe_mod_id(mod_id);
    let text = std::fs::read_to_string(manifest_path(&root, &id))
        .map_err(|_| "Ce mod n'est pas installé par Quark.".to_string())?;
    let installed: InstalledMod =
        serde_json::from_str(&text).map_err(|_| "Manifeste de mod illisible.".to_string())?;
    let client = mod_client()?;
    let mut item = latest_item_for(&client, game, &installed, nexus_key)?;
    if safe_mod_id(&item.name) != installed.id {
        item.name = installed.name.clone();
    }
    if !version_is_newer(&item.version, &installed.version) {
        return Err("Ce mod est déjà à jour.".to_string());
    }
    match installed.source.as_str() {
        "thunderstore" => {
            let updated = install_one(game, &item)?;
            install_thunderstore_dependencies(game, &item);
            Ok(updated)
        }
        "gamebanana" => {
            let archive = download_gamebanana(game, &item)?;
            let result = install_archive(game, &item, &archive);
            if let Some(parent) = archive.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
            result
        }
        "nexus" => {
            let archive = nexus_download_for(game, &item, nexus_key)?;
            let result = install_archive(game, &item, &archive);
            if let Some(parent) = archive.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
            result
        }
        other => Err(format!(
            "Mise à jour indisponible pour la source « {other} »."
        )),
    }
}
