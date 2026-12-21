//! 아이디 · 비밀번호 / 캘린더 주소 로그인: 사람 확인 → 계정 · 비밀 저장, 바꾸기, 묶음 지우기.

use std::sync::Arc;

use base64::Engine;
use serde_json::json;
use tting_task_manager_accounts::clients::MemoryClientCache;
use tting_task_manager_accounts::flow::Env;
use tting_task_manager_accounts::login::{self, LoginArgs, Saved};
use tting_task_manager_accounts::providers::{
    self, API_KEY, APP_PASSWORD, CALENDAR, PERSONAL_TOKEN,
};
use tting_task_manager_accounts::refresher::{Deps, Refresher};
use tting_task_manager_accounts::store::{self, Owner};
use tting_task_manager_base::AppResult;
use tting_task_manager_config::Paths;
use tting_task_manager_feed::LiveFeeds;
use tting_task_manager_mail::fake::{FakeMailbox, FakeSmtp, SmtpMode};
use tting_task_manager_mcp::fake::FakeHttp;
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};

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
            cfg: tting_task_manager_config::load(&self.paths).unwrap(),
            paths: self.paths.clone(),
            http: Arc::new(http),
            secrets: self.secrets.clone(),
            clients: Arc::new(MemoryClientCache::default()),
            mailbox,
            feeds: Arc::new(LiveFeeds::loopback()),
            gh: None,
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

#[tokio::test]
async fn unsupported_and_empty() {
    let rig = Rig::new(CONFIG);
    let env = || rig.env(FakeHttp::default());
    for (provider, setup) in [
        ("linear", API_KEY),
        ("github", API_KEY),
        ("github", APP_PASSWORD),
    ] {
        let e = save(&env(), args(provider, setup, "k")).await.unwrap_err();
        assert_eq!(e.key(), Some("server.error.login_not_supported"));
    }
    let e = save(&env(), args("naver", APP_PASSWORD, "  "))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_secret_required"));
    let mut a = args("ics", "secret_url", "https://cal.example.com/a.ics");
    a.2.server = Some("https://example.com".into());
    let e = save(&env(), a).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_server_invalid"));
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
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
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
async fn naver_email_and_calendar_are_separate_and_take_many_accounts() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("app-pw"));
    for id in ["jin", "shop"] {
        save(
            &rig.env_mail(caldav_ok(), mailbox.clone()),
            password("naver", id, "app-pw"),
        )
        .await
        .unwrap();
    }
    let mut events = password("naver", "jin", "app-pw");
    events.1 = CALENDAR;
    let calendar = save(&rig.env_mail(caldav_ok(), mailbox.clone()), events)
        .await
        .unwrap();
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    let names: Vec<_> = cfg.connections.values().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["네이버 메일", "네이버 캘린더", "네이버 메일 shop"]);
    assert_eq!(calendar.sources, ["caldav"]);
    let sources = |key: &str| -> Vec<&str> {
        let names = cfg.accounts_of(key);
        names
            .iter()
            .map(|n| cfg.accounts[*n].source.as_str())
            .collect()
    };
    assert_eq!(sources("naver"), ["imap", "smtp"]);
    assert_eq!(sources("naver_shop"), ["imap", "smtp"]);
    assert_eq!(rig.secrets.list("").await.unwrap().len(), 3);

    let again = password("naver", "shop", "app-pw");
    save(&rig.env_mail(caldav_ok(), mailbox), again)
        .await
        .unwrap();
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    assert_eq!(cfg.connections.len(), 3, "같은 계정은 다시 만들지 않는다");
}

/// 메일과 캘린더를 한 로그인으로 열던 때의 연결.
#[tokio::test]
async fn naver_login_shared_with_a_calendar_keeps_both() {
    let rig = Rig::new(
        "vaults:\n  work: {default: true}\nconnections:\n  naver: {name: 네이버, provider: naver, setup: app_password, method: app_password, username: jin}\naccounts:\n  work_imap: {source: imap, connection: naver, vault: work, server: 'imap.naver.com:993'}\n  work_caldav: {source: caldav, connection: naver, vault: work, server: 'https://caldav.calendar.naver.com'}\n",
    );
    let mut change = args("naver", APP_PASSWORD, "new-pw");
    change.2.connection = Some("naver".into());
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
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    assert_eq!(
        cfg.accounts_of("naver"),
        ["work_caldav", "work_imap", "work_smtp"]
    );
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
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    assert_eq!(cfg.connections[&saved.connection].name, "Google Gmail");

    let mut other = password("imap", "me@acme.com", "pw");
    other.2.server = Some("127.0.0.1:3143".into());
    let saved = save(&rig.env_mail(FakeHttp::default(), mailbox.clone()), other)
        .await
        .unwrap();
    assert_eq!(saved.accounts.len(), 1);
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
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
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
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

/// iCloud 처럼 IMAP 이 주소 앞부분만 받아도 사용자는 주소 하나만 넣는다.
#[tokio::test]
async fn login_id_is_found_for_each_server() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("pw").only("jin"));
    let env = || rig.env_mail(FakeHttp::default(), mailbox.clone());
    let saved = save(&env(), password("icloud", "jin@icloud.com", "pw"))
        .await
        .unwrap();
    assert_eq!(saved.identity.email.as_deref(), Some("jin@icloud.com"));
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    assert_eq!(
        cfg.connections["icloud"].username.as_deref(),
        Some("jin@icloud.com")
    );
    let user = |n: &str| store::extra(&cfg.accounts[n], "username");
    assert_eq!(user("work_imap").as_deref(), Some("jin"));
    assert_eq!(user("work_smtp").as_deref(), Some("jin@icloud.com"));

    let e = save(&env(), password("icloud", "jin@icloud.com", "wrong"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_rejected"));

    let plain = Arc::new(FakeMailbox::new("new"));
    let mut change = args("icloud", APP_PASSWORD, "new");
    change.2.connection = Some("icloud".into());
    save(&rig.env_mail(FakeHttp::default(), plain), change)
        .await
        .unwrap();
    let raw = std::fs::read_to_string(rig.paths.config_file()).unwrap();
    assert_eq!(raw.matches("username:").count(), 1, "{raw}");
}

/// 보내는 서버가 다른 모양의 아이디를 받으면 그 계정에만 적어 둔다.
#[tokio::test]
async fn smtp_login_id_is_found_when_sending_is_turned_on() {
    let refused = base64::engine::general_purpose::STANDARD.encode("\0jin\0pw");
    let smtp = FakeSmtp::start(SmtpMode::Reject(Box::leak(refused.into_boxed_str()))).await;
    let rig = Rig::new(&format!(
        "vaults:\n  work: {{default: true}}\nconnections:\n  naver: {{name: 네이버, provider: naver, setup: app_password, method: app_password, username: jin}}\naccounts:\n  work_smtp: {{source: smtp, connection: naver, vault: work, server: \"{}\"}}\n",
        smtp.address()
    ));
    let key = SecretKey::parse("connections/naver/password").unwrap();
    rig.secrets
        .set(&key, SecretString::new("pw"))
        .await
        .unwrap();
    let ctx = tting_task_manager_runtime::Ctx::build(
        rig.paths.clone(),
        tting_task_manager_config::load(&rig.paths).unwrap(),
        rig.secrets.clone(),
        Default::default(),
    );
    let rpc = tting_task_manager_accounts::rpc(ctx.clone());
    let on = json!({"account": "work_smtp", "enabled": true});
    rpc.call("accounts.set_write", on).await.unwrap();
    let cfg = ctx.config();
    let a = &cfg.accounts["work_smtp"];
    assert!(store::writable(a));
    assert_eq!(
        store::extra(a, "username").as_deref(),
        Some("jin@naver.com")
    );
}

/// 알려진 서비스도 주소를 고칠 수 있다(지역 · 요금제마다 다른 서버). 비밀번호만 바꿀 때는 고친 주소가 남는다.
#[tokio::test]
async fn known_server_can_be_changed_and_is_kept() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("pw"));
    let mut moved = password("naver", "jin@naver.com", "pw");
    moved.2.server = Some("imap2.naver.com:993".into());
    let env = || rig.env_mail(caldav_ok(), mailbox.clone());
    let saved = save(&env(), moved).await.unwrap();
    let mut change = args("naver", APP_PASSWORD, "pw");
    change.2.connection = Some(saved.connection.clone());
    save(&env(), change).await.unwrap();
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    let server = |n: &str| store::extra(&cfg.accounts[n], "server");
    assert_eq!(server("work_imap").as_deref(), Some("imap2.naver.com:993"));
    assert_eq!(server("work_smtp").as_deref(), Some("smtp.naver.com:465"));
}

/// 보내기 · 캘린더 쓰기도 연결하자마자 켜 둔다. 사용자가 끈 계정은 다시 로그인해도 끈 채로 둔다.
#[tokio::test]
async fn password_logins_start_with_writing_on() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("pw"));
    let env = || rig.env_mail(caldav_ok(), mailbox.clone());
    let mail = save(&env(), password("google", "me@gmail.com", "pw"))
        .await
        .unwrap();
    let mut dav = password("caldav", "kim", "pw");
    dav.2.server = Some("https://dav.example.com/cal/".into());
    save(&env(), dav).await.unwrap();
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    let on = |n: &str| store::writable(&cfg.accounts[n]);
    assert!(on("work_smtp") && on("work_caldav"));
    assert!(
        !store::write_decided(&cfg.accounts["work_imap"]),
        "읽기만 하는 계정에는 쓰기를 적지 않는다"
    );

    let off = tting_task_manager_config::EditOp::set(&["accounts", "work_smtp", "write"], false);
    tting_task_manager_config::edit_config_file(&rig.paths, None, &[off]).unwrap();
    let mut again = args("google", APP_PASSWORD, "pw");
    again.2.connection = Some(mail.connection);
    save(&env(), again).await.unwrap();
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    assert!(!store::writable(&cfg.accounts["work_smtp"]));
}

/// 새 계정은 Task MCP 도 켠 채 시작한다. 추가할 때 체크를 풀었으면 끈 채로, 사용자가 끈 계정은 다시 로그인해도 끈 채로 둔다.
#[tokio::test]
async fn password_logins_start_as_a_task_mcp_unless_unchecked() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("pw"));
    let env = || rig.env_mail(caldav_ok(), mailbox.clone());
    let load = || tting_task_manager_config::load(&rig.paths).unwrap();
    let mail = save(&env(), password("google", "me@gmail.com", "pw"))
        .await
        .unwrap();
    let cfg = load();
    assert!(store::is_task(&cfg.accounts["work_imap"]));
    assert!(
        !cfg.accounts["work_smtp"].extra.contains_key(store::TASK),
        "보내기만 하는 계정은 할 일이 되지 않는다"
    );

    let off = tting_task_manager_config::EditOp::delete(&["accounts", "work_imap", store::TASK]);
    tting_task_manager_config::edit_config_file(&rig.paths, None, &[off]).unwrap();
    let mut again = args("google", APP_PASSWORD, "pw");
    again.2.connection = Some(mail.connection);
    save(&env(), again).await.unwrap();
    assert!(!store::is_task(&load().accounts["work_imap"]));

    let mut plain = password("naver", "kim", "pw");
    plain.2.start = store::Start {
        task: false,
        write: false,
    };
    let naver = save(&env(), plain).await.unwrap();
    let cfg = load();
    for a in naver.accounts.iter().map(|n| &cfg.accounts[n]) {
        assert!(!store::is_task(a) && !store::writable(a), "{}", a.source);
    }
}

#[tokio::test]
async fn calendar_address_stays_in_the_secret_store() {
    const FEED: &str = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:팀 일정\r\nEND:VCALENDAR\r\n";
    let app = axum::Router::new().route(
        "/private-7f3a/basic.ics",
        axum::routing::get(|| async { FEED }),
    );
    let base = tting_task_manager_testkit::serve(app).await;
    let url = format!("{base}/private-7f3a/basic.ics");
    let rig = Rig::new(CONFIG);
    let env = || rig.env(FakeHttp::default());
    let saved = save(&env(), args("ics", "secret_url", &url)).await.unwrap();
    assert_eq!(saved.identity.label, "127.0.0.1");
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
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

/// 같은 계정을 다시 더하면 있던 연결의 로그인만 새로 한다. 다른 연결의 「바꾸기」로 그 계정에 로그인하면 거절한다.
#[tokio::test]
async fn the_same_account_is_never_saved_twice() {
    let rig = Rig::new(CONFIG);
    let login = |user: &str| {
        let mut l = password("caldav", user, "pw");
        l.2.server = Some("https://dav.example.com/cal/".into());
        l
    };
    let kim = save(&rig.env(caldav_ok()), login("kim")).await.unwrap();
    assert!(!kim.renewed);
    let again = save(&rig.env(caldav_ok()), login("kim")).await.unwrap();
    assert_eq!(
        (again.connection.as_str(), again.renewed),
        (kim.connection.as_str(), true)
    );
    let lee = save(&rig.env(caldav_ok()), login("lee")).await.unwrap();
    assert_ne!(lee.connection, kim.connection);

    let mut change = login("kim");
    change.2.connection = Some(lee.connection.clone());
    let e = save(&rig.env(caldav_ok()), change).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.account_already_connected"));
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    assert_eq!(cfg.connections.len(), 2);
    assert_eq!(
        rig.secret(&format!("connections/{}/password", lee.connection))
            .await
            .as_deref(),
        Some("pw")
    );
}

fn figma_me(id: &str) -> FakeHttp {
    let me = json!({"id": id, "handle": "Ada", "email": "ada@acme.test"});
    FakeHttp::default().route("GET", "api.figma.com/v1/me", me)
}

/// 개인 토큰은 키 저장소에만 있고, 새 토큰을 넣으면 같은 연결이 이어진다.
#[tokio::test]
async fn a_figma_token_connects_and_is_replaced() {
    let rig = Rig::new(CONFIG);
    let refused = json!({"__status": 401, "__body": {"status": 401, "err": "Invalid token"}});
    let no = FakeHttp::default().route("GET", "/v1/me", refused);
    let e = save(&rig.env(no), args("figma", PERSONAL_TOKEN, "bad")).await;
    assert_eq!(e.unwrap_err().key(), Some("server.error.figma_token"));

    let first = args("figma", PERSONAL_TOKEN, " token-one\n");
    let saved = save(&rig.env(figma_me("77")), first).await.unwrap();
    assert_eq!(saved.accounts, ["work_figma"]);
    assert_eq!(saved.identity.label, "Ada · ada@acme.test");
    let cfg = tting_task_manager_config::load(&rig.paths).unwrap();
    let (c, a) = (&cfg.connections["figma"], &cfg.accounts["work_figma"]);
    assert_eq!(
        (c.name.as_str(), c.method.as_deref()),
        ("Figma", Some("personal_token"))
    );
    assert!(store::writable(a) && store::is_task(a));
    let text = std::fs::read_to_string(rig.paths.config_file()).unwrap();
    assert!(!text.contains("token-one"));
    let owner = Owner::connection("figma");
    let load = || async {
        let b = store::load_bundle(rig.secrets.as_ref(), &owner).await;
        b.unwrap().unwrap()
    };
    let b = load().await;
    assert_eq!(
        (b.access_token.as_str(), b.refresh_token.clone()),
        ("token-one", None)
    );

    let told = std::sync::Mutex::new(0);
    let on_reauth = |_: &Owner| *told.lock().unwrap() += 1;
    let http = FakeHttp::default();
    let d = Deps {
        secrets: rig.secrets.as_ref(),
        http: &http,
        home: &rig.paths.home,
        on_reauth: &on_reauth,
    };
    let owners = [owner.clone()];
    let tick = || async { Refresher::default().refresh_due(&d, &owners).await.len() };
    let ends_in = |days: i64| {
        let mut b = b.clone();
        b.expires_at = Some((chrono::Utc::now() + chrono::Duration::days(days)).to_rfc3339());
        let (secrets, owner) = (rig.secrets.clone(), owner.clone());
        async move {
            store::save_bundle(secrets.as_ref(), &owner, &b)
                .await
                .unwrap()
        }
    };
    assert_eq!(tick().await, 0, "만료가 멀면 조용하다");
    ends_in(6).await;
    assert_eq!((tick().await, tick().await), (1, 0), "한 번만 알린다");
    ends_in(-1).await;
    assert_eq!((tick().await, tick().await), (0, 0));
    assert_eq!(
        *told.lock().unwrap(),
        1,
        "만료되면 다시 연결하라고 한 번 알린다"
    );
    assert!(load().await.needs_reauth);

    let second = args("figma", PERSONAL_TOKEN, "token-two");
    let saved = save(&rig.env(figma_me("77")), second).await.unwrap();
    assert_eq!((saved.connection.as_str(), saved.renewed), ("figma", true));
    let b = load().await;
    assert_eq!(
        (b.access_token.as_str(), b.needs_reauth),
        ("token-two", false)
    );
    assert!(!b.expiring_within(chrono::Duration::days(80)));
    let other = args("figma", PERSONAL_TOKEN, "token-three");
    let saved = save(&rig.env(figma_me("88")), other).await.unwrap();
    assert_eq!(
        (saved.connection.as_str(), saved.renewed),
        ("figma_ada", false)
    );
}
