//! 연결 시나리오 1~7 + "토큰은 키 저장소 밖 어디에도 없다". 가짜 인가 서버 · MCP 서버를 로컬 HTTP 로 띄운다.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_accounts::client::{AppServerTokens, Tokens};
use tting_task_manager_accounts::clients::{ClientCache, MemoryClientCache};
use tting_task_manager_accounts::flow::{
    CallbackQuery, Connected, Env, Flows, Outcome, Request, Target,
};
use tting_task_manager_accounts::gh;
use tting_task_manager_accounts::oauth::{TokenBundle, random_token};
use tting_task_manager_accounts::providers::{self, Method};
use tting_task_manager_accounts::refresher::{Deps, Refresher};
use tting_task_manager_accounts::slack;
use tting_task_manager_accounts::store::{self, Owner};
use tting_task_manager_base::AppResult;
use tting_task_manager_config::{Config, Paths};
use tting_task_manager_mcp::fake::FakeHttp;
use tting_task_manager_mcp::{Http, LiveHttp};
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};
use tting_task_manager_server_kit::ServerEvent;
use tting_task_manager_testkit::oauth::{FakeAuth, Shape, start};
use tting_task_manager_testkit::{serve, walk};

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
        cfg: tting_task_manager_config::load(&paths).unwrap(),
        paths,
        http: Arc::new(LiveHttp::default()),
        secrets: store.clone(),
        clients: clients.clone(),
        mailbox: Arc::new(tting_task_manager_mail::LiveMailbox),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        gh: None,
        redirect_uri: "http://127.0.0.1:7990/oauth/callback".into(),
        cimd_url: "http://127.0.0.1:9/oauth/client.json".into(),
        lang: "en".into(),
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

/// 카탈로그의 끝점 주소만 가짜 서버로 바꾼 대상.
fn at(p: &'static providers::Provider, urls: &[&str]) -> Target {
    let mut t = Target::builtin(p).unwrap();
    for (e, url) in t.endpoints.iter_mut().zip(urls) {
        e.mcp_url = Some(url.to_string());
    }
    t
}

async fn connect(r: &Rig, f: &FakeAuth) -> Connected {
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
    let f = start(Shape::default()).await;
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
    assert_eq!(done.accounts, ["mcp_127"]);
    assert_eq!(done.identity.label, "Acme · ada@acme.test");
    assert!(!done.renewed);

    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let c = &cfg.connections[&done.connection];
    assert_eq!(
        (c.provider.as_str(), c.method.as_deref()),
        ("custom", Some("dcr"))
    );
    assert_eq!(c.name, "127.0.0.1", "사용자 지정 MCP 의 처음 이름은 호스트");
    let text = std::fs::read_to_string(r.env.paths.config_file()).unwrap();
    assert_eq!(
        text.matches("identity:").count(),
        1,
        "연결의 값은 연결에만 적는다"
    );
    let b = store::load_bundle(r.store.as_ref(), &Owner::connection(&done.connection))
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
    assert_eq!(again.connection, done.connection);
    assert!(
        again.renewed,
        "같은 계정을 더하면 줄을 늘리지 않고 로그인만 새로 한다"
    );
    let b2 = store::load_bundle(r.store.as_ref(), &Owner::connection(&done.connection))
        .await
        .unwrap()
        .unwrap();
    assert_ne!(b2.access_token, b.access_token);
    assert_eq!(f.registrations.load(Ordering::SeqCst), 1);
    assert_eq!(
        tting_task_manager_config::load(&r.env.paths)
            .unwrap()
            .accounts
            .len(),
        1
    );
}

/// 시나리오 1: 401 에 WWW-Authenticate 가 없어도 well-known 을 직접 찾는다. 메타데이터가 아예 없으면 브라우저 로그인이 없는 서버다.
#[tokio::test]
async fn s1_no_challenge_then_no_oauth() {
    let f = start(Shape {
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

    let f = start(Shape {
        challenge: false,
        metadata: false,
        ..Default::default()
    })
    .await;
    assert_eq!(refused(&r, &f).await, UNSUPPORTED);
}

const UNSUPPORTED: &str = "server.error.browser_login_unsupported";

async fn refused(r: &Rig, f: &FakeAuth) -> String {
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let e = r.flows.begin(&r.env, t, Request::default()).await.err();
    e.unwrap().key().unwrap().to_string()
}

/// 시나리오 2: CIMD 를 받는 인가 서버면 등록 없이 client_id = 메타데이터 문서 URL.
#[tokio::test]
async fn s2_cimd_skips_registration() {
    let f = start(Shape {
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
    assert_eq!(
        doc["client_id"],
        tting_task_manager_accounts::flow::CIMD_URL
    );
    assert_eq!(doc["token_endpoint_auth_method"], "none");
    let default_redirect =
        tting_task_manager_accounts::flow::redirect_uri(tting_task_manager_base::ports::APP_PORT);
    assert!(
        doc["redirect_uris"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u == default_redirect.as_str()),
        "{default_redirect}"
    );
}

/// 실측(2026-12-14): 인가 서버가 CIMD 를 받아도 우리 문서가 없으면(404 · 연결 실패) DCR 로 간다.
#[tokio::test]
async fn s2_cimd_document_missing_falls_back_to_dcr() {
    let f = start(Shape {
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

async fn tting_sign_in(r: &Rig, f: &FakeAuth) -> Connected {
    let target = Target::tting(&format!("{}/mcp", f.base()));
    let (o, _) = r
        .flows
        .begin(&r.env, target, Request::default())
        .await
        .unwrap();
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
    let f = start(Shape {
        whoami: Some(r#"{"userId": "u-1", "workspaceId": "w-1"}"#),
        ..Default::default()
    })
    .await;
    let mut r = rig(CONFIG);
    let done = tting_sign_in(&r, &f).await;
    assert_eq!(done.accounts, ["tting"]);
    assert!(
        r.store
            .list("accounts/tting/")
            .await
            .unwrap()
            .iter()
            .any(|k| k.as_str() == "accounts/tting/oauth"),
        "tting 로그인은 연결로 묶지 않는다"
    );
    assert_eq!(done.identity.id, "w-1:u-1");
    assert_eq!(done.identity.label, "");

    f.set_shape(Shape {
        whoami: Some(
            r#"{"userId": "u-1", "workspaceId": "w-1", "email": "ada@acme.test", "workspaceName": "Acme"}"#,
        ),
        ..Default::default()
    });
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let again = tting_sign_in(&r, &f).await;
    assert_eq!(again.identity.label, "Acme · ada@acme.test");
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    assert_eq!(
        store::identity_of(cfg.accounts["tting"].extra.get("identity")),
        (Some("w-1:u-1".into()), Some("Acme · ada@acme.test".into()))
    );
}

fn device_fields(form: &HashMap<String, String>) -> Vec<&str> {
    form.keys()
        .map(String::as_str)
        .filter(|k| k.starts_with("device_") || *k == "app_version")
        .collect()
}

/// 만료된 것으로 바꿔 갱신하게 한다.
async fn refresh_now(r: &Rig, owner: &Owner) {
    let mut b = store::load_bundle(r.store.as_ref(), owner)
        .await
        .unwrap()
        .unwrap();
    b.expires_at = Some("2020-01-01T00:00:00Z".into());
    store::save_bundle(r.store.as_ref(), owner, &b)
        .await
        .unwrap();
    let none = |_: &Owner| {};
    let d = Deps {
        home: &r.env.paths.home,
        ..deps(&r.store, r.env.http.as_ref(), &none)
    };
    Refresher::default()
        .access_token(&d, owner, None)
        .await
        .unwrap();
}

/// 로그인과 갱신에 이 컴퓨터의 정보를 싣는다. 다른 제공자에는 싣지 않고, 기기 고유값 원본은 어디에도 없다.
#[tokio::test]
async fn only_tting_learns_which_computer_signed_in() {
    let f = start(Shape::default()).await;
    let r = rig(CONFIG);
    tting_sign_in(&r, &f).await;
    refresh_now(&r, &Owner::account("tting")).await;
    let forms = f.token_forms.lock().unwrap().clone();
    let kinds: Vec<&str> = forms.iter().map(|f| f["grant_type"].as_str()).collect();
    assert_eq!(kinds, ["authorization_code", "refresh_token"]);
    let unique = tting_task_manager_platform::device_id();
    for form in &forms {
        assert!(form["device_id"].len() >= 36, "{}", form["device_id"]);
        assert!(["MACOS", "WINDOWS", "LINUX"].contains(&form["device_platform"].as_str()));
        assert_eq!(form["app_version"], tting_task_manager_base::VERSION);
        assert!(form.values().all(|v| v.chars().count() <= 200));
        if let Some(u) = &unique {
            assert!(form.values().all(|v| !v.contains(u.as_str())));
        }
    }
    assert_eq!(forms[0]["device_id"], forms[1]["device_id"]);

    let other = start(Shape::default()).await;
    let done = connect(&r, &other).await;
    refresh_now(&r, &Owner::connection(&done.connection)).await;
    let forms = other.token_forms.lock().unwrap().clone();
    assert_eq!(forms.len(), 2);
    for form in &forms {
        assert_eq!(device_fields(form), Vec::<&str>::new());
    }
}

/// 공개 서버에서는 앱 등록(DCR)으로 넘어가지 않는다. DCR 로 해 둔 로그인은 갱신하지 않고 다시 로그인하게 한다.
#[tokio::test]
async fn tting_signs_in_with_the_client_document_only() {
    const DOC: &str = "https://task-manager.tting.test/oauth/client.json";
    const TOKEN: &str = "https://api.tting.test/oauth/token";
    for cimd in [true, false] {
        let http = Arc::new(
            FakeHttp::default()
                .route("GET", "oauth-protected-resource", json!({"resource": "https://mcp.tting.test/mcp", "authorization_servers": ["https://api.tting.test"]}))
                .route("GET", "oauth-authorization-server", json!({
                    "issuer": "https://api.tting.test",
                    "authorization_endpoint": "https://api.tting.test/oauth/authorize",
                    "token_endpoint": TOKEN,
                    "registration_endpoint": "https://api.tting.test/oauth/register",
                    "code_challenge_methods_supported": ["S256"],
                    "client_id_metadata_document_supported": cimd,
                }))
                .route("POST", "https://mcp.tting.test/mcp", json!({"__status": 401, "__body": ""}))
                .route("GET", DOC, json!({"client_id": DOC})),
        );
        let mut r = rig(CONFIG);
        r.env.http = http.clone();
        r.env.cimd_url = DOC.into();
        let target = Target::tting("https://mcp.tting.test/mcp");
        match r.flows.begin(&r.env, target, Request::default()).await {
            Ok((o, _)) => {
                assert!(cimd);
                assert_eq!(query(&browser_url(&o), "client_id").as_deref(), Some(DOC));
            }
            Err(e) => {
                assert!(!cimd, "{e}");
                assert_eq!(e.key(), Some("server.error.tting_unavailable"));
            }
        }
        let calls = http.calls.lock().unwrap().clone();
        assert!(!calls.iter().any(|c| c.contains("/register")), "{calls:?}");
    }

    let s = MemoryStore::default();
    let owner = Owner::account("tting");
    let old = TokenBundle {
        provider: "tting".into(),
        ..bundle("", TOKEN, "2020-01-01T00:00:00Z")
    };
    store::save_bundle(&s, &owner, &old).await.unwrap();
    let seen = Mutex::new(Vec::<String>::new());
    let on = |o: &Owner| seen.lock().unwrap().push(o.label.clone());
    let http = FakeHttp::default();
    let e = Refresher::default()
        .access_token(&deps(&s, &http, &on), &owner, None)
        .await
        .err()
        .unwrap();
    assert_eq!(e.key(), Some("server.error.account_needs_reauth"));
    assert!(http.calls.lock().unwrap().is_empty());
    assert_eq!(*seen.lock().unwrap(), ["tting"]);
}

/// 시나리오 3: DCR 응답의 client_secret 은 버린다 (다시 한 번 등록해 보고, 어디에도 저장하지 않는다).
#[tokio::test]
async fn s3_dcr_secret_is_discarded() {
    let f = start(Shape {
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
    assert_eq!(
        r.clients
            .dcr(&f.base(), &r.env.redirect_uri)
            .await
            .unwrap()
            .as_deref(),
        Some("dyn-2")
    );
    assert!(
        store::load_bundle(r.store.as_ref(), &Owner::connection(&done.connection))
            .await
            .unwrap()
            .is_some()
    );
}

/// 시나리오 4: state 재사용 · 모르는 state → 400, 토큰 교환 안 함. 콜백 경로를 앱 라우터로 친다.
#[tokio::test]
async fn s4_state_reuse_and_unknown_are_rejected() {
    let f = start(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let ctx = tting_task_manager_runtime::Ctx::for_test(
        paths.clone(),
        tting_task_manager_config::load(&paths).unwrap(),
        Default::default(),
    );
    let rpc = tting_task_manager_accounts::rpc(ctx.clone());
    let app = serve(tting_task_manager_accounts::router(ctx.clone())).await;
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
    assert_eq!(list["items"][0]["status"], "connected");
}

/// 앱 라우터로 띄운 콜백 주소.
struct Live {
    _tmp: tempfile::TempDir,
    ctx: Arc<tting_task_manager_runtime::Ctx>,
    app: String,
}

async fn live() -> Live {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), format!("language: ko\n{CONFIG}")).unwrap();
    let ctx = tting_task_manager_runtime::Ctx::for_test(
        paths.clone(),
        tting_task_manager_config::load(&paths).unwrap(),
        Default::default(),
    );
    let app = serve(tting_task_manager_accounts::router(ctx.clone())).await;
    Live {
        _tmp: tmp,
        ctx,
        app,
    }
}

impl Live {
    /// 로그인을 시작하고 그 `state` 를 돌려준다.
    async fn begin(&self, target: Target) -> String {
        let o = tting_task_manager_accounts::begin(&self.ctx, target, Request::default())
            .await
            .unwrap();
        query(&browser_url(&o), "state").unwrap()
    }

    /// 콜백을 부르고 상태와 브라우저에 보이는 페이지를 돌려준다.
    async fn hit(&self, query: &str) -> (u16, String) {
        let r = reqwest::get(format!("{}/oauth/callback?{query}", self.app))
            .await
            .unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    }
}

/// 지금까지 나간 앱 알림.
fn notices(bus: &mut tokio::sync::broadcast::Receiver<ServerEvent>) -> Vec<Value> {
    std::iter::from_fn(|| bus.try_recv().ok())
        .filter(|e| e.kind == "notice")
        .map(|e| e.data)
        .collect()
}

/// 진행 중인 로그인과 맞지 않는 콜백은 브라우저에만 답한다. 진행 중이던 로그인이 실패하면 앱에도 알린다.
#[tokio::test]
async fn only_a_pending_login_reaches_the_app_notices() {
    let f = start(Shape::default()).await;
    let l = live().await;
    let state = l
        .begin(Target::custom(&format!("{}/mcp", f.base())).unwrap())
        .await;
    let mut bus = l.ctx.events.subscribe();

    for q in ["code=x&state=nope", "code=x", "error=access_denied"] {
        let (status, page) = l.hit(q).await;
        assert_eq!(status, 400, "{q}");
        assert!(page.contains("만료됐거나 이미 쓰였습니다"), "{page}");
        assert!(!page.contains("설정 →"), "어느 로그인인지 모른다: {page}");
    }
    assert_eq!(notices(&mut bus), Vec::<Value>::new());

    let (status, _) = l.hit(&format!("state={state}&error=server_error")).await;
    assert_eq!(status, 400);
    let sent = notices(&mut bus);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["key"], "server.notice.account_connect_failed");

    // 끝난 로그인의 state 를 다시 불러도 조용하다
    assert_eq!(l.hit(&format!("state={state}&code=c")).await.0, 400);
    assert_eq!(notices(&mut bus), Vec::<Value>::new());
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);
}

/// 동의 화면에서 거절하면 오류 코드 대신 취소했다고 알리고, 로그인을 다시 시작할 화면을 맞게 가리킨다.
#[tokio::test]
async fn declined_consent_reads_as_a_cancel_and_points_to_the_right_screen() {
    let f = start(Shape::default()).await;
    let l = live().await;
    let mcp = format!("{}/mcp", f.base());
    let mut bus = l.ctx.events.subscribe();

    let cases = [
        (Target::tting(&mcp), "계정", "account"),
        (Target::custom(&mcp).unwrap(), "연결", "connections"),
    ];
    for (target, screen, tab) in cases {
        let state = l.begin(target).await;
        let (status, page) = l
            .hit(&format!(
                "state={state}&error=access_denied&error_description=The+user+denied+access"
            ))
            .await;
        assert_eq!(status, 400);
        assert!(page.contains("로그인을 취소했습니다."), "{page}");
        assert!(
            page.contains(&format!(
                "tting-task-manager 설정 → {screen}에서 다시 시도해 주세요."
            )),
            "{page}"
        );
        assert!(!page.contains("access_denied") && !page.contains("denied access"));
        let sent = notices(&mut bus);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["key"], "server.notice.account_connect_canceled");
        assert_eq!(sent[0]["level"], "info");
        assert_eq!(sent[0]["route"], json!({"screen": "settings", "tab": tab}));
    }
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);
}

/// 거절이 아닌 실패는 이유를 보인다. 서버가 설명 없이 코드만 주면 코드라고 밝혀 문장에 싣는다.
#[tokio::test]
async fn other_authorization_errors_keep_their_reason() {
    let f = start(Shape::default()).await;
    let l = live().await;
    let mcp = format!("{}/mcp", f.base());
    let mut bus = l.ctx.events.subscribe();

    let cases = [
        (
            "error=server_error",
            "로그인을 마치지 못했습니다. (오류 코드: server_error)",
        ),
        (
            "error=invalid_scope&error_description=Unknown+scope",
            "로그인이 거부됐습니다: Unknown scope",
        ),
    ];
    for (query, reason) in cases {
        let state = l.begin(Target::custom(&mcp).unwrap()).await;
        let (status, page) = l.hit(&format!("state={state}&{query}")).await;
        assert_eq!(status, 400);
        assert!(page.contains(reason), "{page}");
        let sent = notices(&mut bus);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["key"], "server.notice.account_connect_failed");
        assert_eq!(sent[0]["level"], "error");
        assert_eq!(sent[0]["vars"]["reason"], reason);
    }
}

/// 로그인 뒤 브라우저에 보이는 페이지: 스크립트 · 바깥 주소 없이 그리고, 바깥에서 온 글자는 글자로만 보인다.
#[tokio::test]
async fn callback_page_is_self_contained_and_escapes_what_it_shows() {
    let f = start(Shape {
        whoami: Some(
            r#"{"user": {"id": "u1", "email": "ada@acme.test\"><script>alert(1)</script>"}, "workspace": {"id": "w1", "name": "Acme & <b>Co</b>"}}"#,
        ),
        ..Default::default()
    })
    .await;
    let l = live().await;
    let mcp = format!("{}/mcp", f.base());

    let state = l.begin(Target::custom(&mcp).unwrap()).await;
    let (status, done) = l.hit(&format!("state={state}&code=c")).await;
    assert_eq!(status, 200);
    assert!(done.contains("<h1>연결했습니다</h1>"));
    assert!(
        done.contains("Acme &amp; &lt;b&gt;Co&lt;/b&gt; · ada@acme.test&quot;&gt;&lt;script&gt;")
    );
    assert!(done.contains("<main class=\"ok\">"));

    let state = l.begin(Target::custom(&mcp).unwrap()).await;
    let (status, failed) = l
        .hit(&format!(
            "state={state}&error=nope&error_description=%3Cimg%20src%3Dx%20onerror%3Dalert(1)%3E"
        ))
        .await;
    assert_eq!(status, 400);
    assert!(failed.contains("<h1>연결하지 못했습니다</h1>"));
    assert!(failed.contains("&lt;img src=x onerror=alert(1)&gt;"));
    assert!(failed.contains("<main class=\"failed\">"));

    for page in [&done, &failed] {
        for raw in ["<script", "<img src=x", "<b>", "http://", "https://"] {
            assert!(!page.contains(raw), "{raw}");
        }
        assert_eq!(page.matches("<img ").count(), 1, "앱 아이콘 하나");
        assert!(page.contains("<img src=\"data:image/png;base64,"));
        assert!(page.contains("@media(prefers-color-scheme:dark)"));
    }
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
    http: &'a dyn Http,
    seen: &'a (dyn Fn(&Owner) + Send + Sync),
) -> Deps<'a> {
    Deps {
        secrets: s,
        http,
        home: Path::new("/nowhere/.tting"),
        on_reauth: seen,
    }
}

/// 시나리오 5: 토큰의 resource 와 다른 MCP 주소로는 내주지 않는다.
#[tokio::test]
async fn s5_resource_mismatch_is_forbidden() {
    let s = MemoryStore::default();
    let b = bundle("https://mcp.example.com/mcp", "", "2099-01-01T00:00:00Z");
    store::save_bundle(&s, &Owner::account("w_x"), &b)
        .await
        .unwrap();
    let (http, refresher, none) = (LiveHttp::default(), Refresher::default(), |_: &Owner| {});
    let d = deps(&s, &http, &none);
    let e = refresher
        .access_token(&d, &Owner::account("w_x"), Some("https://evil.example/mcp"))
        .await
        .err()
        .unwrap();
    assert_eq!(e.code(), "forbidden");
    assert_eq!(e.key(), Some("server.error.account_resource_mismatch"));
    let ok = refresher
        .access_token(
            &d,
            &Owner::account("w_x"),
            Some("https://mcp.example.com/mcp/"),
        )
        .await
        .unwrap();
    assert_eq!(ok.access_token, b.access_token);
}

/// 시나리오 6: 갱신 중에 같은 계정 토큰을 또 달라고 하면 기다렸다가 새 토큰을 받는다 (갱신 한 번).
#[tokio::test]
async fn s6_concurrent_requests_refresh_once() {
    let f = start(Shape {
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
    store::save_bundle(s.as_ref(), &Owner::account("w_x"), &old)
        .await
        .unwrap();
    let refresher = Arc::new(Refresher::default());
    let http = Arc::new(LiveHttp::default());
    let run = || {
        let (s, r, h) = (s.clone(), refresher.clone(), http.clone());
        tokio::spawn(async move {
            let none = |_: &Owner| {};
            r.access_token(&deps(&s, h.as_ref(), &none), &Owner::account("w_x"), None)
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
    let f = start(Shape {
        refresh_error: Some("invalid_grant"),
        ..Default::default()
    })
    .await;
    let s = MemoryStore::default();
    let te = format!("{}/token", f.base());
    store::save_bundle(
        &s,
        &Owner::account("w_x"),
        &bundle("", &te, "2020-01-01T00:00:00Z"),
    )
    .await
    .unwrap();
    let seen = Mutex::new(Vec::<String>::new());
    let on = |o: &Owner| seen.lock().unwrap().push(o.label.clone());
    let (http, refresher) = (LiveHttp::default(), Refresher::default());
    let d = deps(&s, &http, &on);
    let e = refresher
        .access_token(&d, &Owner::account("w_x"), None)
        .await
        .err()
        .unwrap();
    assert_eq!(e.key(), Some("server.error.account_needs_reauth"));
    assert!(
        store::load_bundle(&s, &Owner::account("w_x"))
            .await
            .unwrap()
            .unwrap()
            .needs_reauth
    );
    assert_eq!(seen.lock().unwrap().clone(), vec!["w_x".to_string()]);
    assert!(
        refresher
            .access_token(&d, &Owner::account("w_x"), None)
            .await
            .is_err()
    );
    assert_eq!(
        f.refreshes.load(Ordering::SeqCst),
        1,
        "다시 인가 전에는 갱신하지 않는다"
    );

    f.set_shape(Shape {
        refresh_error: Some("server_error"),
        ..Default::default()
    });
    store::save_bundle(
        &s,
        &Owner::account("w_y"),
        &bundle("", &te, "2020-01-01T00:00:00Z"),
    )
    .await
    .unwrap();
    for _ in 0..3 {
        let e = refresher
            .access_token(&d, &Owner::account("w_y"), None)
            .await
            .err()
            .unwrap();
        assert_eq!(e.key(), Some("server.error.account_refresh_failed"));
    }
    assert_eq!(f.refreshes.load(Ordering::SeqCst), 2, "실패 뒤에는 백오프");
}

/// 앱 등록 문서의 주소가 바뀌어 옛 `client_id` 를 모르면 다시 로그인하게 하고, 지금 주소면 다시 시도한다.
#[tokio::test]
async fn an_unknown_client_asks_to_sign_in_again_unless_it_is_the_current_one() {
    let f = start(Shape {
        refresh_error: Some("invalid_client"),
        ..Default::default()
    })
    .await;
    let s = MemoryStore::default();
    let (http, refresher, none) = (LiveHttp::default(), Refresher::default(), |_: &Owner| {});
    let d = deps(&s, &http, &none);
    for (id, client, key) in [
        (
            "w_old",
            "https://old.tting.test/oauth/client.json",
            "server.error.account_needs_reauth",
        ),
        (
            "w_now",
            tting_task_manager_accounts::flow::CIMD_URL,
            "server.error.account_refresh_failed",
        ),
    ] {
        let mut b = bundle("", &format!("{}/token", f.base()), "2020-01-01T00:00:00Z");
        b.method = "cimd".into();
        b.client_id = client.into();
        let owner = Owner::account(id);
        store::save_bundle(&s, &owner, &b).await.unwrap();
        let e = refresher
            .access_token(&d, &owner, None)
            .await
            .err()
            .unwrap();
        assert_eq!(e.key(), Some(key), "{id}");
    }
}

/// 시나리오 7: 스스로 등록할 길이 없거나 등록을 거절하는서버는 앱 등록을 권하지 않고 안 된다고 말한다.
#[tokio::test]
async fn s7_servers_without_self_registration() {
    let r = rig(CONFIG);
    let none = start(Shape {
        dcr: false,
        ..Default::default()
    })
    .await;
    assert_eq!(refused(&r, &none).await, UNSUPPORTED);
    let closed = start(Shape {
        dcr_refused: true,
        ..Default::default()
    })
    .await;
    assert_eq!(refused(&r, &closed).await, UNSUPPORTED);
    let url = format!("{}/mcp", closed.base());
    let t = Target::custom(&url).unwrap();
    let e = r.flows.begin(&r.env, t, Request::default()).await.err();
    assert_eq!(
        e.unwrap().vars()["service"],
        json!(url),
        "넣은 주소로 말한다"
    );
    for id in ["microsoft", "google"] {
        let e = Target::builtin(providers::provider(id).unwrap()).unwrap_err();
        assert_eq!(e.key(), Some(UNSUPPORTED), "{id}");
    }
}

/// `gh` 흉내: 로그인하면 자기 설정 폴더에 토큰을 두고, `auth token` 이 그것을 낸다. 쓴 폴더는 `<파일>.homes` 에 적는다.
fn fake_gh(dir: &std::path::Path, token: &str, login: &str) -> std::path::PathBuf {
    let p = dir.join("gh");
    let text = format!(
        "#!/bin/sh\necho \"$GH_CONFIG_DIR\" >> \"$0.homes\"\nif [ \"$2\" = token ]; then cat \"$GH_CONFIG_DIR/t\"; exit; fi\nprintf '%s' '{token}' > \"$GH_CONFIG_DIR/t\"\n{login}\n"
    );
    std::fs::write(&p, text).unwrap();
    tting_task_manager_platform::set_executable(&p).unwrap();
    p
}

const GH_LOGIN: &str = "echo '! First copy your one-time code: WDJB-MJH7' >&2\necho 'Open this URL to continue in your web browser: https://github.com/login/device' >&2";

#[tokio::test]
async fn github_signs_in_through_gh() {
    if !tting_task_manager_platform::runs_shebang_scripts() {
        return;
    }
    let f = FakeAuth::new(Shape {
        dcr: false,
        ..Default::default()
    })
    .tool(
        "get_me",
        |_| json!({"login": "octo", "id": 7, "details": {"email": "octo@acme.test"}}),
    )
    .serve_with(axum::Router::new())
    .await;
    let token = format!("gh{}", random_token());
    f.accept(&token);
    let url = format!("{}/mcp", f.base());
    let t = at(providers::provider("github").unwrap(), &[&url]);
    let mut r = rig(CONFIG);
    let missing = r
        .flows
        .begin(&r.env, t.clone(), Request::default())
        .await
        .err()
        .unwrap();
    assert_eq!(missing.key(), Some("server.error.gh_missing"));

    let bin = fake_gh(&r.env.paths.home, &token, GH_LOGIN);
    r.env.gh = Some(bin.clone());
    let (o, wait) = r
        .flows
        .begin(&r.env, t.clone(), Request::default())
        .await
        .unwrap();
    match &o {
        Outcome::Device {
            user_code,
            verification_uri,
            ..
        } => assert_eq!(
            (user_code.as_str(), verification_uri.as_str()),
            ("WDJB-MJH7", "https://github.com/login/device")
        ),
        o => panic!("{o:?}"),
    }
    let done = gh::finish(&r.env, wait.unwrap()).await.unwrap();
    assert_eq!(done.accounts, ["work_github"]);
    assert_eq!(done.identity.label, "octo");
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    assert_eq!(cfg.connections["github"].method.as_deref(), Some("gh"));
    assert_eq!(cfg.people[0].github.as_deref(), Some("octo"));
    assert_eq!(
        store::extra(&cfg.accounts["work_github"], "mcp_url"),
        Some(url.clone())
    );
    let b = store::load_bundle(r.store.as_ref(), &Owner::connection("github"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((b.access_token == token, b.resource == url), (true, true));
    let text = std::fs::read_to_string(r.env.paths.config_file()).unwrap();
    assert!(!text.contains(&token), "토큰은 설정 파일에 없다");
    let homes = std::fs::read_to_string(bin.with_extension("homes")).unwrap();
    assert_eq!(homes.lines().count(), 2);
    for home in homes.lines() {
        assert!(!std::path::Path::new(home).exists(), "쓴 폴더는 지운다");
    }

    r.env.gh = Some(fake_gh(
        &r.env.paths.home,
        &token,
        &format!("{GH_LOGIN}\necho 'error: access_denied' >&2\nexit 1"),
    ));
    let (_, wait) = r
        .flows
        .begin(&r.env, t.clone(), Request::default())
        .await
        .unwrap();
    let e = gh::finish(&r.env, wait.unwrap()).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.gh_login_failed"));
    assert!(e.to_string().contains("access_denied"), "{e}");

    r.env.gh = Some(fake_gh(
        &r.env.paths.home,
        &token,
        "echo 'unknown flag: --insecure-storage' >&2\nexit 1",
    ));
    let e = r.flows.begin(&r.env, t, Request::default()).await.err();
    assert!(e.unwrap().to_string().contains("unknown flag"));
}

/// 앞선 버전에서 API 키로 만든 연결은 브라우저로 다시 로그인하면 이름과 계정이 그대로 이어진다.
#[tokio::test]
async fn browser_login_takes_over_an_api_key_connection() {
    let f = start(Shape::default()).await;
    let url = format!("{}/mcp", f.base());
    let mut r = rig(
        "vaults:\n  work: {default: true}\nconnections:\n  l1: {name: 업무, provider: linear, setup: api_key, method: api_key, identity: {id: \"w1:u1\", label: \"Acme · ada@acme.test\"}}\naccounts:\n  work_linear: {source: linear, connection: l1, vault: work, write: true}\n",
    );
    let key = SecretKey::parse("connections/l1/token").unwrap();
    r.store
        .set(&key, SecretString::new("old-key"))
        .await
        .unwrap();
    let t = at(providers::provider("linear").unwrap(), &[&url]);
    let again = begin_for(&r, &t, Some("l1")).await;
    assert!(
        query(&again, "scope").unwrap().contains("write"),
        "켜 둔 쓰기를 잃지 않는다"
    );
    let c = finish_code(&r, &begin_for(&r, &t, None).await)
        .await
        .unwrap();
    assert_eq!(
        (c.connection.as_str(), c.accounts),
        ("l1", vec!["work_linear".to_string()])
    );
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let saved = &r.env.cfg.connections["l1"];
    assert_eq!(
        (
            saved.name.as_str(),
            saved.setup.as_deref(),
            saved.method.as_deref()
        ),
        ("업무", Some("oauth"), Some("dcr"))
    );
    assert_eq!(
        store::extra(&r.env.cfg.accounts["work_linear"], "mcp_url"),
        Some(url)
    );
    assert!(r.store.get(&key).await.unwrap().is_none(), "옛 키는 지운다");
}

#[tokio::test]
async fn remove_revokes_and_clears_cache() {
    let f = start(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let store = Arc::new(MemoryStore::default());
    let ctx = tting_task_manager_runtime::Ctx::build(
        paths.clone(),
        tting_task_manager_config::load(&paths).unwrap(),
        store.clone(),
        Default::default(),
    );
    let mut r = rig_with(CONFIG, store);
    r.env.paths = paths.clone();
    r.env.cfg = ctx.config();
    let done = connect(&r, &f).await;
    ctx.reload_config().unwrap();
    let rt = store::load_bundle(ctx.secrets.as_ref(), &Owner::connection(&done.connection))
        .await
        .unwrap()
        .unwrap()
        .refresh_token
        .unwrap();
    let rpc = tting_task_manager_accounts::rpc(ctx.clone());
    let out = rpc
        .call("accounts.remove", json!({"connection": done.connection}))
        .await
        .unwrap();
    assert_eq!(out["revoked"], true);
    assert_eq!(f.revoked.lock().unwrap().clone(), vec![rt]);
    assert!(ctx.secrets.list("").await.unwrap().is_empty());
    assert!(ctx.config().accounts.is_empty());
    assert_eq!(
        rpc.call("accounts.remove", json!({"connection": "nobody"}))
            .await
            .unwrap_err()
            .key(),
        Some("server.error.account_not_found")
    );
}

#[tokio::test]
async fn catalog_offers_only_ways_that_work() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    let ctx =
        tting_task_manager_runtime::Ctx::for_test(paths, Config::default(), Default::default());
    let rpc = tting_task_manager_accounts::rpc(ctx.clone());
    let list = rpc.call("accounts.catalog", json!({})).await.unwrap();
    let items = list["items"].as_array().unwrap();
    let setups = |id: &str| {
        let p = items.iter().find(|p| p["id"] == id).unwrap();
        p["setups"].as_array().unwrap().clone()
    };
    assert!(setups("microsoft").is_empty());
    let auth = |id: &str| -> Vec<String> {
        let all = setups(id);
        all.iter()
            .map(|s| s["auth"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(auth("linear"), ["browser"]);
    assert_eq!(auth("slack"), ["own_app"]);
    assert_eq!(auth("figma"), ["personal_token"]);
    assert_eq!(setups("figma")[0]["task_source"], "figma");
    let slack = &setups("slack")[0];
    assert_eq!(slack["task_source"], "slack");
    assert_eq!(slack["new_app_url"], json!(slack::new_app_url()));
    assert_eq!(auth("github"), ["gh"]);
    assert_eq!(auth("google"), ["app_password", "secret_url"]);
    let naver = &setups("naver")[0];
    assert_eq!(naver["task_source"], "imap");
    assert_eq!(setups("notion")[0]["task_source"], "notion");
    assert_eq!(setups("naver")[1]["task_source"], json!(null), "캘린더");
    let domain = |id: &str, n: usize| setups(id)[n]["address_domain"].clone();
    assert_eq!(
        (domain("naver", 0), domain("naver", 1)),
        (json!("naver.com"), json!("naver.com"))
    );
    assert_eq!(
        domain("caldav", 0),
        json!(null),
        "주소를 아이디로 쓰는지 모른다"
    );
    assert_eq!(domain("google", 1), json!(null), "캘린더 주소만 넣는다");
    assert_eq!(
        (&naver["server"], &naver["send_server"]),
        (&json!("imap.naver.com:993"), &json!("smtp.naver.com:465"))
    );
    let last = |id: &str, n: usize| {
        let steps = setups(id)[n]["steps"].as_array().unwrap().clone();
        steps.last().unwrap()["text_key"].clone()
    };
    for n in [0, 1] {
        assert_eq!(
            last("naver", n),
            json!("settings.connections.step.naver_app_password")
        );
    }
    assert_eq!(
        last("google", 0),
        json!("settings.connections.step.app_password")
    );
    let again = rpc.call("accounts.catalog", json!({})).await.unwrap();
    assert_eq!(again, list, "목록은 몇 번을 물어도 같다");
    let e = rpc
        .call(
            "accounts.connect",
            json!({"provider": "microsoft", "setup": "oauth"}),
        )
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some(UNSUPPORTED));
    let typed = json!({"provider": "slack", "setup": "own_app", "client_id": "A0000000000"});
    let e = rpc.call("accounts.connect", typed).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.slack_client_id"));
}

/// Slack 흉내: 토큰 · 사람 확인 · 폐기. 갱신은 `refresh` 로 답한다.
fn fake_slack(refresh: Value) -> FakeHttp {
    let token = |t: &str| json!({"access_token": t, "refresh_token": format!("{t}-refresh"), "expires_in": 43_200, "scope": "search:read,chat:write"});
    FakeHttp::default()
        .route("POST", "authorization_code", json!({"ok": true, "authed_user": token("user-1")}))
        .route("POST", "refresh_token", refresh)
        .route("GET", "auth.test", json!({"ok": true, "user_id": "UME", "user": "ada", "team_id": "TACME", "team": "Acme"}))
        .route("GET", "users.info?user=UME", json!({"ok": true, "user": {"real_name": "Ada", "profile": {"email": "ada@acme.test"}}}))
        .route("GET", "auth.revoke", json!({"ok": true, "revoked": true}))
}

const SLACK_CLIENT: &str = "1234567890123.9876543210987";

async fn connect_slack(r: &Rig) -> (String, Connected) {
    let t = Target::slack(SLACK_CLIENT.into()).unwrap();
    let (o, _) = r.flows.begin(&r.env, t, Request::default()).await.unwrap();
    let url = browser_url(&o);
    let back = CallbackQuery {
        state: query(&url, "state"),
        code: Some("c0de".into()),
        ..Default::default()
    };
    (url, r.flows.finish(&r.env, back).await.unwrap())
}

/// Slack: 사용자가 만든 앱의 Client ID 와 PKCE 만으로 로그인한다. 권한은 `user_scope` 로 묻고 시크릿은 보내지 않는다.
#[tokio::test]
async fn slack_signs_in_through_the_users_own_app() {
    let http = Arc::new(fake_slack(json!({"ok": false})));
    let mut r = rig(CONFIG);
    r.env.http = http.clone();
    let (url, done) = connect_slack(&r).await;
    assert!(url.starts_with("https://slack.com/oauth/v2/authorize?"));
    assert_eq!(query(&url, "client_id").as_deref(), Some(SLACK_CLIENT));
    assert_eq!(
        query(&url, "code_challenge_method").as_deref(),
        Some("S256")
    );
    let asked = query(&url, "user_scope").unwrap();
    assert_eq!(asked, [slack::READ, slack::WRITE].concat().join(","));
    assert_eq!(
        (query(&url, "scope"), query(&url, "resource")),
        (None, None)
    );
    let sent = http.calls.lock().unwrap().join("\n");
    assert!(sent.contains("code_verifier") && !sent.contains("client_secret"));

    assert_eq!(done.identity.label, "Acme · ada@acme.test");
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let c = &cfg.connections[&done.connection];
    assert_eq!(
        (c.provider.as_str(), c.setup.as_deref()),
        ("slack", Some("own_app"))
    );
    let account = &cfg.accounts[&done.accounts[0]];
    assert_eq!(account.source, "slack");
    assert!(store::writable(account));
    let b = store::load_bundle(r.store.as_ref(), &Owner::connection(&done.connection))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (b.access_token.as_str(), b.client_id.as_str()),
        ("user-1", SLACK_CLIENT)
    );

    // 같은 사람이면 줄이 늘지 않는다
    r.env.cfg = cfg;
    let (_, again) = connect_slack(&r).await;
    assert_eq!((again.connection, again.renewed), (done.connection, true));

    assert!(tting_task_manager_accounts::flow::revoke(http.as_ref(), &b).await);
}

/// 12시간마다 갱신한다. 갱신 토큰을 Slack 이 거절하면 다시 로그인하라고 알린다.
#[tokio::test]
async fn slack_tokens_are_renewed_until_slack_refuses() {
    let renewed = json!({"ok": true, "access_token": "user-2", "refresh_token": "next", "expires_in": 43_200, "token_type": "user"});
    let refused = json!({"ok": false, "error": "invalid_refresh_token"});
    for (answer, ok) in [(renewed, true), (refused, false)] {
        let http = fake_slack(answer);
        let s = MemoryStore::default();
        let owner = Owner::account("w_slack");
        let old = TokenBundle {
            provider: "slack".into(),
            method: "my_app".into(),
            client_id: SLACK_CLIENT.into(),
            ..bundle(
                "",
                "https://slack.com/api/oauth.v2.access",
                "2020-01-01T00:00:00Z",
            )
        };
        store::save_bundle(&s, &owner, &old).await.unwrap();
        let on = |_: &Owner| {};
        let got = Refresher::default()
            .access_token(&deps(&s, &http, &on), &owner, None)
            .await;
        let kept = store::load_bundle(&s, &owner).await.unwrap().unwrap();
        if ok {
            assert_eq!(got.unwrap().access_token, "user-2");
            assert_eq!(kept.refresh_token.as_deref(), Some("next"));
        } else {
            assert_eq!(
                got.err().unwrap().key(),
                Some("server.error.account_needs_reauth")
            );
            assert!(kept.needs_reauth);
        }
    }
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

    let f = start(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
    let ctx = tting_task_manager_runtime::Ctx::for_test(
        paths.clone(),
        tting_task_manager_config::load(&paths).unwrap(),
        tting_task_manager_runtime::Stores {
            app: Some(db.store.clone()),
            memory: None,
        },
    );
    let mut events = ctx.events.subscribe();
    let rpc = tting_task_manager_accounts::rpc(ctx.clone());
    let internal = Arc::new(tting_task_manager_accounts::internal_rpc(ctx.clone()));
    let app = serve(tting_task_manager_accounts::router(ctx.clone()).merge(
        tting_task_manager_server_kit::internal_route(internal.clone()),
    ))
    .await;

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
    let mut b = store::load_bundle(ctx.secrets.as_ref(), &Owner::of(&ctx.config(), &account))
        .await
        .unwrap()
        .unwrap();
    b.expires_at = Some("2020-01-01T00:00:00Z".into());
    store::save_bundle(
        ctx.secrets.as_ref(),
        &Owner::of(&ctx.config(), &account),
        &b,
    )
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
    // CLI 처럼 키 저장소 없이 내부 RPC 로만 받는다
    let over_rpc = AppServerTokens::new(&app)
        .access_token(&account, None)
        .await
        .unwrap();
    assert_eq!(over_rpc, got["access_token"].as_str().unwrap());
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
    let rows: Vec<String> = db
        .read(|c| {
            tting_task_manager_db::all(
                c,
                "SELECT json_object('provider', provider, 'method', method, 'issuer', issuer, 'redirect_uri', redirect_uri, 'client_id', client_id) FROM oauth_clients",
                [],
                |r| r.get(0),
            )
        })
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "DCR 클라이언트 캐시");
    haystack.extend(rows);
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

#[tokio::test]
async fn sqlite_client_cache() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
    let c = tting_task_manager_accounts::clients::SqliteClientCache(db.store.clone());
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
}

async fn begin_for(r: &Rig, t: &Target, connection: Option<&str>) -> String {
    let req = Request {
        connection: connection.map(str::to_string),
        ..Default::default()
    };
    browser_url(&r.flows.begin(&r.env, t.clone(), req).await.unwrap().0)
}

async fn finish_code(r: &Rig, url: &str) -> AppResult<Connected> {
    let q = CallbackQuery {
        state: query(url, "state"),
        code: Some("c".into()),
        ..Default::default()
    };
    r.flows.finish(&r.env, q).await
}

/// 한 번 로그인하면 끝점마다 계정이 생기고 토큰은 하나다. 쓰기는 켠 계정의 스코프만 더 받는다.
#[tokio::test]
async fn one_consent_opens_sibling_accounts_with_one_token() {
    let f = start(Shape {
        scopes: &["read"],
        ..Default::default()
    })
    .await;
    let base = f.base();
    let mut t = at(
        providers::provider("linear").unwrap(),
        &[&format!("{base}/mcp")],
    );
    let mut sibling = at(
        providers::provider("trello").unwrap(),
        &[&format!("{base}/mcp2")],
    );
    t.endpoints.append(&mut sibling.endpoints);
    let mut r = rig(CONFIG);
    let url = begin_for(&r, &t, None).await;
    let scope = query(&url, "scope").unwrap();
    assert!(
        scope.starts_with("read ") && scope.contains("read:board:trello"),
        "한 서버의 scopes_supported 로 거르지 않는다: {scope}"
    );
    assert!(
        scope.contains(" write") && scope.contains("write:board:trello"),
        "쓰기도 처음부터 청한다: {scope}"
    );
    let c = finish_code(&r, &url).await.unwrap();
    assert_eq!(c.accounts, ["work_linear", "work_trello"]);
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let cfg = &r.env.cfg;
    assert_eq!(cfg.connections[&c.connection].name, "Linear");
    assert_eq!(
        store::extra(&cfg.accounts["work_trello"], "mcp_url"),
        Some(format!("{base}/mcp2"))
    );
    assert!(
        store::writable(&cfg.accounts["work_linear"])
            && store::writable(&cfg.accounts["work_trello"]),
        "쓰기 권한을 받은 계정은 쓰기가 켜진 채로 시작한다"
    );
    assert!(
        cfg.accounts.values().all(store::is_task),
        "Task MCP 도 켜진 채로 시작한다"
    );
    let keys = r.store.list("connections/").await.unwrap();
    assert_eq!(keys.len(), 1, "비밀은 연결에 하나: {keys:?}");

    let off = [tting_task_manager_config::EditOp::set(
        &["accounts", "work_linear", "write"],
        false,
    )];
    tting_task_manager_config::edit_config_file(&r.env.paths, None, &off).unwrap();
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let url = begin_for(&r, &t, Some(&c.connection)).await;
    assert!(query(&url, "scope").unwrap().contains("write:board:trello"));
    let again = finish_code(&r, &url).await.unwrap();
    assert_eq!(again.connection, c.connection);
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    assert_eq!(r.env.cfg.accounts.len(), 2);
    assert!(store::writable(&r.env.cfg.accounts["work_trello"]));
    assert!(
        !store::writable(&r.env.cfg.accounts["work_linear"]),
        "끈 계정은 다시 연결해도 끈 채로"
    );
}

/// 추가하는 창에서 체크를 푼 값은 브라우저 로그인을 마칠 때까지 남아 새 계정에 적용된다.
#[tokio::test]
async fn unchecked_starts_survive_the_browser_sign_in() {
    let f = start(Shape::default()).await;
    let mut r = rig(CONFIG);
    let t = at(
        providers::provider("linear").unwrap(),
        &[&format!("{}/mcp", f.base())],
    );
    let req: Request = serde_json::from_value(json!({"task": false, "write": false})).unwrap();
    let url = browser_url(&r.flows.begin(&r.env, t.clone(), req).await.unwrap().0);
    let c = finish_code(&r, &url).await.unwrap();
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let a = &r.env.cfg.accounts["work_linear"];
    assert!(!store::is_task(a) && !store::writable(a));

    let url = begin_for(&r, &t, Some(&c.connection)).await;
    finish_code(&r, &url).await.unwrap();
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let a = &cfg.accounts["work_linear"];
    assert!(
        !store::is_task(a) && !store::writable(a),
        "다시 연결해도 끈 채로"
    );
}

/// Notion MCP `notion-get-self` 응답 모양(claude.ai Notion 커넥터에서 본 것, 값은 가짜). 이미 있는 연결을 다시 인가해도 `me.notion` 을 채운다.
#[tokio::test]
async fn notion_reconnect_fills_my_notion_id() {
    let f = FakeAuth::new(Shape::default())
        .tool("notion-get-self", |_| {
            json!({"workspace": {"id": "w-1", "name": "Acme"}, "user": {"type": "person", "id": "n-me", "name": "Ada", "email": "ada@acme.test"}})
        })
        .serve_with(axum::Router::new())
        .await;
    let base = f.base();
    let t = at(
        providers::provider("notion").unwrap(),
        &[&format!("{base}/mcp")],
    );
    let r = rig(&format!(
        "people:\n  - {{handle: me, me: true, email: ada@acme.test}}\nvaults:\n  work: {{default: true}}\nconnections:\n  n1: {{name: 문서, provider: notion, setup: oauth, method: dcr, identity: {{id: \"w-1:n-me\", label: \"Acme · ada@acme.test\"}}}}\naccounts:\n  work_notion: {{source: notion, connection: n1, vault: work, mcp_url: \"{base}/mcp\"}}\n"
    ));
    let url = begin_for(&r, &t, None).await;
    let c = finish_code(&r, &url).await.unwrap();
    assert_eq!(
        (c.connection.as_str(), c.accounts),
        ("n1", vec!["work_notion".to_string()])
    );
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    assert_eq!(cfg.accounts.len(), 1);
    assert_eq!(cfg.connections["n1"].name, "문서", "이름은 그대로");
    assert_eq!(cfg.people[0].notion.as_deref(), Some("n-me"));
}

#[tokio::test]
async fn name_note_and_rename() {
    let f = start(Shape::default()).await;
    let mut r = rig(CONFIG);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let req = Request {
        name: Some(" 회사 도구 ".into()),
        note: Some("업무용".into()),
        ..Default::default()
    };
    let (o, _) = r.flows.begin(&r.env, t.clone(), req.clone()).await.unwrap();
    let c = finish_code(&r, &browser_url(&o)).await.unwrap();
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let saved = &r.env.cfg.connections[&c.connection];
    assert_eq!(
        (saved.name.as_str(), saved.note.as_deref()),
        ("회사 도구", Some("업무용"))
    );
    let taken = r.flows.begin(&r.env, t, req).await.err().unwrap();
    assert_eq!(taken.key(), Some("server.error.connection_name_taken"));

    let ctx = tting_task_manager_runtime::Ctx::build(
        r.env.paths.clone(),
        r.env.cfg.clone(),
        r.store.clone(),
        Default::default(),
    );
    let rpc = tting_task_manager_accounts::rpc(ctx.clone());
    let args = json!({"connection": c.connection, "name": "개인", "note": ""});
    rpc.call("accounts.rename", args).await.unwrap();
    let list = rpc.call("accounts.list", json!({})).await.unwrap();
    assert_eq!(list["items"][0]["name"], "개인");
    assert_eq!(list["items"][0]["note"], Value::Null);
    assert_eq!(
        list["items"][0]["key"],
        json!(c.connection),
        "키는 바뀌지 않는다"
    );
    assert_eq!(list["items"][0]["status"], "connected");
}

/// 「다시 연결」에서 이미 다른 연결에 있는 계정으로 로그인하면 두 줄이 되므로 저장하지 않는다.
#[tokio::test]
async fn reconnecting_as_an_account_of_another_connection_is_refused() {
    let f = start(Shape::default()).await;
    let r = rig(CONFIG);
    let first = connect(&r, &f).await;
    let url = format!("{}/mcp", f.base());
    let other = format!(
        "connections:\n  old: {{name: Old, provider: custom, setup: oauth, method: dcr, identity: {{id: other, label: Bob}}}}\naccounts:\n  mcp_old: {{source: '', connection: old, mcp_url: '{url}'}}\n"
    );
    let r = {
        let mut cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
        let more: Config = serde_yaml::from_str(&other).unwrap();
        cfg.connections.extend(more.connections);
        cfg.accounts.extend(more.accounts);
        std::fs::write(
            r.env.paths.config_file(),
            serde_yaml::to_string(&cfg).unwrap(),
        )
        .unwrap();
        let mut r = r;
        r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
        r
    };
    let t = Target::custom(&url).unwrap();
    let e = finish_code(&r, &begin_for(&r, &t, Some("old")).await)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.account_already_connected"));
    assert_eq!(e.vars()["name"], "127.0.0.1");
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    assert_eq!(cfg.connections.len(), 2);
    assert_eq!(
        cfg.connections["old"]
            .identity
            .as_ref()
            .and_then(|i| i.get("id"))
            .and_then(|v| v.as_str()),
        Some("other"),
        "누른 연결은 그대로"
    );
    assert_ne!(first.connection, "old");
}

const STATE_INVALID: Option<&str> = Some("server.error.oauth_state_invalid");

/// 브라우저에서 기다리는 로그인은 목록에 보이고, 다시 열면 처음 연 주소 그대로다. `state` 같은 값은 목록에 없다.
#[tokio::test]
async fn a_browser_login_is_listed_while_it_waits_and_reopens_the_same_address() {
    let f = start(Shape::default()).await;
    let r = rig(CONFIG);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    assert!(r.flows.waiting().is_empty());
    let url = begin_for(&r, &t, None).await;
    let waiting = r.flows.waiting();
    assert_eq!(waiting.len(), 1);
    let w = &waiting[0];
    assert_eq!((w.provider.as_str(), &w.connection), ("custom", &None));
    let at = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap();
    assert_eq!(
        at(&w.expires_at) - at(&w.started_at),
        chrono::Duration::minutes(15)
    );
    let shown = serde_json::to_value(w).unwrap();
    let mut fields: Vec<_> = shown.as_object().unwrap().keys().cloned().collect();
    fields.sort();
    assert_eq!(
        fields,
        ["connection", "expires_at", "id", "provider", "started_at"]
    );
    for secret in ["state", "code_challenge"] {
        let v = query(&url, secret).unwrap();
        assert!(!shown.to_string().contains(&v), "{secret}: {shown}");
    }

    assert_eq!(r.flows.url(&w.id).unwrap(), url);
    assert_eq!(
        r.flows.url(&w.id).unwrap(),
        url,
        "새 state 를 만들지 않는다"
    );
    assert_eq!(r.flows.waiting(), waiting);

    finish_code(&r, &url).await.unwrap();
    assert!(r.flows.waiting().is_empty(), "마치면 사라진다");
    assert_eq!(r.flows.url(&w.id).unwrap_err().key(), STATE_INVALID);
}

/// 취소하면 대기가 사라지고, 그 뒤 브라우저에서 마친 콜백은 모르는 로그인이라 토큰을 받으러 가지 않는다.
#[tokio::test]
async fn a_cancelled_login_is_gone_and_its_callback_is_refused() {
    let f = start(Shape::default()).await;
    let r = rig(CONFIG);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let url = begin_for(&r, &t, None).await;
    let id = r.flows.waiting()[0].id.clone();
    assert!(r.flows.cancel(&id));
    assert!(r.flows.waiting().is_empty());
    assert!(!r.flows.cancel(&id), "이미 지운 것은 지울 것이 없다");
    assert_eq!(r.flows.url(&id).unwrap_err().key(), STATE_INVALID);
    let e = finish_code(&r, &url).await.unwrap_err();
    assert_eq!(e.key(), STATE_INVALID);
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);
    let cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    assert!(cfg.connections.is_empty());
}

/// 대상 하나에 대기 하나: 같은 대상에서 다시 시작하면 앞의 것이 사라진다. 다른 서비스 · 다시 잇는 연결의 대기는 그대로다.
#[tokio::test]
async fn starting_again_for_the_same_target_replaces_the_login_that_was_waiting() {
    let f = start(Shape::default()).await;
    let r = rig(CONFIG);
    let mcp = format!("{}/mcp", f.base());
    let custom = Target::custom(&mcp).unwrap();
    let first = begin_for(&r, &custom, None).await;
    let first_id = r.flows.waiting()[0].id.clone();
    let tting = begin_for(&r, &Target::tting(&mcp), None).await;
    let second = begin_for(&r, &custom, None).await;
    assert_ne!(query(&first, "state"), query(&second, "state"));
    let waiting = r.flows.waiting();
    let providers: Vec<_> = waiting.iter().map(|w| w.provider.as_str()).collect();
    assert_eq!(providers, ["tting", "custom"], "먼저 시작한 것부터");
    assert!(waiting.iter().all(|w| w.id != first_id));
    assert_eq!(r.flows.url(&first_id).unwrap_err().key(), STATE_INVALID);
    let e = finish_code(&r, &first).await.unwrap_err();
    assert_eq!(e.key(), STATE_INVALID);
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);

    let done = finish_code(&r, &second).await.unwrap();
    finish_code(&r, &tting).await.unwrap();
    assert!(r.flows.waiting().is_empty());

    // 그 연결을 다시 잇는 로그인과 새 계정을 더하는 로그인은 서로 다른 대상이다
    let mut r = r;
    r.env.cfg = tting_task_manager_config::load(&r.env.paths).unwrap();
    let key = done.connection.as_str();
    let again = begin_for(&r, &custom, Some(key)).await;
    begin_for(&r, &custom, None).await;
    let waiting = r.flows.waiting();
    let connections: Vec<_> = waiting.iter().map(|w| w.connection.as_deref()).collect();
    assert_eq!(connections, [Some(key), None]);
    begin_for(&r, &custom, Some(key)).await;
    assert_eq!(r.flows.waiting().len(), 2);
    assert_eq!(
        finish_code(&r, &again).await.unwrap_err().key(),
        STATE_INVALID
    );
}

/// 15분(시험은 짧게 잡는다)이 지난 로그인은 기다리는 것으로 보이지 않고, 다시 열 수도 마칠 수도 없다.
#[tokio::test]
async fn a_login_left_past_its_time_is_no_longer_waiting() {
    let f = start(Shape::default()).await;
    let mut r = rig(CONFIG);
    r.flows = Flows::lasting(Duration::from_millis(500));
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let url = begin_for(&r, &t, None).await;
    let id = r.flows.waiting()[0].id.clone();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(r.flows.waiting().is_empty());
    assert_eq!(r.flows.url(&id).unwrap_err().key(), STATE_INVALID);
    let e = finish_code(&r, &url).await.unwrap_err();
    assert_eq!(e.key(), STATE_INVALID);
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);
}

/// 지금까지 나간 이벤트. `changed` 는 그 scope, 알림은 그 key.
fn sent(bus: &mut tokio::sync::broadcast::Receiver<ServerEvent>) -> Vec<String> {
    std::iter::from_fn(|| bus.try_recv().ok())
        .map(|e| match e.kind.as_str() {
            "changed" => format!("changed {}", e.data["scope"].as_str().unwrap_or_default()),
            _ => format!("{} {}", e.kind, e.data["key"].as_str().unwrap_or_default()),
        })
        .collect()
}

/// 이 주소로 시작한 로그인의 `accounts.list` 항목. 같은 프로세스의 다른 시험이 시작한 것도 목록에 있어 주소로 찾는다.
async fn waiting_at(rpc: &tting_task_manager_server_kit::Rpc, url: &str) -> Option<Value> {
    let list = rpc.call("accounts.list", json!({})).await.unwrap();
    for l in list["logins"].as_array().unwrap() {
        let got = rpc.call("accounts.login_url", json!({"id": l["id"]})).await;
        if got.is_ok_and(|v| v["url"] == url) {
            return Some(l.clone());
        }
    }
    None
}

/// 화면이 보는 길: 시작 · 취소 · 실패마다 `changed` 가 나가고 `accounts.list` 의 `logins` 가 바뀐다.
/// 취소한 뒤 브라우저에서 마쳐도 「만료됐거나 이미 쓰인 링크」 페이지만 보이고 앱 알림은 없다.
#[tokio::test]
async fn the_screen_sees_a_waiting_login_and_a_cancel_keeps_the_app_quiet() {
    let f = start(Shape::default()).await;
    let l = live().await;
    let rpc = tting_task_manager_accounts::rpc(l.ctx.clone());
    let mut bus = l.ctx.events.subscribe();
    let add = json!({"url": format!("{}/mcp", f.base())});

    let o = rpc.call("accounts.add_custom_mcp", add.clone()).await;
    let url = o.unwrap()["url"].as_str().unwrap().to_string();
    assert_eq!(sent(&mut bus), ["changed accounts"], "시작을 알린다");
    let login = waiting_at(&rpc, &url).await.unwrap();
    assert_eq!(login["provider"], "custom");
    assert_eq!(login["connection"], Value::Null);

    let id = json!({"id": login["id"]});
    let r = rpc.call("accounts.login_cancel", id.clone()).await;
    assert_eq!(r.unwrap(), json!({"canceled": true}));
    assert_eq!(sent(&mut bus), ["changed accounts"], "취소를 알린다");
    assert_eq!(waiting_at(&rpc, &url).await, None);
    let e = rpc.call("accounts.login_url", id.clone()).await;
    assert_eq!(e.unwrap_err().key(), STATE_INVALID);
    let r = rpc.call("accounts.login_cancel", id).await;
    assert_eq!(r.unwrap(), json!({"canceled": false}));
    sent(&mut bus);

    let state = query(&url, "state").unwrap();
    let (status, page) = l.hit(&format!("state={state}&code=c")).await;
    assert_eq!(status, 400);
    assert!(page.contains("만료됐거나 이미 쓰였습니다"), "{page}");
    assert_eq!(sent(&mut bus), Vec::<String>::new(), "앱에는 알리지 않는다");
    assert_eq!(f.code_exchanges.load(Ordering::SeqCst), 0);
    let list = rpc.call("accounts.list", json!({})).await.unwrap();
    assert_eq!(list["items"], json!([]));

    // 기다리던 로그인이 실패로 끝나도 화면이 다시 읽는다
    let o = rpc.call("accounts.add_custom_mcp", add).await;
    let url = o.unwrap()["url"].as_str().unwrap().to_string();
    assert!(waiting_at(&rpc, &url).await.is_some());
    sent(&mut bus);
    let state = query(&url, "state").unwrap();
    l.hit(&format!("state={state}&error=server_error")).await;
    assert_eq!(
        sent(&mut bus),
        [
            "changed accounts",
            "notice server.notice.account_connect_failed"
        ]
    );
    assert_eq!(waiting_at(&rpc, &url).await, None);
}

/// 이 시험이 도는 동안의 로그를 모은다.
fn capture_logs() -> (Arc<Mutex<Vec<u8>>>, tracing::subscriber::DefaultGuard) {
    let logs = Arc::new(Mutex::new(Vec::<u8>::new()));
    let sink = logs.clone();
    let sub = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || Writer(sink.clone()))
        .finish();
    (logs, tracing::subscriber::set_default(sub))
}

/// 모은 로그에서 `after` 번째 줄 뒤의 줄들.
fn lines_after(logs: &Arc<Mutex<Vec<u8>>>, after: usize) -> Vec<String> {
    let all = String::from_utf8_lossy(&logs.lock().unwrap()).to_string();
    all.lines().skip(after).map(str::to_string).collect()
}

fn count(logs: &Arc<Mutex<Vec<u8>>>) -> usize {
    lines_after(logs, 0).len()
}

/// Linear 처럼 `tools/list` 에서 뺀 도구도 부르면 답하는 서버는 그대로 연결된다 (#364).
/// 아는 도구가 정말 없으면 서비스 이름으로 이유를 알리고, 멈춘 자리를 로그에 남긴다.
#[tokio::test]
async fn an_identity_tool_that_is_no_longer_listed_is_still_asked() {
    let (logs, _g) = capture_logs();
    let linear = providers::provider("linear").unwrap();

    let f = start(Shape {
        whoami_unlisted: true,
        ..Default::default()
    })
    .await;
    let r = rig(CONFIG);
    let t = at(linear, &[&format!("{}/mcp", f.base())]);
    let url = begin_for(&r, &t, None).await;
    let c = finish_code(&r, &url).await.unwrap();
    assert_eq!(c.provider, "linear");
    assert_eq!(c.identity.id, "w1:u1");
    assert_eq!(c.identity.label, "Acme · ada@acme.test");

    let gone = start(Shape {
        whoami_gone: true,
        ..Default::default()
    })
    .await;
    let r = rig(CONFIG);
    let t = at(linear, &[&format!("{}/mcp", gone.base())]);
    let url = begin_for(&r, &t, None).await;
    let before = count(&logs);
    let e = finish_code(&r, &url).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.identity_unavailable"));
    assert_eq!(e.vars()["provider"], "Linear", "서비스 이름으로 알린다");
    let said = lines_after(&logs, before).join("\n");
    assert!(said.contains("login failed"), "{said}");
    assert!(said.contains("provider=linear"), "{said}");
    assert!(said.contains("step=identity"), "{said}");
    assert!(r.env.cfg.connections.is_empty());
}

/// 로그인이 시작되고 멈추는 길마다 서비스와 멈춘 자리가 로그에 남는다. `state` · 코드 · 토큰은 남지 않는다 (#364).
#[tokio::test]
async fn every_way_a_login_stops_is_logged_with_its_service_and_step() {
    let (logs, _g) = capture_logs();
    let f = start(Shape::default()).await;
    let r = rig(CONFIG);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();
    let said = |after: usize| lines_after(&logs, after).join("\n");

    // 시작
    let n = count(&logs);
    let url = begin_for(&r, &t, None).await;
    let state = query(&url, "state").unwrap();
    assert!(said(n).contains("login started"), "{}", said(n));
    assert!(said(n).contains("provider=custom"), "{}", said(n));
    assert!(said(n).contains("method=dcr"), "{}", said(n));

    // 동의 화면에서 거절
    let n = count(&logs);
    let q = CallbackQuery {
        state: Some(state.clone()),
        error: Some("access_denied".into()),
        ..Default::default()
    };
    r.flows.finish(&r.env, q).await.unwrap_err();
    assert!(
        said(n).contains("login canceled in the browser"),
        "{}",
        said(n)
    );
    assert!(said(n).contains("step=consent"), "{}", said(n));

    // 쓰인 state 로 다시 온 콜백
    let n = count(&logs);
    finish_code(&r, &url).await.unwrap_err();
    assert!(said(n).contains("matched no waiting login"), "{}", said(n));
    assert!(said(n).contains("has_state=true"), "{}", said(n));

    // 인가 서버가 돌려준 다른 오류
    let url = begin_for(&r, &t, None).await;
    let n = count(&logs);
    let q = CallbackQuery {
        state: query(&url, "state"),
        error: Some("server_error".into()),
        ..Default::default()
    };
    r.flows.finish(&r.env, q).await.unwrap_err();
    assert!(said(n).contains("login failed"), "{}", said(n));
    assert!(said(n).contains("step=consent"), "{}", said(n));

    // 앱에서 취소
    begin_for(&r, &t, None).await;
    let n = count(&logs);
    assert!(r.flows.cancel(&r.flows.waiting()[0].id));
    assert!(said(n).contains("login canceled in the app"), "{}", said(n));

    // 토큰 교환이 거절됨
    let refusing = start(Shape {
        token_error: Some("invalid_grant"),
        ..Default::default()
    })
    .await;
    let t2 = Target::custom(&format!("{}/mcp", refusing.base())).unwrap();
    let url = begin_for(&r, &t2, None).await;
    let n = count(&logs);
    let e = finish_code(&r, &url).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.oauth_token_failed"));
    assert_eq!(e.vars()["code"], "invalid_grant");
    assert!(said(n).contains("step=token"), "{}", said(n));
    assert!(said(n).contains("invalid_grant"), "{}", said(n));

    // 스스로 등록할 길이 없어 시작하지 못함
    let closed = start(Shape {
        dcr: false,
        ..Default::default()
    })
    .await;
    let n = count(&logs);
    refused(&r, &closed).await;
    assert!(said(n).contains("login failed"), "{}", said(n));
    assert!(said(n).contains("step=start"), "{}", said(n));

    // 브라우저에서 마치지 않고 시간이 지남
    let mut quick = rig(CONFIG);
    quick.flows = Flows::lasting(Duration::from_millis(300));
    begin_for(&quick, &t, None).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    let n = count(&logs);
    let lapsed = quick.flows.take_lapsed();
    assert_eq!(lapsed.len(), 1);
    assert_eq!(lapsed[0].provider, "custom");
    assert_eq!(lapsed[0].connection, None);
    assert!(said(n).contains("login expired"), "{}", said(n));
    assert!(quick.flows.take_lapsed().is_empty(), "한 번만 준다");
    assert!(quick.flows.waiting().is_empty());

    let all = said(0);
    assert!(!all.contains(&state), "state 는 남기지 않는다");
    for issued in f.tokens() {
        assert!(!all.contains(&issued), "토큰은 남기지 않는다");
    }
}

/// 이 주소로 로그인하다 실패한 것의 `accounts.list` 항목. 다른 시험의 것과 섞이지 않게 이유로 찾는다.
async fn failures_of(rpc: &tting_task_manager_server_kit::Rpc, reason: &str) -> Vec<Value> {
    let list = rpc.call("accounts.list", json!({})).await.unwrap();
    let all = list["failures"].as_array().unwrap().clone();
    all.into_iter()
        .filter(|f| f["reason"].as_str().unwrap_or_default().contains(reason))
        .collect()
}

/// 실패한 로그인은 `accounts.list` 의 `failures` 로 그 서비스 줄에 남고, 같은 대상에서 다시 시작하면 없어진다.
/// 거절(취소)은 실패로 남기지 않는다 (#364).
#[tokio::test]
async fn a_failed_login_stays_on_its_row_until_the_next_try() {
    let f = start(Shape::default()).await;
    let l = live().await;
    let rpc = tting_task_manager_accounts::rpc(l.ctx.clone());
    let add = json!({"url": format!("{}/mcp", f.base())});
    let begin = || async {
        let o = rpc.call("accounts.add_custom_mcp", add.clone()).await;
        query(o.unwrap()["url"].as_str().unwrap(), "state").unwrap()
    };

    // 인가 서버의 오류로 끝난 로그인
    let state = begin().await;
    let why = "row-364-failed";
    l.hit(&format!(
        "state={state}&error=server_error&error_description={why}"
    ))
    .await;
    let left = failures_of(&rpc, why).await;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["provider"], "custom");
    assert_eq!(left[0]["connection"], Value::Null);
    assert!(left[0]["at"].as_str().is_some_and(|a| a.ends_with('Z')));
    assert!(left[0].get("resource").is_none(), "주소는 싣지 않는다");

    // 같은 대상에서 다시 시작하면 지난 실패는 없다
    let state = begin().await;
    assert_eq!(failures_of(&rpc, why).await, Vec::<Value>::new());

    // 동의 화면에서 거절한 것은 실패로 남기지 않는다
    l.hit(&format!("state={state}&error=access_denied")).await;
    let list = rpc.call("accounts.list", json!({})).await.unwrap();
    let mine = list["failures"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["reason"].as_str().is_some_and(|r| r.contains("취소")));
    assert_eq!(mine.count(), 0);

    // 실패한 뒤 연결되면 없어진다
    let state = begin().await;
    l.hit(&format!(
        "state={state}&error=server_error&error_description={why}"
    ))
    .await;
    assert_eq!(failures_of(&rpc, why).await.len(), 1);
    let state = begin().await;
    let (status, _) = l.hit(&format!("state={state}&code=c")).await;
    assert_eq!(status, 200);
    assert_eq!(failures_of(&rpc, why).await, Vec::<Value>::new());

    // 시작하지 못한 것도 그 줄에 남는다
    let closed = start(Shape {
        dcr: false,
        ..Default::default()
    })
    .await;
    let url = format!("{}/mcp", closed.base());
    let e = rpc
        .call("accounts.add_custom_mcp", json!({"url": url}))
        .await;
    assert_eq!(e.unwrap_err().key(), Some(UNSUPPORTED));
    let host = url::Url::parse(&url).unwrap().port().unwrap().to_string();
    let left = failures_of(&rpc, &host).await;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["provider"], "custom");
}
