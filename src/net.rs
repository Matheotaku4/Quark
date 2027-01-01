//! Lecture bornée des réponses HTTP.
//!
//! `reqwest::Response::bytes()` / `.text()` / `.json()` lisent tout le corps
//! avant que l'appelant puisse vérifier sa taille : un serveur hostile ou
//! défaillant peut remplir la mémoire. Ces aides imposent la limite pendant la
//! lecture, puis refusent tout dépassement.

use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Résolveur DNS qui refuse toute adresse locale, privée ou réservée. La
/// résolution utilisée pour ouvrir la connexion est la même que celle qui est
/// filtrée : un rebinding DNS entre la validation et la connexion ne peut pas
/// atteindre le réseau local.
pub struct PublicResolver;

impl reqwest::dns::Resolve for PublicResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let resolved = tokio::task::spawn_blocking(move || resolve_public_host(&host))
                .await
                .map_err(|_| std::io::Error::other("résolution DNS interrompue"))?;
            match resolved {
                Ok(addresses) => Ok(Box::new(addresses.into_iter()) as reqwest::dns::Addrs),
                Err(message) => Err(std::io::Error::other(message).into()),
            }
        })
    }
}

/// Résout un nom et refuse le résultat si une seule adresse n'est pas
/// publique. Un mélange public/privé est traité comme une tentative de
/// rebinding, pas comme une liste à filtrer partiellement.
pub fn resolve_public_host(host: &str) -> Result<Vec<SocketAddr>, String> {
    if !is_public_host(host) {
        return Err("hôte local ou privé interdit".to_string());
    }
    let addrs = (host, 0u16)
        .to_socket_addrs()
        .map_err(|_| "résolution DNS impossible".to_string())?;
    filter_public_addrs(addrs)
}

fn filter_public_addrs(
    addrs: impl IntoIterator<Item = SocketAddr>,
) -> Result<Vec<SocketAddr>, String> {
    let mut public = Vec::new();
    for address in addrs {
        if !is_public_ip(address.ip()) {
            return Err("le domaine résout vers une adresse locale ou privée".to_string());
        }
        public.push(address);
    }
    if public.is_empty() {
        return Err("résolution DNS vide".to_string());
    }
    Ok(public)
}

/// Politique de redirection : chaque saut doit rester en HTTPS public et le
/// nombre de sauts est borné.
pub fn public_redirect_policy(limit: usize) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= limit {
            return attempt.error("trop de redirections");
        }
        if validate_public_https(attempt.url().as_str(), false).is_err() {
            return attempt.error("redirection vers un hôte interdit");
        }
        attempt.follow()
    })
}

/// Cache des clients HTTP par processus : `clone()` ne coûte qu'un compteur
/// de références et le pool de connexions TLS est partagé par tous les
/// appels qui utilisent le même délai et le même agent utilisateur.
type ClientCache = OnceLock<Mutex<HashMap<(Duration, String), reqwest::blocking::Client>>>;
type DownloadClientCache =
    OnceLock<Mutex<HashMap<(Duration, String, String), reqwest::blocking::Client>>>;

static PUBLIC_CLIENTS: ClientCache = OnceLock::new();
static DOWNLOAD_CLIENTS: DownloadClientCache = OnceLock::new();

fn cached_client<K: Eq + std::hash::Hash>(
    cache: &OnceLock<Mutex<HashMap<K, reqwest::blocking::Client>>>,
    key: K,
    build: impl FnOnce() -> Result<reqwest::blocking::Client, String>,
) -> Result<reqwest::blocking::Client, String> {
    let map = cache.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(client) = map
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&key)
    {
        return Ok(client.clone());
    }
    let client = build()?;
    map.lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(key, client.clone());
    Ok(client)
}

/// Client HTTP pour les ressources publiques : HTTPS public uniquement,
/// redirections contrôlées et résolution DNS filtrée. Le client est partagé
/// par processus pour un même couple (délai, agent utilisateur).
pub fn public_client(
    timeout: Duration,
    user_agent: &str,
) -> Result<reqwest::blocking::Client, String> {
    cached_client(&PUBLIC_CLIENTS, (timeout, user_agent.to_string()), || {
        let build = |policy| {
            reqwest::blocking::Client::builder()
                .user_agent(user_agent)
                .timeout(timeout)
                .dns_resolver(Arc::new(PublicResolver))
                .redirect(policy)
                .build()
                .map_err(|_| "initialisation du client HTTP public impossible".to_string())
        };
        build(public_redirect_policy(5)).or_else(|_| {
            // Repli fermé : jamais de client sans contrôle des redirections.
            build(reqwest::redirect::Policy::none())
        })
    })
}

/// Délais du client de téléchargement : la connexion et l'inactivité de
/// lecture sont bornées, mais le transfert n'a aucun délai total. Un gros
/// fichier sur une connexion lente (archive de mod, outil géré, mise à jour,
/// artwork) doit pouvoir dépasser les quelques dizaines de secondes des
/// appels API sans être coupé.
pub const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const DOWNLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Constructeur du client de téléchargement, sans résolveur ni redirections :
/// les tests l'utilisent contre un serveur local.
///
/// Dans le client bloquant, le délai `timeout` s'applique à l'attente des
/// en-têtes puis, quand le corps est lu en flux (`Read`, comme dans
/// `crate::net::bytes` ou par `std::io::copy` sur `take`), à chaque lecture :
/// c'est un délai d'inactivité, sans délai total sur le transfert. Ne pas lire
/// une réponse de ce client avec `Response::bytes()`, qui réimposerait un
/// délai total.
pub(crate) fn download_builder(
    user_agent: &str,
    timeout: Duration,
) -> reqwest::blocking::ClientBuilder {
    reqwest::blocking::Client::builder()
        .user_agent(user_agent)
        .connect_timeout(DOWNLOAD_CONNECT_TIMEOUT)
        .timeout(timeout)
}

/// Client HTTP dédié aux téléchargements de fichiers : délai de connexion et
/// d'inactivité bornés, aucun délai total sur le corps lu en flux, même
/// résolution DNS publique et mêmes redirections contrôlées que
/// `public_client`.
pub fn download_client(user_agent: &str) -> Result<reqwest::blocking::Client, String> {
    download_client_with(DOWNLOAD_IDLE_TIMEOUT, user_agent, "public", || {
        public_redirect_policy(5)
    })
}

/// Même client de téléchargement, avec le délai d'inactivité et la politique
/// de redirection de l'appelant (par exemple limitée aux hôtes GitHub pour
/// l'updater). Le client est partagé par processus : `policy_key` distingue
/// les politiques dans le cache, le résolveur public et le repli fermé
/// restent les mêmes que pour `download_client`.
pub fn download_client_with(
    timeout: Duration,
    user_agent: &str,
    policy_key: &str,
    policy: impl Fn() -> reqwest::redirect::Policy,
) -> Result<reqwest::blocking::Client, String> {
    cached_client(
        &DOWNLOAD_CLIENTS,
        (timeout, policy_key.to_string(), user_agent.to_string()),
        || {
            let build = |redirect| {
                download_builder(user_agent, timeout)
                    .dns_resolver(Arc::new(PublicResolver))
                    .redirect(redirect)
                    .build()
                    .map_err(|_| {
                        "initialisation du client de téléchargement impossible".to_string()
                    })
            };
            build(policy()).or_else(|_| {
                // Repli fermé : jamais de client sans contrôle des redirections.
                build(reqwest::redirect::Policy::none())
            })
        },
    )
}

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
    if parsed.port() == Some(0) {
        return Err("port invalide".to_string());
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

fn is_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

/// Les adresses IPv6 qui encapsulent ou traduisent de l'IPv4 (mappées,
/// compatibles, NAT64, 6to4, Teredo) et les plages réservées sont refusées :
/// sans cela, une adresse comme `64:ff9b::7f00:1` contournerait la garde
/// anti-SSRF et atteindrait `127.0.0.1`.
fn is_public_v6(address: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = address.to_ipv4_mapped().or_else(|| address.to_ipv4()) {
        return is_public_v4(v4);
    }
    let segments = address.segments();
    let nat64 = segments[0] == 0x0064 && segments[1] == 0xff9b;
    let discard_only =
        segments[0] == 0x0100 && segments[1] == 0 && segments[2] == 0 && segments[3] == 0;
    let six_to_four = segments[0] == 0x2002;
    let teredo = segments[0] == 0x2001 && segments[1] == 0;
    let site_local = segments[0] & 0xffc0 == 0xfec0;
    !(address.is_loopback()
        || address.is_unspecified()
        || address.is_unique_local()
        || address.is_unicast_link_local()
        || address.is_multicast()
        || is_documentation_v6(address)
        || nat64
        || discard_only
        || six_to_four
        || teredo
        || site_local)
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
        return is_public_ip(address);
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
    !(octets[0] == 0
        || address.is_private()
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
            "0.1.2.3",
            "0.0.0.0",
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

    #[test]
    fn les_adresses_ipv6_derivees_ou_reservees_sont_refusees() {
        for host in [
            "::127.0.0.1",
            "64:ff9b::7f00:1",
            "64:ff9b:1::1",
            "2002:7f00:1::1",
            "2001::1",
            "fec0::1",
            "100::1",
            "::ffff:0:0",
        ] {
            assert!(!is_public_host(host), "{host} devrait être refusé");
        }
        assert!(is_public_host("2606:4700:4700::1111"));
    }

    #[test]
    fn une_resolution_melangeant_public_et_prive_est_refusee() {
        let public = SocketAddr::from(([93, 184, 216, 34], 443));
        let private = SocketAddr::from(([192, 168, 1, 10], 443));
        assert_eq!(
            filter_public_addrs([public]).unwrap(),
            vec![public],
            "une adresse publique reste acceptée"
        );
        // Rebinding : la deuxième résolution ajoute une adresse privée.
        assert!(filter_public_addrs([public, private]).is_err());
        assert!(filter_public_addrs([SocketAddr::from(([127, 0, 0, 1], 443))]).is_err());
        assert!(filter_public_addrs([SocketAddr::from(([169, 254, 169, 254], 80))]).is_err());
        assert!(
            filter_public_addrs([SocketAddr::from((
                [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
                443
            ))])
            .is_err()
        );
        assert!(
            filter_public_addrs([SocketAddr::from((
                [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 127, 0, 0, 1],
                443
            ))])
            .is_err()
        );
    }

    #[test]
    fn les_redirections_et_adresses_malformees_sont_controlees() {
        assert!(validate_public_https("https://example.org/a", false).is_ok());
        for bad in [
            "http://example.org/a",
            "https://127.0.0.1/a",
            "https://[::1]/a",
            "https://localhost/a",
            "https://user:pass@example.org/a",
            "https://exa mple.org/a",
            "https://example.org:0/a",
            "pas une url",
        ] {
            assert!(validate_public_https(bad, false).is_err(), "{bad}");
        }
        assert!(
            validate_public_https("https://example.org/{\u{0e0e}}", true).is_ok(),
            "les modèles d'extension restent acceptés"
        );
        assert!(validate_public_https("https://192.168.0.1/x", false).is_err());
        assert!(validate_public_https("http://example.org/x", false).is_err());
    }

    #[test]
    fn un_transfert_lent_depasse_l_ancien_delai_et_aboutit() {
        use std::io::Write as _;
        // Serveur qui envoie 8 morceaux espacés de 50 ms : environ 400 ms de
        // transfert, bien au-delà du délai total de 120 ms simulé de l'ancien
        // client API, mais sans inactivité prolongée.
        fn trickle(chunks: usize, pause: Duration) -> (String, std::thread::JoinHandle<()>) {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = format!("http://{}", listener.local_addr().unwrap());
            let handle = std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                    let mut request = [0u8; 2048];
                    let _ = stream.read(&mut request);
                    let length = 4 * chunks;
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n"
                    );
                    let _ = stream.flush();
                    for _ in 0..chunks {
                        if stream.write_all(b"abcd").is_err() {
                            break;
                        }
                        let _ = stream.flush();
                        std::thread::sleep(pause);
                    }
                }
            });
            (address, handle)
        }

        // Ancien comportement : une lecture en un bloc (`Response::bytes`) avec
        // un délai total de 120 ms coupe le même transfert.
        let (api_url, api_server) = trickle(8, Duration::from_millis(50));
        let response = local_client(120).get(&api_url).send().unwrap();
        assert!(
            response.bytes().is_err(),
            "l'ancien client à délai total doit échouer"
        );
        let _ = api_server.join();

        // Nouveau client : le délai de 120 ms borne l'attente des en-têtes et
        // l'inactivité entre deux morceaux, pas la durée totale (400 ms).
        let (url, server) = trickle(8, Duration::from_millis(50));
        let client = download_builder("Quark-test", DOWNLOAD_IDLE_TIMEOUT)
            .no_proxy()
            .timeout(Duration::from_millis(120))
            .build()
            .unwrap();
        let response = client.get(&url).send().unwrap();
        let body = bytes(response, 1024, "corps de test").unwrap();
        assert_eq!(body.len(), 32, "le transfert lent doit aboutir en entier");
        let _ = server.join();
        assert!(download_client("Quark-test").is_ok());
    }

    #[test]
    fn une_lecture_sans_activite_est_abandonnee() {
        use std::io::Write as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\nabcd");
                let _ = stream.flush();
                // Le serveur se tait ensuite sans fermer la connexion.
                std::thread::sleep(Duration::from_millis(600));
            }
        });
        let client = download_builder("Quark-test", DOWNLOAD_IDLE_TIMEOUT)
            .no_proxy()
            .timeout(Duration::from_millis(150))
            .build()
            .unwrap();
        let started = std::time::Instant::now();
        let response = client.get(&url).send().unwrap();
        assert!(
            bytes(response, 1024, "corps de test").is_err(),
            "une inactivité de lecture doit être signalée"
        );
        assert!(
            started.elapsed() < Duration::from_millis(550),
            "le délai d'inactivité doit couper avant la fin du serveur"
        );
        let _ = server.join();
    }

    #[test]
    fn les_clients_publics_et_de_telechargement_sont_partages() {
        let agent = format!("Quark-test-partage-{}", crate::config::new_id());
        let timeout = Duration::from_secs(17);
        let first = public_client(timeout, &agent).unwrap();
        let second = public_client(timeout, &agent).unwrap();
        let map = PUBLIC_CLIENTS.get().unwrap().lock().unwrap();
        assert_eq!(
            map.keys().filter(|(_, name)| name == &agent).count(),
            1,
            "un seul client public en cache par couple (délai, agent)"
        );
        drop(map);
        // Les deux clones restent utilisables.
        let _ = (&first, &second);

        let download_agent = format!("Quark-test-telechargement-{}", crate::config::new_id());
        let first = download_client(&download_agent).unwrap();
        let second = download_client(&download_agent).unwrap();
        let map = DOWNLOAD_CLIENTS.get().unwrap().lock().unwrap();
        assert_eq!(
            map.keys()
                .filter(|(_, policy, name)| policy == "public" && name == &download_agent)
                .count(),
            1,
            "un seul client de téléchargement en cache par agent et politique"
        );
        drop(map);
        let _ = (&first, &second);
        // Un délai différent garde un client distinct.
        let _other = public_client(Duration::from_secs(18), &agent).unwrap();
        let map = PUBLIC_CLIENTS.get().unwrap().lock().unwrap();
        assert_eq!(
            map.keys().filter(|(_, name)| name == &agent).count(),
            2,
            "un délai différent ne partage pas le même client"
        );
    }

    #[test]
    fn le_resolveur_refuse_les_noms_locaux_avant_toute_connexion() {
        assert!(resolve_public_host("localhost").is_err());
        assert!(resolve_public_host("nas").is_err());
        assert!(resolve_public_host("127.0.0.1").is_err());
    }
    fn spawn_local_server(
        response: Vec<u8>,
        delay: Duration,
    ) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                }
                let _ = stream.write_all(&response);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
        });
        (address, handle)
    }

    fn local_client(timeout_ms: u64) -> reqwest::blocking::Client {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(timeout_ms))
            .no_proxy()
            .build()
            .unwrap()
    }

    #[test]
    fn une_reponse_lente_ou_coupee_est_signalee_sans_bloquer() {
        // Connexion refusée : aucun serveur n'écoute.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        assert!(local_client(500).get(&dead).send().is_err());

        // Serveur qui accepte puis ne répond pas avant le délai client.
        let (slow, handle) = spawn_local_server(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}".to_vec(),
            Duration::from_millis(400),
        );
        let error = local_client(80).get(&slow).send().unwrap_err();
        assert!(error.is_timeout() || error.is_connect(), "{error}");
        let _ = handle.join();

        // Réponse HTTP invalide.
        let (invalid, handle) = spawn_local_server(b"PAS DU HTTP\r\n\r\n".to_vec(), Duration::ZERO);
        assert!(local_client(1000).get(&invalid).send().is_err());
        let _ = handle.join();
    }

    #[test]
    fn une_reponse_tronquee_ou_trop_volumineuse_est_refusee() {
        let (url, handle) = spawn_local_server(
            b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\nabc".to_vec(),
            Duration::ZERO,
        );
        let response = local_client(1000).get(&url).send().unwrap();
        assert!(bytes(response, 100, "corps de test").is_err());
        let _ = handle.join();

        let (url, handle) = spawn_local_server(
            b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n".to_vec(),
            Duration::ZERO,
        );
        let response = local_client(1000).get(&url).send().unwrap();
        let error = bytes(response, 10, "corps de test").unwrap_err();
        assert!(error.contains("trop volumineux"), "{error}");
        let _ = handle.join();

        let (url, handle) = spawn_local_server(
            b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\nnot json".to_vec(),
            Duration::ZERO,
        );
        let response = local_client(1000).get(&url).send().unwrap();
        let error = json::<serde_json::Value>(response, 100, "données de test").unwrap_err();
        assert!(error.contains("illisible"), "{error}");
        let _ = handle.join();
    }
}
