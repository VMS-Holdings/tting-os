//! 05 §8 시나리오 1~7 + "토큰은 키 저장소 밖 어디에도 없다". 가짜 인가 서버 · MCP 서버를 로컬 HTTP 로 띄운다.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_os_accounts::clients::{ClientCache, MemoryClientCache};
use tting_os_accounts::flow::{CallbackQuery, Env, Flows, Outcome, Request, Target, poll_device};
use tting_os_accounts::http::LiveHttp;
use tting_os_accounts::oauth::{TokenBundle, random_token};
use tting_os_accounts::providers::{self, Method};
use tting_os_accounts::refresher::{Deps, Refresher};
use tting_os_accounts::store;
use tting_os_config::{Config, Paths};
use tting_os_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};

#[derive(Clone, Copy)]
struct Shape {
    challenge: bool,
    metadata: bool,
    cimd: bool,
    cimd_doc: bool,
    tting_whoami: Option<&'static str>,
    dcr: bool,
    dcr_secret: bool,
    device: bool,
    refresh_error: Option<&'static str>,
    refresh_delay_ms: u64,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            challenge: true,
            metadata: true,
            cimd: false,
            cimd_doc: false,
            tting_whoami: None,
            dcr: true,
            dcr_secret: false,
            device: false,
            refresh_error: None,
            refresh_delay_ms: 0,
        }
    }
}

#[derive(Default)]
struct Fake {
    base: Mutex<String>,
    shape: Mutex<Option<Shape>>,
    issued: Mutex<Vec<String>>,
    code_exchanges: AtomicUsize,
    refreshes: AtomicUsize,
    registrations: AtomicUsize,
    cimd_gets: AtomicUsize,
    device_polls: AtomicUsize,
    token_forms: Mutex<Vec<HashMap<String, String>>>,
    revoked: Mutex<Vec<String>>,
}

impl Fake {
    fn shape(&self) -> Shape {
        self.shape.lock().unwrap().unwrap_or_default()
    }
    fn base(&self) -> String {
        self.base.lock().unwrap().clone()
    }
    fn issue(&self) -> Value {
        let (a, r) = (
            format!("at{}", random_token()),
            format!("rt{}", random_token()),
        );
        self.issued.lock().unwrap().extend([a.clone(), r.clone()]);
        json!({"access_token": a, "refresh_token": r, "expires_in": 3600, "token_type": "Bearer"})
    }
    fn tokens(&self) -> Vec<String> {
        self.issued.lock().unwrap().clone()
    }
}

type S = State<Arc<Fake>>;

async fn mcp(State(f): S, h: HeaderMap, Json(m): Json<Value>) -> Response {
    let bearer = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_string();
    if !f.tokens().contains(&bearer) {
        let mut r = StatusCode::UNAUTHORIZED.into_response();
        if f.shape().challenge {
            let v = format!(
                "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\"",
                f.base()
            );
            r.headers_mut()
                .insert("www-authenticate", v.parse().unwrap());
        }
        return r;
    }
    let id = m.get("id").cloned().unwrap_or(Value::Null);
    let result = match m["method"].as_str().unwrap_or_default() {
        "initialize" => json!({"protocolVersion": "2025-06-18", "capabilities": {}}),
        "tools/list" => json!({"tools": [{"name": "whoami"}, {"name": "search"}]}),
        "tools/call" => {
            let me = match f.shape().tting_whoami {
                Some(w) => serde_json::from_str(w).unwrap(),
                None => {
                    json!({"user": {"id": "u1", "email": "ada@acme.test", "name": "Ada"}, "workspace": {"id": "w1", "name": "Acme"}})
                }
            };
            json!({"content": [{"type": "text", "text": me.to_string()}]})
        }
        _ => return StatusCode::ACCEPTED.into_response(),
    };
    Json(json!({"jsonrpc": "2.0", "id": id, "result": result})).into_response()
}

async fn prm(State(f): S) -> Response {
    if !f.shape().metadata {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({"resource": format!("{}/mcp", f.base()), "authorization_servers": [f.base()], "scopes_supported": ["read", "write"]})).into_response()
}

async fn asm(State(f): S) -> Response {
    let s = f.shape();
    if !s.metadata {
        return StatusCode::NOT_FOUND.into_response();
    }
    let b = f.base();
    let mut m = json!({
        "issuer": b,
        "authorization_endpoint": format!("{b}/authorize"),
        "token_endpoint": format!("{b}/token"),
        "revocation_endpoint": format!("{b}/revoke"),
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": s.cimd,
    });
    if s.dcr {
        m["registration_endpoint"] = json!(format!("{b}/register"));
    }
    if s.device {
        m["device_authorization_endpoint"] = json!(format!("{b}/device"));
    }
    Json(m).into_response()
}

async fn cimd_doc(State(f): S) -> Response {
    f.cimd_gets.fetch_add(1, Ordering::SeqCst);
    if !f.shape().cimd_doc {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({"client_id": format!("{}/oauth/client.json", f.base()), "token_endpoint_auth_method": "none"})).into_response()
}

async fn register(State(f): S, Json(body): Json<Value>) -> Response {
    assert_eq!(body["token_endpoint_auth_method"], "none");
    let n = f.registrations.fetch_add(1, Ordering::SeqCst) + 1;
    let mut v = json!({"client_id": format!("dyn-{n}")});
    if f.shape().dcr_secret {
        v["client_secret"] = json!(format!("cs{}", random_token()));
    }
    (StatusCode::CREATED, Json(v)).into_response()
}

async fn token(State(f): S, Form(form): Form<HashMap<String, String>>) -> Response {
    f.token_forms.lock().unwrap().push(form.clone());
    let s = f.shape();
    match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            f.code_exchanges.fetch_add(1, Ordering::SeqCst);
            assert!(form.contains_key("code_verifier") && form.contains_key("resource"));
            Json(f.issue()).into_response()
        }
        Some("refresh_token") => {
            f.refreshes.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(s.refresh_delay_ms)).await;
            match s.refresh_error {
                Some(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e}))).into_response(),
                None => Json(f.issue()).into_response(),
            }
        }
        Some("urn:ietf:params:oauth:grant-type:device_code") => {
            if f.device_polls.fetch_add(1, Ordering::SeqCst) == 0 {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": "authorization_pending"})),
                )
                    .into_response()
            } else {
                Json(f.issue()).into_response()
            }
        }
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

async fn device(State(f): S) -> Json<Value> {
    Json(
        json!({"device_code": "dc-1", "user_code": "WDJB-MJHT", "verification_uri": format!("{}/activate", f.base()), "interval": 0, "expires_in": 60}),
    )
}

async fn revoke(State(f): S, Form(form): Form<HashMap<String, String>>) -> StatusCode {
    f.revoked.lock().unwrap().push(form["token"].clone());
    StatusCode::OK
}

async fn serve(router: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    format!("http://{addr}")
}

async fn fake(shape: Shape) -> Arc<Fake> {
    let f = Arc::new(Fake::default());
    *f.shape.lock().unwrap() = Some(shape);
    let r = Router::new()
        .route("/mcp", post(mcp))
        .route("/.well-known/oauth-protected-resource/mcp", get(prm))
        .route("/.well-known/oauth-protected-resource", get(prm))
        .route("/.well-known/oauth-authorization-server", get(asm))
        .route("/register", post(register))
        .route("/oauth/client.json", get(cimd_doc))
        .route("/token", post(token))
        .route("/device", post(device))
        .route("/revoke", post(revoke))
        .with_state(f.clone());
    *f.base.lock().unwrap() = serve(r).await;
    f
}

struct Rig {
    _tmp: tempfile::TempDir,
    env: Env,
    store: Arc<MemoryStore>,
    clients: Arc<MemoryClientCache>,
    flows: Flows,
}

fn rig(cfg_text: &str) -> Rig {
    rig_with(cfg_text, Arc::new(MemoryStore::default()))
}

fn rig_with(cfg_text: &str, store: Arc<MemoryStore>) -> Rig {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), cfg_text).unwrap();
    let clients = Arc::new(MemoryClientCache::default());
    let env = Env {
        cfg: tting_os_config::load(&paths).unwrap(),
        paths,
        http: Arc::new(LiveHttp::default()),
        secrets: store.clone(),
        clients: clients.clone(),
        redirect_uri: "http://127.0.0.1:7990/oauth/callback".into(),
        cimd_url: "http://127.0.0.1:9/oauth/client.json".into(),
    };
    Rig {
        _tmp: tmp,
        env,
        store,
        clients,
        flows: Flows::default(),
    }
}

const CONFIG: &str = "vaults:\n  work: {default: true}\naccounts: {}\n";

fn query(url: &str, key: &str) -> Option<String> {
    url::Url::parse(url)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.to_string())
}

fn browser_url(o: &Outcome) -> String {
    match o {
        Outcome::Browser { url, .. } => url.clone(),
        o => panic!("expected browser, got {o:?}"),
    }
}

async fn connect(r: &Rig, f: &Fake) -> tting_os_accounts::flow::Connected {
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let (o, _) = r.flows.begin(&r.env, t, Request::default()).await.unwrap();
    let url = browser_url(&o);
    r.flows
        .finish(
            &r.env,
            CallbackQuery {
                state: query(&url, "state"),
                code: Some("c0de".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn dcr_connect_saves_contract_only_and_reconnect_swaps_token() {
    let f = fake(Shape::default()).await;
    let r = rig(CONFIG);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let (o, _) = r.flows.begin(&r.env, t, Request::default()).await.unwrap();
    let url = browser_url(&o);
    assert_eq!(query(&url, "client_id").as_deref(), Some("dyn-1"));
    assert_eq!(
        query(&url, "code_challenge_method").as_deref(),
        Some("S256")
    );
    assert_eq!(
        query(&url, "redirect_uri").as_deref(),
        Some("http://127.0.0.1:7990/oauth/callback")
    );
    assert_eq!(query(&url, "resource"), Some(format!("{}/mcp", f.base())));
    let done = r
        .flows
        .finish(
            &r.env,
            CallbackQuery {
                state: query(&url, "state"),
                code: Some("c".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(done.account, "mcp_127");
    assert_eq!(done.identity.label, "Acme · ada@acme.test");

    let cfg = tting_os_config::load(&r.env.paths).unwrap();
    let a = &cfg.accounts[&done.account];
    let mut keys: Vec<&str> = a.extra.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, vec!["identity", "mcp_url", "method", "provider"]);
    let b = store::load_bundle(r.store.as_ref(), &done.account)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(b.method, "dcr");
    assert_eq!(b.client_id, "dyn-1");
    assert!(b.refresh_token.is_some());

    // 같은 사람을 다시 연결하면 계정은 그대로, 토큰만 바뀐다 · 등록은 캐시를 다시 쓴다
    let mut r = r;
    r.env.cfg = cfg;
    let again = connect(&r, &f).await;
    assert_eq!(again.account, done.account);
    let b2 = store::load_bundle(r.store.as_ref(), &done.account)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(b2.access_token, b.access_token);
    assert_eq!(f.registrations.load(Ordering::SeqCst), 1);
    assert_eq!(
        tting_os_config::load(&r.env.paths).unwrap().accounts.len(),
        1
    );
}

/// 시나리오 1: 401 에 WWW-Authenticate 가 없어도 well-known 을 직접 찾는다. 메타데이터가 아예 없으면 내 앱 · API 키 안내.
#[tokio::test]
async fn s1_no_challenge_then_no_oauth() {
    let f = fake(Shape {
        challenge: false,
        ..Default::default()
    })
    .await;
    let r = rig(CONFIG);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let (o, _) = r
        .flows
        .begin(&r.env, t.clone(), Request::default())
        .await
        .unwrap();
    browser_url(&o);

    let f = fake(Shape {
        challenge: false,
        metadata: false,
        ..Default::default()
    })
    .await;
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let (o, _) = r
        .flows
        .begin(&r.env, t.clone(), Request::default())
        .await
        .unwrap();
    match o {
        Outcome::Manual { options, .. } => assert_eq!(options, vec![Method::MyApp, Method::ApiKey]),
        o => panic!("{o:?}"),
    }
    let e = r
        .flows
        .begin(
            &r.env,
            t,
            Request {
                method: Some(Method::Dcr),
                ..Default::default()
            },
        )
        .await
        .err()
        .unwrap();
    assert_eq!(e.key(), Some("server.error.oauth_method_unavailable"));
}

/// 시나리오 2: CIMD 를 받는 인가 서버면 등록 없이 client_id = 메타데이터 문서 URL.
#[tokio::test]
async fn s2_cimd_skips_registration() {
    let f = fake(Shape {
        cimd: true,
        cimd_doc: true,
        ..Default::default()
    })
    .await;
    let mut r = rig(CONFIG);
    r.env.cimd_url = format!("{}/oauth/client.json", f.base());
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let (o, _) = r.flows.begin(&r.env, t, Request::default()).await.unwrap();
    let url = browser_url(&o);
    assert_eq!(query(&url, "client_id"), Some(r.env.cimd_url.clone()));
    assert_eq!(f.registrations.load(Ordering::SeqCst), 0);
    let doc: Value = serde_json::from_str(include_str!("../../../../oauth/client.json")).unwrap();
    assert_eq!(doc["client_id"], tting_os_accounts::flow::CIMD_URL);
    assert_eq!(doc["token_endpoint_auth_method"], "none");
}

/// 실측(2026-12-14): 인가 서버가 CIMD 를 받아도 우리 문서가 없으면(404 · 연결 실패) DCR 로 간다.
#[tokio::test]
async fn s2_cimd_document_missing_falls_back_to_dcr() {
    let f = fake(Shape {
        cimd: true,
        ..Default::default()
    })
    .await;
    let mut r = rig(CONFIG);
    r.env.cimd_url = format!("{}/oauth/client.json", f.base());
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    for _ in 0..2 {
        let (o, _) = r
            .flows
            .begin(&r.env, t.clone(), Request::default())
            .await
            .unwrap();
        assert!(matches!(
            o,
            Outcome::Browser {
                method: Method::Dcr,
                ..
            }
        ));
        assert_eq!(
            query(&browser_url(&o), "client_id").as_deref(),
            Some("dyn-1")
        );
    }
    assert_eq!(f.cimd_gets.load(Ordering::SeqCst), 1);
    let e = r
        .flows
        .begin(
            &r.env,
            t.clone(),
            Request {
                method: Some(Method::Cimd),
                ..Default::default()
            },
        )
        .await
        .err()
        .unwrap();
    assert_eq!(e.key(), Some("server.error.oauth_method_unavailable"));

    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    r.env.cimd_url = format!("http://{}/oauth/client.json", l.local_addr().unwrap());
    drop(l);
    let (o, _) = r.flows.begin(&r.env, t, Request::default()).await.unwrap();
    assert!(matches!(
        o,
        Outcome::Browser {
            method: Method::Dcr,
            ..
        }
    ));
}

async fn tting_sign_in(r: &Rig, f: &Fake) -> tting_os_accounts::flow::Connected {
    let target = Target {
        provider: providers::TTING.id.into(),
        mcp_url: format!("{}/mcp", f.base()),
        def: Some(&providers::TTING),
    };
    let req = Request {
        account: Some("tting".into()),
        ..Default::default()
    };
    let (o, _) = r.flows.begin(&r.env, target, req).await.unwrap();
    let url = browser_url(&o);
    r.flows
        .finish(
            &r.env,
            CallbackQuery {
                state: query(&url, "state"),
                code: Some("c".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
}

/// tting 로그인: 계정 표시는 서버 주소가 아니라 `whoami` 결과. 다시 로그인하면 표시도 바뀐다.
#[tokio::test]
async fn tting_identity_from_whoami() {
    let f = fake(Shape {
        tting_whoami: Some(r#"{"userId": "u-1", "workspaceId": "w-1"}"#),
        ..Default::default()
    })
    .await;
    let mut r = rig(CONFIG);
    let done = tting_sign_in(&r, &f).await;
    assert_eq!(done.account, "tting");
    assert_eq!(done.identity.id, "w-1:u-1");
    assert_eq!(done.identity.label, "");

    *f.shape.lock().unwrap() = Some(Shape {
        tting_whoami: Some(
            r#"{"userId": "u-1", "workspaceId": "w-1", "email": "ada@acme.test", "workspaceName": "Acme"}"#,
        ),
        ..Default::default()
    });
    r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
    let again = tting_sign_in(&r, &f).await;
    assert_eq!(again.identity.label, "Acme · ada@acme.test");
    let cfg = tting_os_config::load(&r.env.paths).unwrap();
    assert_eq!(
        store::identity_of(&cfg.accounts["tting"]),
        (Some("w-1:u-1".into()), Some("Acme · ada@acme.test".into()))
    );
}

/// 시나리오 3: DCR 응답의 client_secret 은 버린다 (다시 한 번 등록해 보고, 어디에도 저장하지 않는다).
#[tokio::test]
async fn s3_dcr_secret_is_discarded() {
    let f = fake(Shape {
        dcr_secret: true,
        ..Default::default()
    })
    .await;
    let r = rig(CONFIG);
    let done = connect(&r, &f).await;
    assert_eq!(f.registrations.load(Ordering::SeqCst), 2);
    let exchange = f.token_forms.lock().unwrap()[0].clone();
    assert!(!exchange.contains_key("client_secret"));
    assert_eq!(exchange["client_id"], "dyn-2");
    for k in r.store.list("").await.unwrap() {
        let v = r.store.get(&k).await.unwrap().unwrap();
        assert!(!v.expose().contains("client_secret"), "{k}");
    }
    assert!(r.store.list("oauth_clients/").await.unwrap().is_empty());
    assert_eq!(r.clients.client_ids(), vec!["dyn-2".to_string()]);
    assert!(
        store::load_bundle(r.store.as_ref(), &done.account)
            .await
            .unwrap()
            .is_some()
    );
}

/// 시나리오 4: state 재사용 · 모르는 state → 400, 토큰 교환 안 함. 콜백 경로를 앱 라우터로 친다.
#[tokio::test]
async fn s4_state_reuse_and_unknown_are_rejected() {
    let f = fake(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let ctx = tting_os_runtime::Ctx::for_test(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        None,
        None,
        None,
    );
    let rpc = tting_os_accounts::rpc(ctx.clone());
    let app = serve(tting_os_accounts::router(ctx.clone())).await;
    let o = rpc
        .call(
            "accounts.add_custom_mcp",
            json!({"url": format!("{}/mcp", f.base())}),
        )
        .await
        .unwrap();
    assert_eq!(o["kind"], "browser");
    let state = query(o["url"].as_str().unwrap(), "state").unwrap();
    let hit = |s: &str| {
        let url = format!("{app}/oauth/callback?state={s}&code=c");
        async move { reqwest::get(url).await.unwrap().status().as_u16() }
    };
    assert_eq!(hit("nope").await, 400);
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);
    assert_eq!(hit(&state).await, 200);
    assert_eq!(hit(&state).await, 400);
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 1);
    let list = rpc.call("accounts.list", json!({})).await.unwrap();
    assert_eq!(list["custom"]["accounts"][0]["status"], "connected");
}

fn bundle(resource: &str, token_endpoint: &str, expires_at: &str) -> TokenBundle {
    TokenBundle {
        access_token: format!("at{}", random_token()),
        refresh_token: Some(format!("rt{}", random_token())),
        expires_at: Some(expires_at.into()),
        token_endpoint: token_endpoint.into(),
        client_id: "dyn-1".into(),
        resource: resource.into(),
        method: "dcr".into(),
        provider: "custom".into(),
        ..Default::default()
    }
}

fn deps<'a>(
    s: &'a MemoryStore,
    http: &'a LiveHttp,
    seen: &'a (dyn Fn(&str) + Send + Sync),
) -> Deps<'a> {
    Deps {
        secrets: s,
        http,
        on_reauth: seen,
    }
}

/// 시나리오 5: 토큰의 resource 와 다른 MCP 주소로는 내주지 않는다.
#[tokio::test]
async fn s5_resource_mismatch_is_forbidden() {
    let s = MemoryStore::default();
    let b = bundle("https://mcp.example.com/mcp", "", "2099-01-01T00:00:00Z");
    store::save_bundle(&s, "w_x", &b).await.unwrap();
    let (http, refresher, none) = (LiveHttp::default(), Refresher::default(), |_: &str| {});
    let d = deps(&s, &http, &none);
    let e = refresher
        .access_token(&d, "w_x", Some("https://evil.example/mcp"))
        .await
        .err()
        .unwrap();
    assert_eq!(e.code(), "forbidden");
    assert_eq!(e.key(), Some("server.error.account_resource_mismatch"));
    let ok = refresher
        .access_token(&d, "w_x", Some("https://mcp.example.com/mcp/"))
        .await
        .unwrap();
    assert_eq!(ok.access_token, b.access_token);
}

/// 시나리오 6: 갱신 중에 같은 계정 토큰을 또 달라고 하면 기다렸다가 새 토큰을 받는다 (갱신 한 번).
#[tokio::test]
async fn s6_concurrent_requests_refresh_once() {
    let f = fake(Shape {
        refresh_delay_ms: 300,
        ..Default::default()
    })
    .await;
    let s = Arc::new(MemoryStore::default());
    let old = bundle(
        &format!("{}/mcp", f.base()),
        &format!("{}/token", f.base()),
        "2020-01-01T00:00:00Z",
    );
    store::save_bundle(s.as_ref(), "w_x", &old).await.unwrap();
    let refresher = Arc::new(Refresher::default());
    let http = Arc::new(LiveHttp::default());
    let run = || {
        let (s, r, h) = (s.clone(), refresher.clone(), http.clone());
        tokio::spawn(async move {
            let none = |_: &str| {};
            r.access_token(&deps(&s, &h, &none), "w_x", None)
                .await
                .unwrap()
                .access_token
        })
    };
    let (a, b) = (run(), run());
    let (a, b) = (a.await.unwrap(), b.await.unwrap());
    assert_eq!(a, b);
    assert_ne!(a, old.access_token);
    assert_eq!(f.refreshes.load(Ordering::SeqCst), 1);
    let form = f.token_forms.lock().unwrap()[0].clone();
    assert_eq!(form["resource"], format!("{}/mcp", f.base()));
}

#[tokio::test]
async fn invalid_grant_marks_needs_reauth_and_others_back_off() {
    let f = fake(Shape {
        refresh_error: Some("invalid_grant"),
        ..Default::default()
    })
    .await;
    let s = MemoryStore::default();
    let te = format!("{}/token", f.base());
    store::save_bundle(&s, "w_x", &bundle("", &te, "2020-01-01T00:00:00Z"))
        .await
        .unwrap();
    let seen = Mutex::new(Vec::<String>::new());
    let on = |a: &str| seen.lock().unwrap().push(a.to_string());
    let (http, refresher) = (LiveHttp::default(), Refresher::default());
    let d = Deps {
        secrets: &s,
        http: &http,
        on_reauth: &on,
    };
    let e = refresher.access_token(&d, "w_x", None).await.err().unwrap();
    assert_eq!(e.key(), Some("server.error.account_needs_reauth"));
    assert!(
        store::load_bundle(&s, "w_x")
            .await
            .unwrap()
            .unwrap()
            .needs_reauth
    );
    assert_eq!(seen.lock().unwrap().clone(), vec!["w_x".to_string()]);
    assert!(refresher.access_token(&d, "w_x", None).await.is_err());
    assert_eq!(
        f.refreshes.load(Ordering::SeqCst),
        1,
        "다시 인가 전에는 갱신하지 않는다"
    );

    *f.shape.lock().unwrap() = Some(Shape {
        refresh_error: Some("server_error"),
        ..Default::default()
    });
    store::save_bundle(&s, "w_y", &bundle("", &te, "2020-01-01T00:00:00Z"))
        .await
        .unwrap();
    for _ in 0..3 {
        let e = refresher.access_token(&d, "w_y", None).await.err().unwrap();
        assert_eq!(e.key(), Some("server.error.account_refresh_failed"));
    }
    assert_eq!(f.refreshes.load(Ordering::SeqCst), 2, "실패 뒤에는 백오프");
}

/// 시나리오 7: "tting 공용 연결 쓰지 않기" → Slack 은 바로 내 앱 등록으로. 내 앱을 넣으면 그 클라이언트로 인가한다.
#[tokio::test]
async fn s7_slack_goes_to_my_app() {
    let f = fake(Shape {
        dcr: false,
        ..Default::default()
    })
    .await;
    let mut r =
        rig("tting:\n  shared_oauth: false\nvaults:\n  work: {default: true}\naccounts: {}\n");
    assert!(!r.env.cfg.tting.shared_oauth);
    let slack = providers::provider("slack").unwrap();
    let t = Target {
        mcp_url: format!("{}/mcp", f.base()),
        ..Target::builtin(slack)
    };
    let (o, _) = r
        .flows
        .begin(&r.env, t.clone(), Request::default())
        .await
        .unwrap();
    match o {
        Outcome::Manual { provider, options } => {
            assert_eq!(provider, "slack");
            assert_eq!(options[0], Method::MyApp);
        }
        o => panic!("{o:?}"),
    }
    r.clients.set_my_app("slack", "my-slack-app").await.unwrap();
    let secret = format!("ms{}", random_token());
    r.store
        .set(
            &SecretKey::parse("oauth_clients/slack/secret").unwrap(),
            SecretString::new(secret.clone()),
        )
        .await
        .unwrap();
    r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
    let (o, _) = r.flows.begin(&r.env, t, Request::default()).await.unwrap();
    let url = browser_url(&o);
    assert_eq!(query(&url, "client_id").as_deref(), Some("my-slack-app"));
    assert!(!url.contains(&secret));
    r.flows
        .finish(
            &r.env,
            CallbackQuery {
                state: query(&url, "state"),
                code: Some("c".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(
        f.token_forms.lock().unwrap()[0]["client_secret"],
        secret,
        "내 앱 시크릿은 토큰 교환에만"
    );
}

#[tokio::test]
async fn device_flow_polls_until_granted() {
    let f = fake(Shape {
        device: true,
        dcr: false,
        ..Default::default()
    })
    .await;
    let r = rig(CONFIG);
    static GH: providers::Provider = providers::Provider {
        id: "github",
        name_key: "server.provider.github",
        mcp_url: "",
        source: Some("github"),
        preregistered_client_id: Some("public-device-client"),
        device_flow: None,
        tting_shared: false,
        read_scopes: &["repo"],
        write_scopes: &[],
        identity_tools: &[("whoami", "{}")],
        workspace_tool: None,
    };
    let t = Target {
        mcp_url: format!("{}/mcp", f.base()),
        ..Target::builtin(&GH)
    };
    let (o, wait) = r
        .flows
        .begin(
            &r.env,
            t,
            Request {
                method: Some(Method::Device),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    match &o {
        Outcome::Device { user_code, .. } => assert_eq!(user_code, "WDJB-MJHT"),
        o => panic!("{o:?}"),
    }
    let done = poll_device(&r.env, wait.unwrap()).await.unwrap();
    assert_eq!(f.device_polls.load(Ordering::SeqCst), 2);
    assert_eq!(done.account, "work_github");
}

#[tokio::test]
async fn remove_revokes_and_clears_cache() {
    let f = fake(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let store = Arc::new(MemoryStore::default());
    let ctx = tting_os_runtime::Ctx::build(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        store.clone(),
        None,
        None,
        None,
    );
    let mut r = rig_with(CONFIG, store);
    r.env.paths = paths.clone();
    r.env.cfg = ctx.config();
    let done = connect(&r, &f).await;
    ctx.reload_config().unwrap();
    let rt = store::load_bundle(ctx.secrets.as_ref(), &done.account)
        .await
        .unwrap()
        .unwrap()
        .refresh_token
        .unwrap();
    let rpc = tting_os_accounts::rpc(ctx.clone());
    let out = rpc
        .call("accounts.remove", json!({"account": done.account}))
        .await
        .unwrap();
    assert_eq!(out["revoked"], true);
    assert_eq!(f.revoked.lock().unwrap().clone(), vec![rt]);
    assert!(ctx.secrets.list("accounts/").await.unwrap().is_empty());
    assert!(ctx.config().accounts.is_empty());
    assert_eq!(
        rpc.call("accounts.remove", json!({"account": "nobody"}))
            .await
            .unwrap_err()
            .key(),
        Some("server.error.account_not_found")
    );
}

#[tokio::test]
async fn set_my_app_keeps_secret_in_keychain_only() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    let ctx = tting_os_runtime::Ctx::for_test(paths.clone(), Config::default(), None, None, None);
    let rpc = tting_os_accounts::rpc(ctx.clone());
    let secret = format!("ms{}", random_token());
    let out = rpc
        .call(
            "accounts.set_my_app",
            json!({"provider": "slack", "client_id": "123.456", "secret": secret}),
        )
        .await
        .unwrap();
    assert_eq!(
        out,
        json!({"provider": "slack", "client_id": "123.456", "secret_set": true})
    );
    let list = rpc
        .call("accounts.list", json!({}))
        .await
        .unwrap()
        .to_string();
    assert!(list.contains("123.456") && !list.contains(&secret));
    let e = rpc
        .call(
            "accounts.set_my_app",
            json!({"provider": "nope", "client_id": "x"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.unknown_provider"));
}

/// 토큰은 키 저장소 밖 어디에도 없다: 설정 파일 · 데이터 폴더 · 로그 · 이벤트 · RPC 응답 · (있으면) DB.
#[tokio::test]
async fn tokens_live_only_in_the_keychain() {
    let logs = Arc::new(Mutex::new(Vec::<u8>::new()));
    let sink = logs.clone();
    let sub = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || Writer(sink.clone()))
        .finish();
    let _g = tracing::subscriber::set_default(sub);

    let f = fake(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let app_db = tting_os_db::testing_db(tting_os_db::Db::App).await;
    let ctx = tting_os_runtime::Ctx::for_test(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        app_db.clone(),
        None,
        None,
    );
    let mut events = ctx.events.subscribe();
    let rpc = tting_os_accounts::rpc(ctx.clone());
    let internal = tting_os_accounts::internal_rpc(ctx.clone());
    let app = serve(tting_os_accounts::router(ctx.clone())).await;

    let o = rpc
        .call(
            "accounts.add_custom_mcp",
            json!({"url": format!("{}/mcp", f.base())}),
        )
        .await
        .unwrap();
    let state = query(o["url"].as_str().unwrap(), "state").unwrap();
    let page = reqwest::get(format!("{app}/oauth/callback?state={state}&code=c"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let account = ctx.config().accounts.keys().next().unwrap().clone();
    // 만료 직전으로 돌려 단일 갱신자가 한 번 갱신하게 한다
    let mut b = store::load_bundle(ctx.secrets.as_ref(), &account)
        .await
        .unwrap()
        .unwrap();
    b.expires_at = Some("2020-01-01T00:00:00Z".into());
    store::save_bundle(ctx.secrets.as_ref(), &account, &b)
        .await
        .unwrap();
    let got = internal
        .call("accounts.access_token", json!({"account": account}))
        .await
        .unwrap();
    assert!(
        f.tokens()
            .contains(&got["access_token"].as_str().unwrap().to_string())
    );
    assert_eq!(f.refreshes.load(Ordering::SeqCst), 1);
    let listed = rpc
        .call("accounts.list", json!({}))
        .await
        .unwrap()
        .to_string();
    let blocked = reqwest::Client::new()
        .post(format!("{app}/internal/call"))
        .header("origin", "http://127.0.0.1:5373")
        .json(&json!({"method": "accounts.access_token", "args": {"account": account}}))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(blocked, 403, "웹뷰 · 브라우저는 내부 RPC 를 못 부른다");

    let mut haystack = vec![
        page,
        listed,
        String::from_utf8_lossy(&logs.lock().unwrap()).to_string(),
    ];
    while let Ok(e) = events.try_recv() {
        haystack.push(serde_json::to_string(&e).unwrap());
    }
    for entry in walk(tmp.path()) {
        haystack.push(String::from_utf8_lossy(&std::fs::read(entry).unwrap()).to_string());
    }
    if let Some(pool) = app_db {
        let rows: Vec<(Value,)> =
            tting_os_db::sqlx::query_as("SELECT to_jsonb(o) FROM oauth_clients o")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(rows.len(), 1, "DCR 클라이언트 캐시");
        haystack.extend(rows.into_iter().map(|(v,)| v.to_string()));
    }
    let tokens = f.tokens();
    assert!(tokens.len() >= 4);
    for t in &tokens {
        for h in &haystack {
            assert!(!h.contains(t.as_str()), "token leaked outside the keychain");
        }
    }
    let in_keychain: Vec<String> = {
        let mut v = Vec::new();
        for k in ctx.secrets.list("").await.unwrap() {
            v.push(
                ctx.secrets
                    .get(&k)
                    .await
                    .unwrap()
                    .unwrap()
                    .expose()
                    .to_string(),
            );
        }
        v
    };
    assert!(
        in_keychain
            .iter()
            .any(|v| v.contains(got["access_token"].as_str().unwrap()))
    );
}

struct Writer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Writer {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

#[tokio::test]
async fn pg_client_cache() {
    let Some(pool) = tting_os_db::testing_db(tting_os_db::Db::App).await else {
        return;
    };
    let c = tting_os_accounts::clients::PgClientCache(pool);
    c.put_dcr(
        "linear",
        "https://as.example",
        "http://127.0.0.1:7990/oauth/callback",
        "dyn-1",
    )
    .await
    .unwrap();
    assert_eq!(
        c.dcr("https://as.example", "http://127.0.0.1:7990/oauth/callback")
            .await
            .unwrap()
            .as_deref(),
        Some("dyn-1")
    );
    c.put_dcr(
        "linear",
        "https://as.example",
        "http://127.0.0.1:8000/oauth/callback",
        "dyn-2",
    )
    .await
    .unwrap();
    assert!(
        c.dcr("https://as.example", "http://127.0.0.1:7990/oauth/callback")
            .await
            .unwrap()
            .is_none(),
        "포트가 바뀌면 옛 등록을 지운다"
    );
    c.delete_client("dyn-2").await.unwrap();
    assert!(
        c.dcr("https://as.example", "http://127.0.0.1:8000/oauth/callback")
            .await
            .unwrap()
            .is_none()
    );
    c.set_my_app("slack", "a").await.unwrap();
    c.set_my_app("slack", "b").await.unwrap();
    assert_eq!(c.my_app("slack").await.unwrap().as_deref(), Some("b"));
}

/// 이 크레이트가 쓰는 문구 키는 모두 en 카탈로그에 있다.
#[test]
fn every_key_exists() {
    let cat = tting_os_i18n::Catalog::embedded();
    let src = [
        include_str!("../src/lib.rs"),
        include_str!("../src/client.rs"),
        include_str!("../src/flow.rs"),
        include_str!("../src/mcp.rs"),
        include_str!("../src/oauth.rs"),
        include_str!("../src/providers.rs"),
        include_str!("../src/store.rs"),
    ]
    .join("\n");
    let re = regex_lite(&src);
    assert!(re.len() > 20);
    for k in re {
        assert!(cat.raw("en", &k).is_some(), "missing {k}");
    }
}

fn regex_lite(src: &str) -> Vec<String> {
    regex::Regex::new(r#""(server\.[a-z_]+\.[a-z_.]+)""#)
        .unwrap()
        .captures_iter(src)
        .map(|c| c[1].to_string())
        .collect()
}
