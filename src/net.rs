//! Lecture bornée des réponses HTTP.
//!
//! `reqwest::Response::bytes()` / `.text()` / `.json()` lisent tout le corps
//! avant que l'appelant puisse vérifier sa taille : un serveur hostile ou
//! défaillant peut remplir la mémoire. Ces aides imposent la limite pendant la
//! lecture, puis refusent tout dépassement.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr};

pub const MAX_JSON: u64 = 4 * 1024 * 1024;
pub const MAX_HTML: u64 = 8 * 1024 * 1024;
pub const MAX_IMAGE: u64 = 16 * 1024 * 1024;

/// Lit un corps en refusant plus de `max` octets. `Content-Length` est vérifié
/// quand il est présent, mais ne suffit jamais : le flux reste borné.
pub fn bytes(
    response: reqwest::blocking::Response,
    max: u64,
    label: &str,
) -> Result<Vec<u8>, String> {
    if response.content_length().is_some_and(|length| length > max) {
        return Err(format!("{label} trop volumineux"));
    }
    let mut body = Vec::new();
    response
        .take(max + 1)
        .read_to_end(&mut body)
        .map_err(|_| format!("{label} illisible"))?;
    if body.len() as u64 > max {
        return Err(format!("{label} trop volumineux"));
    }
    Ok(body)
}

pub fn text(
    response: reqwest::blocking::Response,
    max: u64,
    label: &str,
) -> Result<String, String> {
    let body = bytes(response, max, label)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub fn json<T: serde::de::DeserializeOwned>(
    response: reqwest::blocking::Response,
    max: u64,
    label: &str,
) -> Result<T, String> {
    let body = bytes(response, max, label)?;
    serde_json::from_slice(&body).map_err(|_| format!("{label} illisible"))
}

/// Vérifie qu'une URL distante est bien en HTTPS et ne vise pas le réseau local.
/// Les modèles d'extension (`{query}`, `{slug}`…) sont remplacés par `x` avant
/// l'analyse, sinon `Url::parse` les refuserait.
pub fn validate_public_https(url: &str, allow_placeholders: bool) -> Result<(), String> {
    let candidate = if allow_placeholders {
        strip_placeholders(url)
    } else {
        url.to_string()
    };
    if candidate.len() > 2048 {
        return Err("adresse trop longue".to_string());
    }
    let parsed = reqwest::Url::parse(&candidate).map_err(|_| "adresse invalide".to_string())?;
    if parsed.scheme() != "https" {
        return Err("HTTPS obligatoire".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("identifiants interdits dans l'adresse".to_string());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "hôte manquant".to_string())?;
    if !is_public_host(host) {
        return Err("hôte local ou privé interdit".to_string());
    }
    Ok(())
}

fn strip_placeholders(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    let mut inside = false;
    for character in url.chars() {
        match character {
            '{' => inside = true,
            '}' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out
}

fn is_documentation_v6(address: std::net::Ipv6Addr) -> bool {
    let segments = address.segments();
    segments[0] == 0x2001 && segments[1] == 0x0db8
}

fn is_public_host(host: &str) -> bool {
    let host = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() || host == "localhost" || host.ends_with(".localhost") {
        return false;
    }
    if let Ok(address) = host.parse::<IpAddr>() {
        return match address {
            IpAddr::V4(address) => is_public_v4(address),
            IpAddr::V6(address) => {
                if let Some(mapped) = address.to_ipv4_mapped() {
                    return is_public_v4(mapped);
                }
                !(address.is_loopback()
                    || address.is_unspecified()
                    || address.is_unique_local()
                    || address.is_unicast_link_local()
                    || address.is_multicast()
                    || is_documentation_v6(address))
            }
        };
    }
    // Un nom sans point désigne une machine du réseau local (par exemple
    // `nas`) ; les suffixes `.local`, `.lan` et `.internal` sont réservés aux
    // réseaux privés.
    if !host.contains('.') {
        return false;
    }
    const LOCAL_SUFFIXES: [&str; 6] = [
        ".localhost",
        ".local",
        ".lan",
        ".internal",
        ".home",
        ".home.arpa",
    ];
    if LOCAL_SUFFIXES.iter().any(|suffix| host.ends_with(suffix)) {
        return false;
    }
    !host.split('.').any(|label| label.is_empty())
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let octets = address.octets();
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_unspecified()
        || address.is_broadcast()
        || address.is_multicast()
        || address.is_documentation()
        || octets[0] >= 240
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 198 && (18..=19).contains(&octets[1])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_adresses_ipv6_mappees_suivent_les_regles_ipv4() {
        for host in [
            "::ffff:127.0.0.1",
            "[::ffff:169.254.169.254]",
            "::ffff:10.0.0.1",
            "::ffff:192.168.1.1",
            "::ffff:100.64.0.1",
        ] {
            assert!(!is_public_host(host), "{host} devrait être refusé");
        }
        assert!(is_public_host("8.8.8.8"));
        assert!(is_public_host("2606:4700:4700::1111"));
    }

    #[test]
    fn les_noms_locaux_et_plages_reservees_sont_refuses() {
        for host in [
            "localhost.",
            "localhost",
            "nas",
            "imprimante.local",
            "routeur.lan",
            "service.internal",
            "box.home.arpa",
            "224.0.0.1",
            "240.0.0.1",
            "192.0.0.8",
            "198.18.0.1",
            "ff02::1",
            "2001:db8::1",
            "a..b.example",
        ] {
            assert!(!is_public_host(host), "{host} devrait être refusé");
        }
        for host in ["example.org", "cdn.example.org", "sub.domain.co.uk"] {
            assert!(is_public_host(host), "{host} devrait être accepté");
        }
    }
}
