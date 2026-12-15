//! 연결 시나리오 1~7 + "토큰은 키 저장소 밖 어디에도 없다". 가짜 인가 서버 · MCP 서버를 로컬 HTTP 로 띄운다.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tting_os_accounts::client::{AppServerTokens, Tokens};
use tting_os_accounts::clients::{ClientCache, MemoryClientCache};
use tting_os_accounts::flow::{
    CallbackQuery, Connected, Env, Flows, Outcome, Request, Target, poll_device,
};
use tting_os_accounts::oauth::{TokenBundle, random_token};
use tting_os_accounts::providers::{self, Method};
use tting_os_accounts::refresher::{Deps, Refresher};
use tting_os_accounts::store::{self, Owner};
use tting_os_base::AppResult;
use tting_os_config::{Config, Paths};
use tting_os_mcp::LiveHttp;
use tting_os_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};
use tting_os_testkit::oauth::{FakeAuth, Shape, start};
use tting_os_testkit::{serve, walk};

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
        mailbox: Arc::new(tting_os_mail::LiveMailbox),
        feeds: Arc::new(tting_os_feed::LiveFeeds::loopback()),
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

    let cfg = tting_os_config::load(&r.env.paths).unwrap();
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
    let b2 = store::load_bundle(r.store.as_ref(), &Owner::connection(&done.connection))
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
    assert_eq!(doc["client_id"], tting_os_accounts::flow::CIMD_URL);
    assert_eq!(doc["token_endpoint_auth_method"], "none");
    let default_redirect = tting_os_accounts::flow::redirect_uri(tting_os_base::ports::APP_PORT);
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
    r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
    let again = tting_sign_in(&r, &f).await;
    assert_eq!(again.identity.label, "Acme · ada@acme.test");
    let cfg = tting_os_config::load(&r.env.paths).unwrap();
    assert_eq!(
        store::identity_of(cfg.accounts["tting"].extra.get("identity")),
        (Some("w-1:u-1".into()), Some("Acme · ada@acme.test".into()))
    );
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
    let ctx = tting_os_runtime::Ctx::for_test(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        Default::default(),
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
    assert_eq!(list["items"][0]["status"], "connected");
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
    store::save_bundle(&s, &Owner::account("w_x"), &b)
        .await
        .unwrap();
    let (http, refresher, none) = (LiveHttp::default(), Refresher::default(), |_: &str| {});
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
            let none = |_: &str| {};
            r.access_token(&deps(&s, &h, &none), &Owner::account("w_x"), None)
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
    let on = |a: &str| seen.lock().unwrap().push(a.to_string());
    let (http, refresher) = (LiveHttp::default(), Refresher::default());
    let d = Deps {
        secrets: &s,
        http: &http,
        on_reauth: &on,
    };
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

/// 시나리오 7: "tting 공용 연결 쓰지 않기" → Slack 은 바로 내 앱 등록으로. 내 앱을 넣으면 그 클라이언트로 인가한다.
#[tokio::test]
async fn s7_slack_goes_to_my_app() {
    let f = start(Shape {
        dcr: false,
        ..Default::default()
    })
    .await;
    let mut r =
        rig("tting:\n  shared_oauth: false\nvaults:\n  work: {default: true}\naccounts: {}\n");
    assert!(!r.env.cfg.tting.shared_oauth);
    let slack = providers::provider("slack").unwrap();
    let t = at(slack, &[&format!("{}/mcp", f.base())]);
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
    let f = start(Shape {
        device: true,
        dcr: false,
        ..Default::default()
    })
    .await;
    let r = rig(CONFIG);
    static GH: providers::OAuth = providers::OAuth {
        preregistered_client_id: Some("public-device-client"),
        whoami: providers::Whoami::Tools {
            tools: &[("whoami", "{}")],
            workspace: None,
        },
        ..providers::STANDARD
    };
    let mut t = at(
        providers::provider("github").unwrap(),
        &[&format!("{}/mcp", f.base())],
    );
    t.oauth = &GH;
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
    assert_eq!(done.accounts, ["work_github"]);
    assert_eq!(done.connection, "github");
}

#[tokio::test]
async fn remove_revokes_and_clears_cache() {
    let f = start(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let store = Arc::new(MemoryStore::default());
    let ctx = tting_os_runtime::Ctx::build(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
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
    let rpc = tting_os_accounts::rpc(ctx.clone());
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
async fn set_my_app_keeps_secret_in_keychain_only() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    let ctx = tting_os_runtime::Ctx::for_test(paths.clone(), Config::default(), Default::default());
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
        .call("accounts.catalog", json!({}))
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

    let f = start(Shape::default()).await;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let db = tting_os_testkit::sqlite(tting_os_db::DbFile::App).await;
    let ctx = tting_os_runtime::Ctx::for_test(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        tting_os_runtime::Stores {
            app: Some(db.store.clone()),
            memory: None,
        },
    );
    let mut events = ctx.events.subscribe();
    let rpc = tting_os_accounts::rpc(ctx.clone());
    let internal = Arc::new(tting_os_accounts::internal_rpc(ctx.clone()));
    let app = serve(
        tting_os_accounts::router(ctx.clone())
            .merge(tting_os_server_kit::internal_route(internal.clone())),
    )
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
    // memory-server 처럼 키 저장소 없이 내부 RPC 로만 받는다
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
            tting_os_db::all(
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
    let db = tting_os_testkit::sqlite(tting_os_db::DbFile::App).await;
    let c = tting_os_accounts::clients::SqliteClientCache(db.store.clone());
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

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

async fn userinfo_server(scopes: &'static [&'static str], who: Value) -> Arc<FakeAuth> {
    FakeAuth::new(Shape {
        dcr: false,
        resource: false,
        scopes,
        ..Default::default()
    })
    .serve_with(axum::Router::new().route(
        "/userinfo",
        axum::routing::get(move || async move { axum::Json(who) }),
    ))
    .await
}

/// Google: 한 번 동의하면 캘린더 · Gmail 계정이 같이 생기고 토큰은 하나다. 쓰기는 켠 계정의 스코프만 더 받는다.
#[tokio::test]
async fn one_consent_opens_sibling_accounts_with_one_token() {
    let f = userinfo_server(
        &["read"],
        json!({"sub": "g-1", "email": "Me@Example.com", "name": "Me"}),
    )
    .await;
    let base = f.base();
    let google = providers::provider("google").unwrap();
    let mut t = at(google, &[&format!("{base}/mcp"), &format!("{base}/mcp2")]);
    t.oauth = Box::leak(Box::new(providers::OAuth {
        whoami: providers::Whoami::UserInfo(leak(format!("{base}/userinfo"))),
        ..*t.oauth
    }));
    let mut r = rig(CONFIG);
    r.clients
        .set_my_app("google", "my-google-app")
        .await
        .unwrap();
    let url = begin_for(&r, &t, None).await;
    assert_eq!(query(&url, "client_id").as_deref(), Some("my-google-app"));
    assert_eq!(query(&url, "access_type").as_deref(), Some("offline"));
    assert_eq!(query(&url, "prompt").as_deref(), Some("consent"));
    assert_eq!(query(&url, "resource"), None);
    let scope = query(&url, "scope").unwrap();
    assert!(
        scope.contains("calendar.readonly") && scope.contains("gmail.readonly"),
        "한 서버의 scopes_supported 로 거르지 않는다: {scope}"
    );
    assert!(!scope.contains("calendar.events"), "쓰기는 켤 때만 청한다");
    let c = finish_code(&r, &url).await.unwrap();
    assert_eq!(c.accounts, ["work_gcal", "work_gmail"]);
    assert_eq!(c.identity.label, "me@example.com");
    r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
    let cfg = &r.env.cfg;
    assert_eq!(cfg.connections[&c.connection].name, "Google");
    assert_eq!(
        store::extra(&cfg.accounts["work_gmail"], "mcp_url"),
        Some(format!("{base}/mcp2"))
    );
    let keys = r.store.list("connections/").await.unwrap();
    assert_eq!(keys.len(), 1, "비밀은 연결에 하나: {keys:?}");

    let req = Request {
        connection: Some(c.connection.clone()),
        write: Some("work_gcal".into()),
        ..Default::default()
    };
    let (o, _) = r.flows.begin(&r.env, t.clone(), req).await.unwrap();
    let url = browser_url(&o);
    assert!(query(&url, "scope").unwrap().contains("calendar.events"));
    let again = finish_code(&r, &url).await.unwrap();
    assert_eq!(again.connection, c.connection);
    r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
    assert_eq!(r.env.cfg.accounts.len(), 2);
    assert!(store::writable(&r.env.cfg.accounts["work_gcal"]));
    assert!(
        !store::writable(&r.env.cfg.accounts["work_gmail"]),
        "켠 계정만"
    );
    let url = begin_for(&r, &t, Some(&c.connection)).await;
    assert!(
        query(&url, "scope").unwrap().contains("calendar.events"),
        "다시 연결해도 켜 둔 쓰기를 잃지 않는다"
    );
}

#[tokio::test]
async fn fixed_auth_server_without_mcp() {
    let f = userinfo_server(&["read"], json!({"sub": "ms-1", "email": "me@contoso.com"})).await;
    let base = f.base();
    let mut t = Target::builtin(providers::provider("microsoft").unwrap()).unwrap();
    t.oauth = Box::leak(Box::new(providers::OAuth {
        whoami: providers::Whoami::UserInfo(leak(format!("{base}/userinfo"))),
        server: Some(providers::FixedAuth {
            issuer: leak(base.clone()),
            authorization_endpoint: leak(format!("{base}/authorize")),
            token_endpoint: leak(format!("{base}/token")),
        }),
        ..*t.oauth
    }));
    let mut r = rig(CONFIG);
    r.clients
        .set_my_app("microsoft", "my-ms-app")
        .await
        .unwrap();
    for round in 0..2 {
        let url = begin_for(&r, &t, None).await;
        assert!(url.starts_with(&format!("{base}/authorize?")), "{url}");
        assert_eq!(query(&url, "resource"), None);
        assert_eq!(query(&url, "client_id").as_deref(), Some("my-ms-app"));
        let c = finish_code(&r, &url).await.unwrap();
        assert_eq!(
            c.accounts,
            ["work_outlook_calendar", "work_outlook"],
            "{round}: 같은 사람이면 같은 연결"
        );
        r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
        assert_eq!(r.env.cfg.accounts.len(), 2);
        assert_eq!(r.env.cfg.connections.len(), 1);
    }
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
    let cfg = tting_os_config::load(&r.env.paths).unwrap();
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
    r.env.cfg = tting_os_config::load(&r.env.paths).unwrap();
    let saved = &r.env.cfg.connections[&c.connection];
    assert_eq!(
        (saved.name.as_str(), saved.note.as_deref()),
        ("회사 도구", Some("업무용"))
    );
    let taken = r.flows.begin(&r.env, t, req).await.err().unwrap();
    assert_eq!(taken.key(), Some("server.error.connection_name_taken"));

    let ctx = tting_os_runtime::Ctx::build(
        r.env.paths.clone(),
        r.env.cfg.clone(),
        r.store.clone(),
        Default::default(),
    );
    let rpc = tting_os_accounts::rpc(ctx.clone());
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
