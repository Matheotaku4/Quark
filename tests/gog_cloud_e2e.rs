//! Test de bout en bout du cloud GOG avec le vrai binaire `gogdl`.
//!
//! `QUARK_TEST_GOGDL` donne le chemin du binaire `gogdl` à tester (release de
//! gogdl-quarked ou build local). Sans cette variable, chaque test rend la
//! main sans rien vérifier, comme `QUARK_TEST_LUDUSAVI` dans `src/ludusavi.rs`.
//!
//! Le faux serveur GOG écoute sur la boucle locale et imite le minimum de
//! `gogdl save-sync` : builds, métadonnées de build, liste et objets cloud.
//! Toutes les entrées passent par `cloud_saves::sync` / `sync_with`, donc par le
//! code de production et l'adaptateur `GogAdapter` avec le vrai binaire.

use flate2::read::GzDecoder;
use flate2::{Compression, GzBuilder};
use quark::providers::cloud_saves::{SyncDirection, sync, sync_with};
use quark::providers::model::{Provider, ProviderGame, ProviderGameKey};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PRODUCT_ID: &str = "100";
const CLIENT_ID: &str = "client-id";
const USER_ID: &str = "42";

/// Verrou global : les tests modifient `QUARK_DATA_DIR`,
/// `GOGDL_QUARKED_AUTH` et `GOGDL_QUARKED_TEST_ENDPOINTS`, ils ne doivent donc
/// pas s'exécuter en parallèle dans ce processus.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn test_gogdl() -> Option<PathBuf> {
    std::env::var_os("QUARK_TEST_GOGDL")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

#[derive(Clone, Copy)]
enum Mode {
    Normal,
    Unauthorized,
    Delay(Duration),
}

struct CloudObject {
    body: Vec<u8>,
    hash: String,
    modified: String,
}

struct State {
    base: String,
    mode: Mode,
    cloud: Mutex<BTreeMap<String, CloudObject>>,
    requests: Mutex<Vec<String>>,
    puts: AtomicUsize,
}

impl State {
    fn log(&self, method: &str, path: &str, authorization: Option<&str>) {
        let mut entry = format!("{method} {path}");
        if let Some(value) = authorization {
            entry.push_str(&format!(" auth={value}"));
        }
        self.requests.lock().unwrap().push(entry);
        if method == "PUT" {
            self.puts.fetch_add(1, Ordering::SeqCst);
        }
    }
}

struct Server {
    base: String,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    state: Arc<State>,
}

impl Server {
    fn start(mode: Mode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(State {
            base: base.clone(),
            mode,
            cloud: Mutex::new(BTreeMap::new()),
            requests: Mutex::new(Vec::new()),
            puts: AtomicUsize::new(0),
        });
        let thread_stop = stop.clone();
        let thread_state = state.clone();
        let handle = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = thread_state.clone();
                        // Un fil par connexion : une requête retardée ne bloque
                        // pas les autres tests ni les autres requêtes.
                        thread::spawn(move || {
                            let _ = handle_connection(stream, &state);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base,
            stop,
            handle: Some(handle),
            state,
        }
    }

    fn puts(&self) -> usize {
        self.state.puts.load(Ordering::SeqCst)
    }

    fn requests(&self) -> Vec<String> {
        self.state.requests.lock().unwrap().clone()
    }

    fn seed(&self, name: &str, data: &[u8], modified: i64) {
        self.state.cloud.lock().unwrap().insert(
            name.to_string(),
            CloudObject {
                body: gzip(data),
                hash: format!("seed-hash-{}", name.replace('/', "-")),
                modified: rfc3339(modified),
            },
        );
    }

    fn tamper(&self, name: &str, data: &[u8], modified: i64) {
        self.state.cloud.lock().unwrap().insert(
            name.to_string(),
            CloudObject {
                body: gzip(data),
                hash: "tampered-hash".to_string(),
                modified: rfc3339(modified),
            },
        );
    }

    fn cloud_data(&self, name: &str) -> Option<Vec<u8>> {
        self.state
            .cloud
            .lock()
            .unwrap()
            .get(name)
            .map(|object| gunzip(&object.body))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct Request {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

struct Response {
    status: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

fn handle_connection(mut stream: TcpStream, state: &State) -> std::io::Result<()> {
    let request = read_request(&mut stream)?;
    state.log(
        &request.method,
        &request.path,
        request.headers.get("authorization").map(String::as_str),
    );
    let response = match state.mode {
        Mode::Normal => route(&request, state),
        Mode::Unauthorized => Response {
            status: "401 Unauthorized",
            headers: vec![],
            body: Vec::new(),
        },
        Mode::Delay(delay) => {
            thread::sleep(delay);
            Response {
                status: "200 OK",
                headers: vec![("Content-Type", "application/json".to_string())],
                body: b"{}".to_vec(),
            }
        }
    };
    write_response(&mut stream, response)
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Request> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts
        .next()
        .unwrap_or("/")
        .split('?')
        .next()
        .unwrap_or("/")
        .to_string();
    let mut headers = BTreeMap::new();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header == "\r\n" || header == "\n" {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    if length > 0 {
        reader.read_exact(&mut body)?;
    }
    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

fn write_response(stream: &mut TcpStream, response: Response) -> std::io::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        response.body.len()
    );
    for (name, value) in &response.headers {
        header.push_str(&format!("{name}: {value}\r\n"));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

fn route(request: &Request, state: &State) -> Response {
    if request.method == "GET"
        && request.path == format!("/products/{PRODUCT_ID}/os/windows/builds")
    {
        let body = serde_json::json!({
            "total_count": 1,
            "items": [{
                "build_id": "build-1",
                "branch": null,
                "generation": 2,
                "link": format!("{}/meta/build", state.base)
            }]
        });
        return json_response(&body);
    }
    if request.method == "GET" && request.path == "/meta/build" {
        let meta = serde_json::json!({
            "baseProductId": PRODUCT_ID,
            "installDirectory": "Test Game",
            "clientId": CLIENT_ID,
            "clientSecret": "client-secret",
            "buildId": "build-1",
            "depots": [{"productId": PRODUCT_ID, "languages": ["*"], "manifest": "abc"}],
            "products": [{"productId": PRODUCT_ID, "name": "Test Game"}]
        });
        return Response {
            status: "200 OK",
            headers: vec![("Content-Type", "application/octet-stream".to_string())],
            body: zlib(&serde_json::to_vec(&meta).unwrap()),
        };
    }
    let list_path = format!("/v1/{USER_ID}/{CLIENT_ID}");
    if request.method == "GET" && request.path == list_path {
        let cloud = state.cloud.lock().unwrap();
        let entries: Vec<serde_json::Value> = cloud
            .iter()
            .map(|(name, object)| {
                serde_json::json!({
                    "name": format!("__default/{name}"),
                    "hash": object.hash,
                    "last_modified": object.modified,
                    "size": object.body.len()
                })
            })
            .collect();
        return json_response(&entries);
    }
    if let Some(name) = request
        .path
        .strip_prefix(&format!("{list_path}/__default/"))
    {
        match request.method.as_str() {
            "PUT" => {
                let hash = request
                    .headers
                    .get("etag")
                    .cloned()
                    .unwrap_or_else(|| format!("uploaded-{}", request.body.len()));
                let modified = request
                    .headers
                    .get("x-object-meta-locallastmodified")
                    .cloned()
                    .unwrap_or_else(|| rfc3339(1_700_000_000));
                state.cloud.lock().unwrap().insert(
                    name.to_string(),
                    CloudObject {
                        body: request.body.clone(),
                        hash,
                        modified,
                    },
                );
                Response {
                    status: "201 Created",
                    headers: vec![],
                    body: Vec::new(),
                }
            }
            "GET" => {
                let cloud = state.cloud.lock().unwrap();
                match cloud.get(name) {
                    Some(object) => Response {
                        status: "200 OK",
                        headers: vec![
                            ("Content-Type", "application/octet-stream".to_string()),
                            ("Content-Encoding", "gzip".to_string()),
                            ("X-Object-Meta-LocalLastModified", object.modified.clone()),
                        ],
                        body: object.body.clone(),
                    },
                    None => Response {
                        status: "404 Not Found",
                        headers: vec![],
                        body: Vec::new(),
                    },
                }
            }
            "DELETE" => {
                state.cloud.lock().unwrap().remove(name);
                Response {
                    status: "204 No Content",
                    headers: vec![],
                    body: Vec::new(),
                }
            }
            _ => Response {
                status: "405 Method Not Allowed",
                headers: vec![],
                body: Vec::new(),
            },
        }
    } else {
        Response {
            status: "404 Not Found",
            headers: vec![],
            body: Vec::new(),
        }
    }
}

fn json_response<T: serde::Serialize>(value: &T) -> Response {
    Response {
        status: "200 OK",
        headers: vec![("Content-Type", "application/json".to_string())],
        body: serde_json::to_vec(value).unwrap(),
    }
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), Compression::new(6));
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn gunzip(data: &[u8]) -> Vec<u8> {
    let mut decoder = GzDecoder::new(data);
    let mut output = Vec::new();
    decoder.read_to_end(&mut output).unwrap();
    output
}

/// Horodatage RFC 3339, comme celui publié par GOG (`+00:00`).
fn rfc3339(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let seconds = epoch.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}+00:00",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Date civile depuis le nombre de jours après 1970-01-01 (algorithme de
/// Howard Hinnant, comme `clock.rs` de gogdl-core).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

fn set_mtime(path: &Path, seconds: f64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    let time = UNIX_EPOCH + Duration::from_secs_f64(seconds);
    file.set_times(std::fs::FileTimes::new().set_modified(time))
        .unwrap();
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "quark-gog-cloud-{name}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Verrou d'environnement : garde le verrou global pendant toute la durée du
/// test et retire les variables à la fin, même si le test échoue.
struct EnvGuard {
    _lock: MutexGuard<'static, ()>,
}

impl EnvGuard {
    fn set(data_dir: &Path, auth: &Path, endpoints: &Path) -> Self {
        let lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Édition 2024 : modifier l'environnement du processus est `unsafe`.
        // Le verrou global garantit qu'aucun autre test de ce binaire ne lit
        // ou ne modifie ces variables en même temps.
        unsafe {
            std::env::set_var("QUARK_DATA_DIR", data_dir);
            std::env::set_var("GOGDL_QUARKED_AUTH", auth);
            std::env::set_var("GOGDL_QUARKED_TEST_ENDPOINTS", endpoints);
            std::env::remove_var("GOGDL_CONFIG_PATH");
        }
        Self { _lock: lock }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        unsafe {
            std::env::remove_var("QUARK_DATA_DIR");
            std::env::remove_var("GOGDL_QUARKED_AUTH");
            std::env::remove_var("GOGDL_QUARKED_TEST_ENDPOINTS");
        }
    }
}

struct Harness {
    _root: TempDir,
    data_dir: PathBuf,
    saves: PathBuf,
    _env: EnvGuard,
}

impl Harness {
    fn new(name: &str, server: &Server, gogdl: &Path) -> Self {
        let root = TempDir::new(name);
        let data_dir = root.path.join("data");
        let tools = data_dir.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        let installed = tools.join("gogdl");
        std::fs::copy(gogdl, &installed).unwrap();
        std::fs::set_permissions(&installed, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Fausse session : jetons factices, expiration lointaine, aucun secret.
        let auth = data_dir.join("gogdl-auth.json");
        let now = now_secs();
        let session = serde_json::json!({
            "46899977096215655": {
                "access_token": "fake-access-token",
                "expires_in": 86400,
                "refresh_token": "fake-refresh-token",
                "loginTime": now,
                "user_id": USER_ID,
                "token_type": "bearer"
            },
            CLIENT_ID: {
                "access_token": "fake-client-access-token",
                "expires_in": 86400,
                "refresh_token": "fake-refresh-token",
                "loginTime": now,
                "user_id": USER_ID,
                "token_type": "bearer"
            }
        });
        std::fs::write(&auth, serde_json::to_vec(&session).unwrap()).unwrap();

        let endpoints = root.path.join("endpoints.json");
        std::fs::write(
            &endpoints,
            serde_json::to_vec(&serde_json::json!({
                "auth": server.base,
                "embed": server.base,
                "api": server.base,
                "content_system": server.base,
                "cdn": server.base,
                "cloud": server.base,
                "gameplay": server.base,
                "users": server.base
            }))
            .unwrap(),
        )
        .unwrap();

        let saves = root.path.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        let env = EnvGuard::set(&data_dir, &auth, &endpoints);
        Self {
            _root: root,
            data_dir,
            saves,
            _env: env,
        }
    }
}

fn gog_record() -> ProviderGame {
    ProviderGame {
        key: ProviderGameKey {
            provider: Provider::Gog,
            product_id: PRODUCT_ID.to_string(),
        },
        title: "Test Game".to_string(),
        ..ProviderGame::default()
    }
}

/// Processus `gogdl` de ce test encore présents dans `/proc` (le chemin de la
/// session contient le dossier temporaire unique du test).
fn gogdl_processes(data_dir: &Path) -> Vec<u32> {
    let needle = data_dir.display().to_string();
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return found;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        let text = String::from_utf8_lossy(&cmdline).replace('\0', " ");
        if text.contains(&needle) {
            found.push(pid);
        }
    }
    found
}

#[test]
fn gog_cloud_premier_telechargement() {
    let Some(gogdl) = test_gogdl() else {
        return;
    };
    let server = Server::start(Mode::Normal);
    let harness = Harness::new("premier", &server, &gogdl);
    server.seed("slot/save1.sav", b"cloud-save-1", 1_700_000_000);
    server.seed("profile.sav", b"cloud-profile", 1_700_000_050);
    let record = gog_record();

    let report = sync(
        &record,
        Some(&harness.saves),
        None,
        None,
        SyncDirection::Both,
    )
    .expect("premier telechargement");
    assert_eq!(
        std::fs::read(harness.saves.join("slot/save1.sav")).unwrap(),
        b"cloud-save-1"
    );
    assert_eq!(
        std::fs::read(harness.saves.join("profile.sav")).unwrap(),
        b"cloud-profile"
    );
    assert_eq!(report.message, "sauvegarde cloud téléchargée");
    let stored = report.timestamp.expect("horodatage de synchro renvoye");
    assert!(stored > 1_700_000_050, "horodatage invalide : {stored}");
    assert_eq!(server.puts(), 0);

    // L'horodatage mémorisé est renvoyé à la synchro suivante : rien ne bouge.
    let again = sync(
        &record,
        Some(&harness.saves),
        Some(stored),
        None,
        SyncDirection::Both,
    )
    .expect("seconde synchro");
    assert_eq!(server.puts(), 0);
    assert_eq!(
        std::fs::read(harness.saves.join("slot/save1.sav")).unwrap(),
        b"cloud-save-1"
    );
    assert!(again.timestamp.is_some());
}

#[test]
fn gog_cloud_envoi() {
    let Some(gogdl) = test_gogdl() else {
        return;
    };
    let server = Server::start(Mode::Normal);
    let harness = Harness::new("envoi", &server, &gogdl);
    let record = gog_record();

    let save = harness.saves.join("save.sav");
    std::fs::write(&save, b"version-1").unwrap();
    set_mtime(&save, now_secs());
    let first = sync(
        &record,
        Some(&harness.saves),
        None,
        None,
        SyncDirection::Both,
    )
    .expect("envoi initial");
    assert_eq!(first.message, "sauvegarde locale envoyée dans le cloud");
    let first_ts = first.timestamp.expect("horodatage du premier envoi");
    assert_eq!(server.puts(), 1);
    assert_eq!(
        server.cloud_data("save.sav").as_deref(),
        Some(&b"version-1"[..])
    );

    // Fichier local plus récent que l'horodatage : il part vers le cloud.
    std::fs::write(&save, b"version-2").unwrap();
    set_mtime(&save, now_secs() + 5.0);
    let second = sync(
        &record,
        Some(&harness.saves),
        Some(first_ts),
        None,
        SyncDirection::Both,
    )
    .expect("envoi du fichier plus recent");
    assert_eq!(second.message, "sauvegarde locale envoyée dans le cloud");
    assert_eq!(server.puts(), 2);
    assert_eq!(
        server.cloud_data("save.sav").as_deref(),
        Some(&b"version-2"[..])
    );
    let second_ts = second.timestamp.expect("horodatage du second envoi");
    assert!(second_ts >= first_ts);
}

#[test]
fn gog_cloud_conflit() {
    let Some(gogdl) = test_gogdl() else {
        return;
    };
    let server = Server::start(Mode::Normal);
    let harness = Harness::new("conflit", &server, &gogdl);
    let record = gog_record();

    let save = harness.saves.join("save.sav");
    std::fs::write(&save, b"version-1").unwrap();
    set_mtime(&save, now_secs());
    let first = sync(
        &record,
        Some(&harness.saves),
        None,
        None,
        SyncDirection::Both,
    )
    .expect("envoi initial");
    let timestamp = first.timestamp.expect("horodatage initial");

    // Les deux côtés changent depuis l'horodatage.
    std::fs::write(&save, b"local-change").unwrap();
    set_mtime(&save, now_secs() + 10.0);
    server.tamper("save.sav", b"cloud-change", timestamp + 20);
    let puts_before = server.puts();

    let error = sync(
        &record,
        Some(&harness.saves),
        Some(timestamp),
        None,
        SyncDirection::Both,
    )
    .expect_err("un conflit doit etre signale");
    assert!(
        error.contains("conflit de sauvegarde GOG"),
        "message de conflit attendu : {error}"
    );
    // Aucun nouvel horodatage n'est enregistré : la synchro suivante avec
    // l'ancien horodatage voit toujours le conflit.
    assert_eq!(server.puts(), puts_before);
    assert_eq!(std::fs::read(&save).unwrap(), b"local-change");
    assert_eq!(
        server.cloud_data("save.sav").as_deref(),
        Some(&b"cloud-change"[..])
    );
    let again = sync(
        &record,
        Some(&harness.saves),
        Some(timestamp),
        None,
        SyncDirection::Both,
    );
    assert!(again.is_err(), "le conflit ne doit pas disparaitre");
}

#[test]
fn gog_cloud_avant_lancement_telechargement_seul() {
    let Some(gogdl) = test_gogdl() else {
        return;
    };
    let server = Server::start(Mode::Normal);
    let harness = Harness::new("lancement", &server, &gogdl);
    let record = gog_record();

    let save = harness.saves.join("save.sav");
    std::fs::write(&save, b"version-1").unwrap();
    set_mtime(&save, now_secs());
    let first = sync(
        &record,
        Some(&harness.saves),
        None,
        None,
        SyncDirection::Both,
    )
    .expect("envoi initial");
    let timestamp = first.timestamp.expect("horodatage initial");

    // Fichier local plus récent : avant un lancement, il ne doit pas partir.
    std::fs::write(&save, b"local-newer").unwrap();
    set_mtime(&save, now_secs() + 10.0);
    let puts_before = server.puts();
    let requests_before = server.requests().len();
    let report = sync_with(
        &record,
        Some(&harness.saves),
        Some(timestamp),
        None,
        SyncDirection::DownloadOnly,
        Duration::from_secs(30),
    )
    .expect("synchro avant lancement");
    assert_eq!(
        server.puts(),
        puts_before,
        "--skip-upload doit bloquer l'envoi"
    );
    assert_eq!(std::fs::read(&save).unwrap(), b"local-newer");
    assert_eq!(
        server.cloud_data("save.sav").as_deref(),
        Some(&b"version-1"[..])
    );
    assert_eq!(report.timestamp, Some(timestamp));
    let requests = server.requests();
    let new_requests = &requests[requests_before..];
    assert!(
        !new_requests.is_empty() && new_requests.iter().all(|line| !line.starts_with("PUT ")),
        "aucune requete d'envoi attendue : {new_requests:?}"
    );
}

#[test]
fn gog_cloud_delai_depasse_tue_gogdl() {
    let Some(gogdl) = test_gogdl() else {
        return;
    };
    let server = Server::start(Mode::Delay(Duration::from_secs(8)));
    let harness = Harness::new("delai", &server, &gogdl);
    let record = gog_record();

    let started = Instant::now();
    let error = sync_with(
        &record,
        Some(&harness.saves),
        None,
        None,
        SyncDirection::Both,
        Duration::from_secs(1),
    )
    .expect_err("le serveur retarde plus que le delai");
    let elapsed = started.elapsed();
    assert!(
        error.contains("délai"),
        "erreur de delai attendue : {error}"
    );
    assert!(
        elapsed >= Duration::from_millis(800),
        "retour trop tot : {elapsed:?}"
    );
    assert!(
        elapsed <= Duration::from_secs(6),
        "retour hors delai (+ marge de 5 s) : {elapsed:?}"
    );
    thread::sleep(Duration::from_millis(150));
    let alive = gogdl_processes(&harness.data_dir);
    assert!(
        alive.is_empty(),
        "processus gogdl encore vivant : {alive:?}"
    );
}

#[test]
fn gog_cloud_session_expiree() {
    let Some(gogdl) = test_gogdl() else {
        return;
    };
    let server = Server::start(Mode::Unauthorized);
    let harness = Harness::new("session", &server, &gogdl);
    let record = gog_record();

    let error = sync(
        &record,
        Some(&harness.saves),
        None,
        None,
        SyncDirection::Both,
    )
    .expect_err("un 401 doit etre une erreur");
    assert!(
        !error.contains("synchronisation terminée"),
        "message de succes inattendu : {error}"
    );
    assert!(
        error.contains("gogdl n'a pas pu synchroniser"),
        "erreur gogdl attendue : {error}"
    );
    assert!(
        error.contains("401") || error.to_lowercase().contains("refused"),
        "cause 401 attendue : {error}"
    );
    assert!(!server.requests().is_empty());
}
