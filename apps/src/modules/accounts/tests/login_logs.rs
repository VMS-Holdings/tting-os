//! 로그인이 시작되고 멈추는 길마다 로그에 무엇이 남는지 (#364).
//! 스레드마다 다른 구독자를 두면 다른 스레드가 먼저 지난 로그 자리가 꺼진 채로 남는다.
//! 그래서 이 파일은 시험을 하나만 두고 프로세스 전체의 구독자로 모은다.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tting_task_manager_accounts::clients::MemoryClientCache;
use tting_task_manager_accounts::flow::{CallbackQuery, Env, Flows, Outcome, Request, Target};
use tting_task_manager_accounts::providers;
use tting_task_manager_config::Paths;
use tting_task_manager_mcp::LiveHttp;
use tting_task_manager_secrets::MemoryStore;
use tting_task_manager_testkit::oauth::{Shape, start};

const CONFIG: &str = "vaults:\n  work: {default: true}\naccounts: {}\n";

struct Rig {
    _tmp: tempfile::TempDir,
    env: Env,
    flows: Flows,
}

fn rig(ttl: Option<Duration>) -> Rig {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path(), tmp.path());
    std::fs::write(paths.config_file(), CONFIG).unwrap();
    let env = Env {
        cfg: tting_task_manager_config::load(&paths).unwrap(),
        paths,
        http: Arc::new(LiveHttp::default()),
        secrets: Arc::new(MemoryStore::default()),
        clients: Arc::new(MemoryClientCache::default()),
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
        flows: ttl.map_or_else(Flows::default, Flows::lasting),
    }
}

fn state_of(url: &str) -> String {
    let u = url::Url::parse(url).unwrap();
    let found = u.query_pairs().find(|(k, _)| k == "state");
    found.map(|(_, v)| v.to_string()).unwrap()
}

/// 로그인을 시작하고 그 `state` 를 돌려준다.
async fn begin(r: &Rig, t: &Target) -> String {
    let started = r.flows.begin(&r.env, t.clone(), Request::default()).await;
    match started.unwrap().0 {
        Outcome::Browser { url, .. } => state_of(&url),
        o => panic!("expected browser, got {o:?}"),
    }
}

fn back(state: &str, code: Option<&str>, error: Option<&str>) -> CallbackQuery {
    CallbackQuery {
        state: Some(state.to_string()),
        code: code.map(str::to_string),
        error: error.map(str::to_string),
        ..Default::default()
    }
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

/// 지금까지 모인 로그 줄 수와, 그 뒤에 더해진 줄들을 읽는 것.
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Logs {
    fn capture() -> Self {
        let logs = Arc::new(Mutex::new(Vec::<u8>::new()));
        let sink = logs.clone();
        let sub = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(move || Writer(sink.clone()))
            .finish();
        tracing::subscriber::set_global_default(sub).unwrap();
        Self(logs)
    }

    fn all(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).to_string()
    }

    fn mark(&self) -> usize {
        self.all().lines().count()
    }

    fn since(&self, mark: usize) -> String {
        let all = self.all();
        all.lines().skip(mark).collect::<Vec<_>>().join("\n")
    }
}

/// 한 줄에 `words` 가 모두 있는가.
fn says(text: &str, words: &[&str]) -> bool {
    text.lines().any(|l| words.iter().all(|w| l.contains(w)))
}

/// 로그인이 시작되고 멈추는 길마다 서비스와 멈춘 자리가 로그에 남는다. `state` · 코드 · 토큰은 남지 않는다.
#[tokio::test]
async fn every_way_a_login_stops_is_logged_with_its_service_and_step() {
    let logs = Logs::capture();
    let f = start(Shape::default()).await;
    let r = rig(None);
    let t = Target::custom(&format!("{}/mcp", f.base())).unwrap();

    // 시작
    let n = logs.mark();
    let state = begin(&r, &t).await;
    let said = logs.since(n);
    let started = ["login started", "provider=custom", "method=dcr"];
    assert!(says(&said, &started), "{said}");

    // 동의 화면에서 거절
    let n = logs.mark();
    let q = back(&state, None, Some("access_denied"));
    r.flows.finish(&r.env, q).await.unwrap_err();
    let said = logs.since(n);
    let canceled = [
        "login canceled in the browser",
        "provider=custom",
        "step=consent",
    ];
    assert!(says(&said, &canceled), "{said}");

    // 쓰인 state 로 다시 온 콜백
    let n = logs.mark();
    let q = back(&state, Some("c"), None);
    r.flows.finish(&r.env, q).await.unwrap_err();
    let said = logs.since(n);
    let unknown = [
        "matched no waiting login",
        "step=callback",
        "has_state=true",
    ];
    assert!(says(&said, &unknown), "{said}");

    // 인가 서버가 돌려준 다른 오류
    let again = begin(&r, &t).await;
    let n = logs.mark();
    let q = back(&again, None, Some("server_error"));
    r.flows.finish(&r.env, q).await.unwrap_err();
    let said = logs.since(n);
    let refused = ["login failed", "provider=custom", "step=consent"];
    assert!(says(&said, &refused), "{said}");

    // 앱에서 취소
    begin(&r, &t).await;
    let n = logs.mark();
    assert!(r.flows.cancel(&r.flows.waiting()[0].id));
    let said = logs.since(n);
    let cancel = ["login canceled in the app", "provider=custom"];
    assert!(says(&said, &cancel), "{said}");

    // 토큰 교환이 거절됨
    let refusing = start(Shape {
        token_error: Some("invalid_grant"),
        ..Default::default()
    })
    .await;
    let t2 = Target::custom(&format!("{}/mcp", refusing.base())).unwrap();
    let state2 = begin(&r, &t2).await;
    let n = logs.mark();
    let q = back(&state2, Some("c"), None);
    let e = r.flows.finish(&r.env, q).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.oauth_token_failed"));
    assert_eq!(e.vars()["code"], "invalid_grant");
    let said = logs.since(n);
    let token = ["login failed", "step=token", "invalid_grant"];
    assert!(says(&said, &token), "{said}");

    // 로그인한 사람을 확인하지 못함
    let nobody = start(Shape {
        whoami_gone: true,
        ..Default::default()
    })
    .await;
    let mut linear = Target::builtin(providers::provider("linear").unwrap()).unwrap();
    linear.endpoints[0].mcp_url = Some(format!("{}/mcp", nobody.base()));
    let state3 = begin(&r, &linear).await;
    let n = logs.mark();
    let q = back(&state3, Some("c"), None);
    let e = r.flows.finish(&r.env, q).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.identity_unavailable"));
    let said = logs.since(n);
    let identity = ["login failed", "provider=linear", "step=identity"];
    assert!(says(&said, &identity), "{said}");

    // 스스로 등록할 길이 없어 시작하지 못함
    let closed = start(Shape {
        dcr: false,
        ..Default::default()
    })
    .await;
    let t4 = Target::custom(&format!("{}/mcp", closed.base())).unwrap();
    let n = logs.mark();
    let refused = r.flows.begin(&r.env, t4, Request::default()).await;
    assert!(refused.is_err());
    let said = logs.since(n);
    let start_failed = ["login failed", "provider=custom", "step=start"];
    assert!(says(&said, &start_failed), "{said}");

    // 브라우저에서 마치지 않고 시간이 지남
    let quick = rig(Some(Duration::from_millis(300)));
    begin(&quick, &t).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    let n = logs.mark();
    let lapsed = quick.flows.take_lapsed();
    assert_eq!(lapsed.len(), 1);
    assert_eq!(lapsed[0].provider, "custom");
    assert_eq!(lapsed[0].connection, None);
    let said = logs.since(n);
    let expired = ["login expired", "provider=custom"];
    assert!(says(&said, &expired), "{said}");
    assert!(quick.flows.take_lapsed().is_empty(), "한 번만 준다");
    assert!(quick.flows.waiting().is_empty());

    let all = logs.all();
    for secret in [&state, &again, &state2, &state3] {
        assert!(!all.contains(secret.as_str()), "state 는 남기지 않는다");
    }
    let issued = [f.tokens(), refusing.tokens(), nobody.tokens()].concat();
    for token in issued {
        assert!(!all.contains(&token), "토큰은 남기지 않는다");
    }
}
