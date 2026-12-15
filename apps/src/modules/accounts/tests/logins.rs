//! 아이디 · 비밀번호 / API 키 로그인: 사람 확인 → 계정 · 비밀 저장, 바꾸기, 묶음 지우기.

use std::sync::Arc;

use serde_json::json;
use tting_os_accounts::clients::MemoryClientCache;
use tting_os_accounts::flow::Env;
use tting_os_accounts::login::{self, LoginArgs, Saved};
use tting_os_accounts::providers::{self, API_KEY, APP_PASSWORD};
use tting_os_accounts::store;
use tting_os_base::AppResult;
use tting_os_config::Paths;
use tting_os_feed::LiveFeeds;
use tting_os_mail::fake::FakeMailbox;
use tting_os_mcp::fake::FakeHttp;
use tting_os_secrets::{MemoryStore, SecretKey, SecretStore};

const CONFIG: &str = "vaults:\n  work: {default: true}\naccounts: {}\n";

struct Rig {
    _tmp: tempfile::TempDir,
    paths: Paths,
    secrets: Arc<MemoryStore>,
}

impl Rig {
    fn new(cfg: &str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::at(tmp.path(), tmp.path());
        std::fs::write(paths.config_file(), cfg).unwrap();
        Self {
            _tmp: tmp,
            paths,
            secrets: Arc::new(MemoryStore::default()),
        }
    }

    fn env(&self, http: FakeHttp) -> Env {
        self.env_mail(http, Arc::new(FakeMailbox::new("")))
    }

    fn env_mail(&self, http: FakeHttp, mailbox: Arc<FakeMailbox>) -> Env {
        Env {
            cfg: tting_os_config::load(&self.paths).unwrap(),
            paths: self.paths.clone(),
            http: Arc::new(http),
            secrets: self.secrets.clone(),
            clients: Arc::new(MemoryClientCache::default()),
            mailbox,
            feeds: Arc::new(LiveFeeds::loopback()),
            redirect_uri: "http://127.0.0.1:7990/oauth/callback".into(),
            cimd_url: "http://127.0.0.1:9/oauth/client.json".into(),
            lang: "ko".into(),
        }
    }

    async fn secret(&self, key: &str) -> Option<String> {
        self.secrets
            .get(&SecretKey::parse(key).unwrap())
            .await
            .unwrap()
            .map(|s| s.expose().to_string())
    }
}

/// 제공자 · 붙는 길 · 값.
type Login = (&'static str, &'static str, LoginArgs);

fn args(provider: &'static str, setup: &'static str, secret: &str) -> Login {
    let a = LoginArgs {
        secret: secret.into(),
        ..Default::default()
    };
    (provider, setup, a)
}

async fn save(env: &Env, (provider, setup, a): Login) -> AppResult<Saved> {
    let p = providers::provider(provider)?;
    login::save(env, p, p.setup(Some(setup))?, a).await
}

fn github() -> FakeHttp {
    FakeHttp::default().route(
        "GET",
        "api.github.com/user",
        json!({"id": 42, "login": "jin", "name": "Jin", "email": "jin@example.com"}),
    )
}

#[tokio::test]
async fn api_key_saves_account_and_token() {
    let rig = Rig::new(CONFIG);
    let saved = save(&rig.env(github()), args("github", API_KEY, " key-1 "))
        .await
        .unwrap();
    assert_eq!(saved.accounts, vec!["work_github".to_string()]);
    assert_eq!(saved.identity.label, "jin");
    assert_eq!(saved.sources, vec!["github"]);
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let a = &cfg.accounts["work_github"];
    assert_eq!(a.source, "github");
    assert_eq!(store::extra(a, "method").as_deref(), Some("api_key"));
    assert_eq!(store::extra(a, "provider").as_deref(), Some("github"));
    assert_eq!(
        rig.secret("connections/github/token").await.as_deref(),
        Some("key-1")
    );
    let text = std::fs::read_to_string(rig.paths.config_file()).unwrap();
    assert!(!text.contains("key-1"), "비밀은 설정 파일에 없다");
    assert_eq!(cfg.people[0].github.as_deref(), Some("jin"));

    let again = save(&rig.env(github()), args("github", API_KEY, "key-2"))
        .await
        .unwrap();
    assert_eq!(
        again.accounts,
        vec!["work_github".to_string()],
        "같은 사람이면 같은 계정"
    );
    assert_eq!(
        rig.secret("connections/github/token").await.as_deref(),
        Some("key-2")
    );

    let mut change = args("github", API_KEY, "key-3");
    change.2.connection = Some(again.connection.clone());
    save(&rig.env(github()), change).await.unwrap();
    assert_eq!(
        rig.secret("connections/github/token").await.as_deref(),
        Some("key-3")
    );
}

#[tokio::test]
async fn rejected_key_is_not_saved() {
    let rig = Rig::new(CONFIG);
    let http = FakeHttp::default().route(
        "POST",
        "slack.com/api/auth.test",
        json!({"ok": false, "error": "invalid_auth"}),
    );
    let e = save(&rig.env(http), args("slack", API_KEY, "bad"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_rejected"));
    assert!(
        tting_os_config::load(&rig.paths)
            .unwrap()
            .accounts
            .is_empty()
    );
    assert!(rig.secret("connections/slack/token").await.is_none());
}

#[tokio::test]
async fn identities_per_service() {
    let rig = Rig::new(CONFIG);
    let http = FakeHttp::default()
        .route(
            "POST",
            "api.linear.app/graphql",
            json!({"data": {"viewer": {"id": "u1", "name": "Jin", "email": "jin@example.com"}, "organization": {"id": "o1", "name": "Acme"}}}),
        )
        .route(
            "GET",
            "api.notion.com/v1/users/me",
            json!({"id": "b1", "name": "bot", "bot": {"workspace_name": "Acme Wiki"}}),
        )
        .route(
            "POST",
            "slack.com/api/auth.test",
            json!({"ok": true, "team": "Acme", "team_id": "T1", "user": "jin", "user_id": "U1"}),
        );
    let env = rig.env(http);
    let l = save(&env, args("linear", API_KEY, "k")).await.unwrap();
    assert_eq!(
        (l.identity.id.as_str(), l.identity.label.as_str()),
        ("o1:u1", "Acme · jin@example.com")
    );
    let env = rig.env(FakeHttp::default().route(
        "GET",
        "api.notion.com/v1/users/me",
        json!({"id": "b1", "name": "bot", "bot": {"workspace_name": "Acme Wiki"}}),
    ));
    let n = save(&env, args("notion", API_KEY, "k")).await.unwrap();
    assert_eq!(n.identity.label, "Acme Wiki");
    let me = &tting_os_config::load(&rig.paths).unwrap().people[0];
    assert_eq!(
        (me.linear.as_deref(), me.notion.as_deref()),
        (Some("jin@example.com"), None),
        "API 키의 봇 id 는 명부에 쓰지 않는다"
    );
    let env = rig.env(FakeHttp::default().route(
        "POST",
        "slack.com/api/auth.test",
        json!({"ok": true, "team": "Acme", "team_id": "T1", "user": "jin", "user_id": "U1"}),
    ));
    let s = save(&env, args("slack", API_KEY, "k")).await.unwrap();
    assert_eq!(s.identity.id, "T1:U1");
}

#[tokio::test]
async fn unsupported_and_empty() {
    let rig = Rig::new(CONFIG);
    let e = save(&rig.env(github()), args("atlassian", API_KEY, "k"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_not_supported"));
    let e = save(&rig.env(github()), args("github", APP_PASSWORD, "k"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_not_supported"));
    let e = save(&rig.env(github()), args("github", API_KEY, "  "))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_secret_required"));
    let mut a = args("github", API_KEY, "k");
    a.2.server = Some("https://example.com".into());
    assert!(
        save(&rig.env(github()), a).await.is_err(),
        "고정 서버는 바꿀 수 없다"
    );
}

fn password(provider: &'static str, user: &str, secret: &str) -> Login {
    let mut l = args(provider, APP_PASSWORD, secret);
    l.2.username = Some(user.into());
    l
}

fn caldav_ok() -> FakeHttp {
    FakeHttp::default().route(
        "PROPFIND",
        "current-user-principal",
        json!({"__status": 207, "__body": "<d:multistatus xmlns:d=\"DAV:\"/>"}),
    )
}

#[tokio::test]
async fn caldav_password_logins() {
    let rig = Rig::new(CONFIG);
    let mut other = password("caldav", "kim", "pw");
    other.2.server = Some("https://dav.example.com/cal/".into());
    let saved = save(&rig.env(caldav_ok()), other).await.unwrap();
    assert_eq!(saved.accounts, vec!["work_caldav".to_string()]);
    assert_eq!(saved.identity.label, "kim · dav.example.com");
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let a = &cfg.accounts["work_caldav"];
    assert_eq!(
        store::extra(a, "server").as_deref(),
        Some("https://dav.example.com/cal")
    );
    assert_eq!(store::extra(a, "username").as_deref(), Some("kim"));
    assert_eq!(store::extra(a, "method").as_deref(), Some("app_password"));
    assert_eq!(
        cfg.connections["caldav"].name, "dav.example.com",
        "주소를 넣는 서버의 처음 이름은 호스트"
    );
    assert_eq!(
        rig.secret("connections/caldav/password").await.as_deref(),
        Some("pw")
    );

    let e = save(&rig.env(caldav_ok()), args("caldav", APP_PASSWORD, "pw"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_username_required"));
    let e = save(&rig.env(caldav_ok()), password("caldav", "kim", "pw"))
        .await
        .unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.login_server_invalid"),
        "다른 CalDAV 서버는 주소가 있어야 한다"
    );

    let denied = FakeHttp::default().route(
        "PROPFIND",
        "current-user-principal",
        json!({"__status": 401}),
    );
    let mut wrong = password("caldav", "kim", "wrong");
    wrong.2.server = Some("https://dav.example.com/cal/".into());
    let e = save(&rig.env(denied), wrong).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_rejected"));
    assert_eq!(
        rig.secret("connections/caldav/password").await.as_deref(),
        Some("pw"),
        "거절되면 그대로"
    );
}

#[tokio::test]
async fn naver_opens_mail_and_calendar_with_one_password() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("app-pw"));
    let saved = save(
        &rig.env_mail(caldav_ok(), mailbox.clone()),
        password("naver", "jin", "app-pw"),
    )
    .await
    .unwrap();
    assert_eq!(
        saved.accounts,
        vec!["work_imap", "work_smtp", "work_caldav"]
    );
    assert_eq!(saved.identity.label, "jin · imap.naver.com");
    assert_eq!(
        mailbox.logins.lock().unwrap().clone(),
        vec![("imap.naver.com".to_string(), "jin".to_string())]
    );
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let server = |n: &str| store::extra(&cfg.accounts[n], "server");
    assert_eq!(server("work_imap").as_deref(), Some("imap.naver.com:993"));
    assert_eq!(
        server("work_caldav").as_deref(),
        Some("https://caldav.calendar.naver.com")
    );
    assert_eq!(cfg.connections[&saved.connection].name, "네이버");
    assert_eq!(
        cfg.accounts_of(&saved.connection),
        ["work_caldav", "work_imap", "work_smtp"]
    );
    assert_eq!(
        rig.secret("connections/naver/password").await.as_deref(),
        Some("app-pw")
    );
    assert_eq!(
        rig.secrets.list("").await.unwrap().len(),
        1,
        "메일 · 캘린더가 비밀 하나를 같이 쓴다"
    );

    let mut fixed = password("naver", "jin", "app-pw");
    fixed.2.server = Some("https://evil.example.com".into());
    assert!(
        save(&rig.env_mail(caldav_ok(), mailbox.clone()), fixed)
            .await
            .is_err(),
        "네이버 주소는 고정"
    );
    let e = save(
        &rig.env_mail(caldav_ok(), mailbox.clone()),
        password("naver", "jin", "wrong"),
    )
    .await
    .unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.login_rejected"),
        "IMAP 을 켜지 않았거나 비밀번호가 틀리면 둘 다 저장하지 않는다"
    );

    let mut change = args("naver", APP_PASSWORD, "new-pw");
    change.2.connection = Some(saved.connection.clone());
    save(
        &rig.env_mail(caldav_ok(), Arc::new(FakeMailbox::new("new-pw"))),
        change,
    )
    .await
    .unwrap();
    assert_eq!(
        rig.secret("connections/naver/password").await.as_deref(),
        Some("new-pw")
    );
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    assert_eq!((cfg.connections.len(), cfg.accounts.len()), (1, 3));
}

#[tokio::test]
async fn imap_logins_for_gmail_and_any_server() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("pw"));
    let saved = save(
        &rig.env_mail(FakeHttp::default(), mailbox.clone()),
        password("google", "Me@Gmail.com", "pw"),
    )
    .await
    .unwrap();
    assert_eq!(saved.accounts, vec!["work_imap", "work_smtp"]);
    assert_eq!(saved.identity.email.as_deref(), Some("me@gmail.com"));

    let mut other = password("imap", "me@acme.com", "pw");
    other.2.server = Some("127.0.0.1:3143".into());
    let saved = save(&rig.env_mail(FakeHttp::default(), mailbox.clone()), other)
        .await
        .unwrap();
    assert_eq!(saved.accounts.len(), 1);
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    assert_eq!(
        store::extra(&cfg.accounts[&saved.accounts[0]], "server").as_deref(),
        Some("127.0.0.1:3143")
    );
    assert_eq!(
        mailbox
            .logins
            .lock()
            .unwrap()
            .iter()
            .map(|(h, _)| h.as_str())
            .collect::<Vec<_>>(),
        ["imap.gmail.com", "127.0.0.1"]
    );
    let mut sends = args("imap", APP_PASSWORD, "pw");
    sends.2.connection = Some(saved.connection.clone());
    sends.2.send_server = Some("127.0.0.1:3025".into());
    let again = save(&rig.env_mail(FakeHttp::default(), mailbox.clone()), sends)
        .await
        .unwrap();
    assert_eq!(
        again.accounts.len(),
        2,
        "보내는 서버를 나중에 넣으면 보내기 계정이 더해진다"
    );
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let server = |n: &str| store::extra(&cfg.accounts[n], "server");
    assert_eq!(
        server(&again.accounts[0]).as_deref(),
        Some("127.0.0.1:3143")
    );
    assert_eq!(
        server(&again.accounts[1]).as_deref(),
        Some("127.0.0.1:3025")
    );
    let mut bad = password("imap", "me@acme.com", "pw");
    bad.2.server = Some("mail.example.com/x".into());
    let e = save(&rig.env_mail(FakeHttp::default(), mailbox), bad)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_server_invalid"));
}

#[tokio::test]
async fn calendar_address_stays_in_the_secret_store() {
    const FEED: &str = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:팀 일정\r\nEND:VCALENDAR\r\n";
    let app = axum::Router::new().route(
        "/private-7f3a/basic.ics",
        axum::routing::get(|| async { FEED }),
    );
    let base = tting_os_testkit::serve(app).await;
    let url = format!("{base}/private-7f3a/basic.ics");
    let rig = Rig::new(CONFIG);
    let env = || rig.env(FakeHttp::default());
    let saved = save(&env(), args("ics", "secret_url", &url)).await.unwrap();
    assert_eq!(saved.identity.label, "127.0.0.1");
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let c = &cfg.connections[&saved.connection];
    assert_eq!(c.name, "팀 일정", "이름을 비우면 캘린더가 적은 이름");
    let key = format!("connections/{}/url", saved.connection);
    assert_eq!(rig.secret(&key).await.as_deref(), Some(url.as_str()));
    let raw = std::fs::read_to_string(rig.paths.config_file()).unwrap();
    assert!(!raw.contains("private-7f3a"), "{raw}");
    let again = save(&env(), args("google", "secret_url", &url)).await;
    assert!(again.is_ok(), "Google 카드에서도 같은 길로 붙는다");

    for (bad, key) in [
        (format!("{base}/private-gone"), "server.error.feed_gone"),
        ("private-7f3a".into(), "server.error.feed_address_invalid"),
        (
            "http://10.0.0.1/private-7f3a".into(),
            "server.error.feed_address_refused",
        ),
    ] {
        let e = save(&env(), args("ics", "secret_url", &bad))
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some(key));
        assert!(!format!("{e:?}").contains("private-"), "{e:?}");
    }
}
