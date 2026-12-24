use super::flow::{
    FlowHttpRequest, FlowHttpResponse, FlowTransport, clear_flow_cache, lock_flow_cache,
    peek_cache, search_flow_with, search_flow_with_scope,
};
use super::html::{FieldFormat, FieldSpec, HtmlDriver};
use super::http::{HttpMethod, ResponseEncoding, render_request_body};
use super::*;
use crate::extensions::parse_manifest;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("../testdata/sites/", $name))
    };
}

fn site(id: &str) -> SiteDefinition {
    let manifest = parse_manifest(include_bytes!("../testdata/sites/quark-sites.json"))
        .expect("manifeste officiel valide");
    manifest
        .sites
        .into_iter()
        .find(|site| site.id == id)
        .unwrap_or_else(|| panic!("site {id} absent du manifeste"))
}

fn json_driver() -> JsonDriver {
    serde_json::from_value(json!({
        "driver": "json",
        "request": {"method": "GET", "url": "https://example.com/api?q={query}"},
        "list": "data.results",
        "title": "title",
        "url": "https://example.com/game/{slug}",
        "detail": ["{size}", "{version}"],
        "cover": ["cover", "poster"],
        "limit": 8
    }))
    .expect("driver json")
}

fn html_driver() -> HtmlDriver {
    serde_json::from_value(json!({
        "driver": "html",
        "request": {"method": "GET", "url": "https://example.com/search?q={query}"},
        "items": "div.result",
        "title": {"selector": "h2"},
        "url": {"selector": "a", "attr": "href"},
        "detail": [{"selector": ".size"}],
        "cover": {"selector": "img", "attr": "data-src"},
        "limit": 8
    }))
    .expect("driver html")
}

struct MockCall {
    method: HttpMethod,
    url: String,
    headers: BTreeMap<String, String>,
    body: Option<String>,
}

struct MockTransport {
    responses: HashMap<String, Vec<(u16, String)>>,
    calls: RefCell<Vec<MockCall>>,
}

impl MockTransport {
    fn new() -> Self {
        Self {
            responses: HashMap::new(),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn reply(mut self, url: &str, status: u16, body: &str) -> Self {
        self.responses
            .entry(url.to_string())
            .or_default()
            .push((status, body.to_string()));
        self
    }
}

impl FlowTransport for MockTransport {
    fn send(&self, request: &FlowHttpRequest) -> Result<FlowHttpResponse, String> {
        self.calls.borrow_mut().push(MockCall {
            method: request.method,
            url: request.url.clone(),
            headers: request.headers.clone(),
            body: request.body.clone(),
        });
        let Some(replies) = self.responses.get(&request.url) else {
            return Ok(FlowHttpResponse {
                status: 404,
                text: String::new(),
            });
        };
        if replies.is_empty() {
            return Ok(FlowHttpResponse {
                status: 404,
                text: String::new(),
            });
        }
        let index = self
            .calls
            .borrow()
            .iter()
            .filter(|call| call.url == request.url)
            .count()
            .saturating_sub(1)
            .min(replies.len() - 1);
        let (status, text) = &replies[index];
        Ok(FlowHttpResponse {
            status: *status,
            text: text.clone(),
        })
    }
}

#[test]
fn le_manifeste_officiel_declare_huit_sites_generiques() {
    let manifest = parse_manifest(include_bytes!("../testdata/sites/quark-sites.json"))
        .expect("manifeste officiel valide");
    assert_eq!(manifest.sites.len(), 8);
    let ids: Vec<&str> = manifest.sites.iter().map(|site| site.id.as_str()).collect();
    for expected in [
        "gamebounty",
        "ankergames",
        "astralgames",
        "kryoto",
        "onlinefix",
        "scenecat",
        "arkona",
        "zeigames",
    ] {
        assert!(ids.contains(&expected), "site absent : {expected}");
    }
}

#[test]
fn un_driver_json_se_deserialise() {
    let driver = json_driver();
    assert_eq!(driver.list, "data.results");
    assert_eq!(driver.limit, 8);
    assert!(driver.dedupe);
}

#[test]
fn le_driver_json_lit_une_liste_et_construit_les_liens() {
    let body = r#"{"data":{"results":[
      {"title":"Portal 2","slug":"portal-2","size":"8 GB","version":"1.0",
       "cover":"https://cdn/portal.jpg"}
    ]}}"#;
    let hits = parse_json(&json_driver(), body).unwrap();
    assert_eq!(hits[0].title, "Portal 2");
    assert_eq!(hits[0].url, "https://example.com/game/portal-2");
    assert_eq!(hits[0].detail, "8 GB · 1.0");
    assert_eq!(hits[0].cover.as_deref(), Some("https://cdn/portal.jpg"));
}

#[test]
fn le_driver_json_refuse_une_liste_absente() {
    assert!(parse_json(&json_driver(), "{}").is_err());
}

#[test]
fn le_driver_json_respecte_la_limite_et_les_doublons() {
    let mut driver = json_driver();
    driver.limit = 2;
    let body = r#"{"data":{"results":[
      {"title":"Portal 2","slug":"a"},{"title":"Portal 2","slug":"a"},
      {"title":"Portal 2","slug":"b"},{"title":"Portal 2","slug":"c"}
    ]}}"#;
    let hits = parse_json(&driver, body).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[1].url, "https://example.com/game/b");
    driver.dedupe = false;
    assert_eq!(parse_json(&driver, body).unwrap().len(), 2);
}

#[test]
fn le_driver_html_lit_les_selecteurs_et_les_attributs() {
    let body = r#"<div class="result">
      <h2>Portal 2</h2><a href="/game/portal-2">lien</a>
      <span class="size">8 GB</span><img data-src="/cover.jpg">
    </div>"#;
    let hits = parse_html(&html_driver(), body, "https://example.com/search").unwrap();
    assert_eq!(hits[0].title, "Portal 2");
    assert_eq!(hits[0].url, "https://example.com/game/portal-2");
    assert_eq!(hits[0].detail, "8 GB");
    assert_eq!(
        hits[0].cover.as_deref(),
        Some("https://example.com/cover.jpg")
    );
}

#[test]
fn le_driver_html_lit_un_modele_et_un_prefixe() {
    let mut driver = html_driver();
    driver.url = FieldSpec {
        selector: "div.result".to_string(),
        attr: Some("id".to_string()),
        template: Some("https://example.com/game/{value}".to_string()),
        strip_prefix: Some("game-".to_string()),
        strip_suffix: None,
        format: FieldFormat::Text,
    };
    let body = r#"<div class="result" id="game-portal-2"><h2>Portal 2</h2></div>"#;
    let hits = parse_html(&driver, body, "https://example.com/search").unwrap();
    assert_eq!(hits[0].url, "https://example.com/game/portal-2");
}

#[test]
fn le_driver_html_refuse_un_selecteur_invalide() {
    let mut driver = html_driver();
    driver.items = "div[".to_string();
    assert!(parse_html(&driver, "", "https://example.com/").is_err());
}

#[test]
fn le_driver_html_respecte_la_limite_et_les_doublons() {
    let mut driver = html_driver();
    driver.limit = 2;
    let body = r#"<div class="result"><h2>A</h2><a href="/a"></a></div>
      <div class="result"><h2>A</h2><a href="/a"></a></div>
      <div class="result"><h2>B</h2><a href="/b"></a></div>
      <div class="result"><h2>C</h2><a href="/c"></a></div>"#;
    let hits = parse_html(&driver, body, "https://example.com/").unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[1].title, "B");
}

#[test]
fn le_champ_bytes_formate_la_taille() {
    let _langue = crate::i18n::language_test_lock();
    crate::i18n::set_language(crate::config::UiLanguage::French);
    let mut driver = html_driver();
    driver.detail = vec![FieldSpec {
        selector: "span".to_string(),
        attr: Some("data-size".to_string()),
        template: None,
        strip_prefix: None,
        strip_suffix: None,
        format: FieldFormat::Bytes,
    }];
    let body = r#"<div class="result"><h2>Jeu</h2><a href="/jeu"></a>
      <span data-size="879247148"></span></div>"#;
    let hits = parse_html(&driver, body, "https://example.com/").unwrap();
    assert_eq!(hits[0].detail, "838,5 Mo");
}

#[test]
fn les_redirections_doivent_rester_publiques_et_en_https() {
    let allowed = |url: &str| crate::net::validate_public_https(url, false).is_ok();
    assert!(allowed("https://example.org/resultats"));
    assert!(!allowed("http://example.org/resultats"));
    assert!(!allowed("https://127.0.0.1/admin"));
    assert!(!allowed("https://192.168.1.10/route"));
    assert!(!allowed("https://localhost:8080/"));
}

#[test]
fn le_corps_de_requete_encode_la_recherche_sans_injection() {
    let form = render_request_body("q={query}", "a&b=c d", None);
    assert_eq!(form, "q=a%26b%3Dc+d");
    let json_body = render_request_body(
        r#"{"q":"{query}"}"#,
        "a\"b&c",
        Some("application/json; charset=utf-8"),
    );
    let parsed: Value = serde_json::from_str(&json_body).unwrap();
    assert_eq!(parsed["q"].as_str(), Some("a\"b&c"));
}

#[test]
fn les_resultats_hors_sujet_sont_ecartes() {
    let hits = vec![
        SiteHit {
            title: "Portal 2".into(),
            url: "https://example/portal-2".into(),
            detail: String::new(),
            cover: None,
        },
        SiteHit {
            title: "POSTAL 2".into(),
            url: "https://example/postal-2".into(),
            detail: String::new(),
            cover: None,
        },
        SiteHit {
            title: "Portal".into(),
            url: "https://example/portal".into(),
            detail: String::new(),
            cover: None,
        },
        SiteHit {
            title: "Portal Knights".into(),
            url: "https://example/portal-knights".into(),
            detail: String::new(),
            cover: None,
        },
    ];
    let kept = filter_relevant(hits, "Portal 2", &RelevanceSpec::default());
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].title, "Portal 2");
    // La ponctuation varie d'un site à l'autre sans perdre le résultat.
    assert_eq!(search_key("The Witcher 3: Wild Hunt"), "witcher3wildhunt");
    assert_eq!(search_key("S.T.A.L.K.E.R. 2"), search_key("STALKER 2"));
    assert_eq!(search_key("Half-Life 2"), search_key("Half Life 2"));
}

#[test]
fn les_alias_de_pertinence_rapprochent_les_chiffres_romains() {
    let hit = SiteHit {
        title: "Baldur's Gate III".into(),
        url: "https://example/bg3".into(),
        detail: String::new(),
        cover: None,
    };
    assert!(
        filter_relevant(
            vec![hit.clone()],
            "Baldur's Gate 3",
            &RelevanceSpec::default()
        )
        .is_empty()
    );
    let mut relevance = RelevanceSpec::default();
    relevance
        .aliases
        .insert("3".to_string(), vec!["iii".to_string()]);
    assert_eq!(
        filter_relevant(vec![hit.clone()], "Baldur's Gate 3", &relevance).len(),
        1
    );
    let off = RelevanceSpec {
        mode: RelevanceMode::Off,
        ..Default::default()
    };
    assert_eq!(filter_relevant(vec![hit], "Baldur's Gate 3", &off).len(), 1);
}

#[test]
fn kryoto_et_gamebounty_lisent_leurs_reponses_reelles() {
    let kryoto = site("kryoto");
    let SiteDriver::Json(driver) = &kryoto.driver else {
        panic!("kryoto doit rester un driver json");
    };
    let hits = parse_json(driver, fixture!("kryoto-balatro.json")).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Balatro");
    assert_eq!(hits[0].url, "https://kryo.to/game/balatro");
    assert_eq!(hits[0].detail, "LocalThunk · 2024");
    assert!(
        hits[0]
            .cover
            .as_deref()
            .is_some_and(|url| url.contains("library_600x900.jpg"))
    );

    let gamebounty = site("gamebounty");
    let SiteDriver::Json(driver) = &gamebounty.driver else {
        panic!("gamebounty doit rester un driver json");
    };
    let hits = parse_json(driver, fixture!("gamebounty-balatro.json")).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Balatro");
    assert_eq!(hits[0].url, "https://gamebounty.st/balatro");
    assert_eq!(hits[0].detail, "245.1 MB · Build 17459173");
    assert!(hits[0].cover.is_some());
}

#[test]
fn onlinefix_lit_le_windows_1251_et_les_articles() {
    use super::http::decode_windows_1251;
    assert_eq!(decode_windows_1251(b"\xCF\xF0\xE8\xE2\xE5\xF2"), "Привет");

    let onlinefix = site("onlinefix");
    let SiteDriver::Html(driver) = &onlinefix.driver else {
        panic!("onlinefix doit rester un driver html");
    };
    assert_eq!(driver.request.encoding, ResponseEncoding::Windows1251);
    let body = r#"
      <div class="article clr">
        <a class="big-link" href="https://online-fix.me/games/rpg/17004-elden-ring-po-seti.html"></a>
        <a class="img" href="https://online-fix.me/games/rpg/17004-elden-ring-po-seti.html">
          <img data-src="https://online-fix.me/poster.jpg" alt="">
        </a>
        <h2 class="title">Elden Ring по сети</h2>
      </div>
    "#;
    let hits = parse_html(driver, body, "https://online-fix.me/").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Elden Ring по сети");
    assert_eq!(
        hits[0].url,
        "https://online-fix.me/games/rpg/17004-elden-ring-po-seti.html"
    );
    assert_eq!(
        hits[0].cover.as_deref(),
        Some("https://online-fix.me/poster.jpg")
    );
}

#[test]
fn zeigames_garde_balatro_parmi_les_resultats() {
    let zeigames = site("zeigames");
    let SiteDriver::Html(driver) = &zeigames.driver else {
        panic!("zeigames doit rester un driver html");
    };
    let hits = parse_html(
        driver,
        fixture!("zeigames-balatro.html"),
        "https://zeigames.com/search/?q=balatro",
    )
    .unwrap();
    // Dix liens réels dont un doublon : neuf restent, dont Balatro en dernier.
    assert_eq!(hits.len(), 9);
    assert!(
        hits.iter()
            .any(|hit| hit.title.starts_with("Balatro Free Download"))
    );
    let kept = filter_relevant(hits, "balatro", &zeigames.relevance);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].title, "Balatro Free Download (v1.0.1o)");
    assert!(kept[0].url.starts_with("https://zeigames.com/topic/"));
    assert!(kept[0].url.contains("balatro"));
}

#[test]
fn scenecat_lit_les_lignes_et_ignore_une_recherche_vide() {
    let _langue = crate::i18n::language_test_lock();
    crate::i18n::set_language(crate::config::UiLanguage::French);
    let scenecat = site("scenecat");
    let SiteDriver::Html(driver) = &scenecat.driver else {
        panic!("scenecat doit rester un driver html");
    };
    let hits = parse_html(
        driver,
        fixture!("scenecat-elden-ring.html"),
        "https://scene.cat/?q=elden+ring",
    )
    .unwrap();
    assert!(hits.len() >= 2);
    assert_eq!(
        hits[0].title,
        "ELDEN.RING.NIGHTREIGN.The.Forsaken.Hollows-RUNE"
    );
    assert_eq!(hits[0].url, "https://scene.cat/release/1041");
    assert_eq!(hits[0].detail, "iso · 26,1 Go");
    assert!(
        hits[0]
            .cover
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    );

    let empty = parse_html(
        driver,
        fixture!("scenecat-balatro.html"),
        "https://scene.cat/?q=balatro",
    )
    .unwrap();
    assert!(empty.is_empty());
    let error = super::http::check_blocked("Just a moment...", &driver.request.blocked)
        .expect_err("page de vérification refusée");
    assert!(error.contains("vérification"));
}

fn astral_transport(with_action_chunk: bool) -> MockTransport {
    let page_url = "https://astralgames.net/search?q=balatro";
    let chunk_url = "https://astralgames.net/_next/static/chunks/36z_gr8lta-w_.js";
    let mut mock = MockTransport::new()
        .reply(page_url, 200, fixture!("astralgames-search-page.html"))
        .reply(page_url, 200, fixture!("astralgames-rsc-balatro.txt"));
    if with_action_chunk {
        mock = mock.reply(chunk_url, 200, fixture!("astralgames-chunk-excerpt.js"));
    }
    mock
}

#[test]
fn astralgames_flux_decouvre_l_action_et_lit_les_resultats() {
    let astral = site("astralgames");
    let SiteDriver::Flow(driver) = &astral.driver else {
        panic!("astralgames doit utiliser le driver flow");
    };
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let mock = astral_transport(true);
    let hits = search_flow_with(driver, &astral, "balatro", &mock).unwrap();
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0].title, "Balatro");
    assert_eq!(hits[0].url, "https://astralgames.net/game/balatro");
    assert_eq!(hits[0].detail, "73 MB · Build 17459173");
    assert!(
        hits[0]
            .cover
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    );
    let kept = filter_relevant(hits, "balatro", &astral.relevance);
    assert_eq!(kept.len(), 1);

    let calls = mock.calls.borrow();
    let post = calls
        .iter()
        .find(|call| call.method == HttpMethod::Post)
        .expect("requête POST Next.js");
    assert_eq!(
        post.body.as_deref(),
        Some(
            r#"["balatro",{"page":1,"limit":12,"sortBy":"relevance","timeframe":"all","tier":null}]"#
        )
    );
    assert_eq!(
        post.headers.get("Next-Action").map(String::as_str),
        Some("60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03")
    );
    assert_eq!(
        post.headers.get("Content-Type").map(String::as_str),
        Some("text/plain;charset=UTF-8")
    );
    assert_eq!(
        post.headers.get("Accept").map(String::as_str),
        Some("text/x-component")
    );
    assert!(
        calls
            .iter()
            .any(|call| call.url.ends_with("/_next/static/chunks/36z_gr8lta-w_.js"))
    );
}

#[test]
fn astralgames_flux_garde_l_action_en_cache_et_accepte_une_recherche_vide() {
    let astral = site("astralgames");
    let SiteDriver::Flow(driver) = &astral.driver else {
        panic!("astralgames doit utiliser le driver flow");
    };
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let first = astral_transport(true);
    search_flow_with(driver, &astral, "balatro", &first).unwrap();

    let page_url = "https://astralgames.net/search?q=balatro";
    let cached = MockTransport::new().reply(page_url, 200, fixture!("astralgames-rsc-balatro.txt"));
    let hits = search_flow_with(driver, &astral, "balatro", &cached).unwrap();
    assert_eq!(hits.len(), 3);
    assert_eq!(
        cached.calls.borrow().len(),
        1,
        "aucune redécouverte avec le cache"
    );
    assert_eq!(cached.calls.borrow()[0].method, HttpMethod::Post);

    let empty_url = "https://astralgames.net/search?q=zzzzqqqzzz";
    let empty = MockTransport::new().reply(empty_url, 200, fixture!("astralgames-rsc-empty.txt"));
    let hits = search_flow_with(driver, &astral, "zzzzqqqzzz", &empty).unwrap();
    assert!(
        hits.is_empty(),
        "une réponse 200 sans jeu n'est pas une erreur"
    );
}

#[test]
fn astralgames_flux_reessaie_apres_une_action_expiree() {
    let astral = site("astralgames");
    let SiteDriver::Flow(driver) = &astral.driver else {
        panic!("astralgames doit utiliser le driver flow");
    };
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    // La même URL sert au GET de la page et au POST : le premier appel POST
    // doit répondre 404. On utilise un transport dédié pour ce scénario.
    struct RetryTransport {
        page: &'static str,
        chunk: &'static str,
        rsc: &'static str,
        posts: RefCell<usize>,
        gets: RefCell<usize>,
    }
    impl FlowTransport for RetryTransport {
        fn send(&self, request: &FlowHttpRequest) -> Result<FlowHttpResponse, String> {
            if request.method == HttpMethod::Post {
                let mut posts = self.posts.borrow_mut();
                *posts += 1;
                return Ok(FlowHttpResponse {
                    status: if *posts == 1 { 404 } else { 200 },
                    text: if *posts == 1 {
                        String::new()
                    } else {
                        self.rsc.to_string()
                    },
                });
            }
            let mut gets = self.gets.borrow_mut();
            *gets += 1;
            let text = if request.url.contains("36z_gr8lta-w_.js") {
                self.chunk
            } else {
                self.page
            };
            Ok(FlowHttpResponse {
                status: 200,
                text: text.to_string(),
            })
        }
    }
    let transport = RetryTransport {
        page: fixture!("astralgames-search-page.html"),
        chunk: fixture!("astralgames-chunk-excerpt.js"),
        rsc: fixture!("astralgames-rsc-balatro.txt"),
        posts: RefCell::new(0),
        gets: RefCell::new(0),
    };
    let hits = search_flow_with(driver, &astral, "balatro", &transport).unwrap();
    assert_eq!(hits.len(), 3);
    assert_eq!(*transport.posts.borrow(), 2, "un seul nouvel essai");
}

#[test]
fn astralgames_flux_echoue_proprement_si_l_action_reste_invalide() {
    let astral = site("astralgames");
    let SiteDriver::Flow(driver) = &astral.driver else {
        panic!("astralgames doit utiliser le driver flow");
    };
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let page_url = "https://astralgames.net/search?q=balatro";
    let mock = MockTransport::new().reply(page_url, 404, "");
    let error = search_flow_with(driver, &astral, "balatro", &mock).unwrap_err();
    assert!(error.contains("expirée"), "message inattendu : {error}");
    let posts = mock
        .calls
        .borrow()
        .iter()
        .filter(|call| call.method == HttpMethod::Post)
        .count();
    assert_eq!(posts, 2);
}

#[test]
fn ankergames_repli_sur_le_premier_mot_quand_l_api_ne_trouve_rien() {
    let anker = site("ankergames");
    let SiteDriver::Flow(driver) = &anker.driver else {
        panic!("ankergames doit utiliser le driver flow");
    };
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let query = "Baldur's Gate 3";
    let first_url = format!(
        "https://ankergames.net/api/v1/games?search={}&limit=8",
        urlencode(query)
    );
    let fallback_url = "https://ankergames.net/api/v1/games?search=Baldur&limit=8";
    let mock = MockTransport::new()
        .reply(&first_url, 200, fixture!("ankergames-baldurs-gate-3.json"))
        .reply(fallback_url, 200, fixture!("ankergames-baldur.json"));
    let hits = search_flow_with(driver, &anker, query, &mock).unwrap();
    assert_eq!(hits.len(), 3);
    let kept = filter_relevant(hits, query, &anker.relevance);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].title, "Baldur’s Gate 3");
    assert_eq!(kept[0].url, "https://ankergames.net/game/baldurs-gate-3");
    assert!(kept[0].detail.contains("130.1 Go"));
    assert!(kept[0].detail.contains("v4.1.1.7854485"));
    assert_eq!(mock.calls.borrow().len(), 2);
}

#[test]
fn un_flux_invalide_est_refuse() {
    fn validate(value: Value) -> Result<(), String> {
        let driver: FlowDriver = serde_json::from_value(value).expect("structure du flux");
        validate_driver(&SiteDriver::Flow(Box::new(driver)))
    }
    let base_parse = json!({
        "format": "json", "list": "data", "title": "title",
        "url": "https://example.com/{slug}"
    });
    let base_step = json!({
        "type": "request", "url": "https://example.com/search?q={query}",
        "save": "response"
    });
    let valid = json!({"steps": [base_step.clone()], "parse": base_parse.clone()});
    assert!(validate(valid).is_ok(), "flux minimal valide");

    let mut bad_url = base_step.clone();
    bad_url["url"] = json!("http://example.com/?q={query}");
    assert!(validate(json!({"steps": [bad_url], "parse": base_parse.clone()})).is_err());

    let mut bad_host = base_step.clone();
    bad_host["url"] = json!("https://127.0.0.1/?q={query}");
    assert!(validate(json!({"steps": [bad_host], "parse": base_parse.clone()})).is_err());

    let mut bad_header = base_step.clone();
    bad_header["headers"] = json!({"Cookie": "session=1"});
    assert!(validate(json!({"steps": [bad_header], "parse": base_parse.clone()})).is_err());

    let bad_regex = json!({
        "type": "extract", "input": "response", "pattern": "(", "save": "x"
    });
    assert!(
        validate(json!({"steps": [base_step.clone(), bad_regex], "parse": base_parse.clone()}))
            .is_err()
    );

    let bad_name = json!({"type": "unset", "var": "nom invalide"});
    assert!(
        validate(json!({"steps": [base_step.clone(), bad_name], "parse": base_parse.clone()}))
            .is_err()
    );

    let bad_if = json!({"type": "if", "missing": "x", "then": []});
    assert!(
        validate(json!({"steps": [base_step.clone(), bad_if], "parse": base_parse.clone()}))
            .is_err()
    );

    let bad_parse = json!({
        "steps": [base_step],
        "parse": {"format": "html", "items": "div[", "title": {"selector": "h2"}, "url": {"selector": "a"}}
    });
    assert!(validate(bad_parse).is_err());
}

fn test_site() -> SiteDefinition {
    SiteDefinition {
        id: "example".to_string(),
        label: "Example".to_string(),
        host: "example.com".to_string(),
        search_url: "https://example.com/search?q={query}".to_string(),
        driver: SiteDriver::Json(Box::new(json_driver())),
        relevance: RelevanceSpec::default(),
    }
}

fn flow_driver(value: Value) -> FlowDriver {
    serde_json::from_value(value).expect("structure du flux")
}

#[test]
fn un_flux_avec_trop_d_elements_est_borne() {
    let driver = flow_driver(json!({
        "steps": [
            {"type": "request", "url": "https://example.com/start", "save": "list"},
            {"type": "foreach", "input": "list", "bind": "item", "steps": [
                {"type": "set", "var": "last", "value": "{item}"}
            ]}
        ],
        "parse": {"format": "json", "source": "last", "list": "data", "title": "title",
                   "url": "https://example.com/{slug}"}
    }));
    let lines: Vec<String> = (0..70)
        .map(|index| format!("https://example.com/item{index}"))
        .collect();
    let mock = MockTransport::new().reply("https://example.com/start", 200, &lines.join("\n"));
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let error = search_flow_with(&driver, &test_site(), "test", &mock).unwrap_err();
    assert!(error.contains("coûteux"), "message inattendu : {error}");
}

#[test]
fn un_flux_avec_trop_d_etapes_est_borne() {
    let mut steps = Vec::new();
    for index in 0..5 {
        steps.push(json!({"type": "set", "var": format!("v{index}"), "value": "x"}));
    }
    let driver = flow_driver(json!({
        "steps": [
            {"type": "request", "url": "https://example.com/start", "save": "list"},
            {"type": "foreach", "input": "list", "bind": "item", "steps": steps}
        ],
        "parse": {"format": "json", "source": "list", "list": "data", "title": "title",
                   "url": "https://example.com/{slug}"}
    }));
    let lines: Vec<String> = (0..60)
        .map(|index| format!("https://example.com/item{index}"))
        .collect();
    let mock = MockTransport::new().reply("https://example.com/start", 200, &lines.join("\n"));
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let error = search_flow_with(&driver, &test_site(), "test", &mock).unwrap_err();
    assert!(error.contains("coûteux"), "message inattendu : {error}");
    assert_eq!(
        mock.calls.borrow().len(),
        1,
        "une seule requête avant la limite"
    );
}

#[test]
fn un_flux_avec_trop_de_requetes_est_borne() {
    let mut inner = Vec::new();
    for index in 0..8 {
        inner.push(
            json!({"type": "request", "url": format!("https://example.com/r{index}"),
                           "save": format!("r{index}"), "optional": true}),
        );
    }
    let driver = flow_driver(json!({
        "steps": [{"type": "repeat", "times": 8, "steps": inner}],
        "parse": {"format": "json", "source": "r0", "list": "data", "title": "title",
                   "url": "https://example.com/{slug}"}
    }));
    let mock = MockTransport::new();
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let error = search_flow_with(&driver, &test_site(), "test", &mock).unwrap_err();
    assert!(error.contains("coûteux"), "message inattendu : {error}");
    assert!(mock.calls.borrow().len() <= 32);
}

#[test]
fn un_flux_avec_une_reponse_vide_est_signale() {
    let driver = flow_driver(json!({
        "steps": [{"type": "request", "url": "https://example.com/api?q={query}", "save": "response"}],
        "parse": {"format": "json", "source": "response", "list": "data", "title": "title",
                   "url": "https://example.com/{slug}"}
    }));
    let mock = MockTransport::new().reply("https://example.com/api?q=test", 200, "");
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let error = search_flow_with(&driver, &test_site(), "test", &mock).unwrap_err();
    assert!(
        error.contains("réponse vide"),
        "message inattendu : {error}"
    );
}

#[test]
fn le_cache_du_flux_est_propre_a_chaque_extension() {
    let _flow_cache = lock_flow_cache();
    clear_flow_cache();
    let driver = flow_driver(json!({
        "steps": [
            {"type": "request", "url": "https://example.com/api?q={query}", "save": "response"},
            {"type": "extract", "input": "response", "pattern": "\"token\":\"([a-z0-9]+)\"",
             "group": 1, "save": "token"}
        ],
        "cache": ["token"],
        "parse": {"format": "json", "source": "response", "list": "data", "title": "title",
                   "url": "https://example.com/{slug}"}
    }));
    let mock = MockTransport::new().reply(
        "https://example.com/api?q=test",
        200,
        r#"{"data":[],"token":"abc123"}"#,
    );
    let site = test_site();
    search_flow_with_scope(&driver, &site, "test", "ext-a", &mock).unwrap();
    assert_eq!(
        peek_cache("ext-a", &site, "token").as_deref(),
        Some("abc123")
    );
    assert_eq!(peek_cache("ext-b", &site, "token"), None);
}

#[test]
fn un_ancien_driver_de_site_integre_est_refuse() {
    let old = json!({
        "schemaVersion": 1, "id": "x", "name": "X", "version": "1",
        "sites": [{
            "id": "astralgames", "label": "AstralGames", "host": "astralgames.net",
            "searchUrl": "https://astralgames.net/search?q={query}", "driver": "astralgames"
        }]
    });
    let error = parse_manifest(old.to_string().as_bytes()).unwrap_err();
    assert!(error.contains("illisible"), "message inattendu : {error}");
}
