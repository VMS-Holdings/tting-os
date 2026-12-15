//! 아이디 · 비밀번호 / API 키 로그인: 사람 확인 → 계정 · 비밀 저장, 바꾸기, 묶음 지우기.

use std::sync::Arc;

use serde_json::json;
use tting_os_accounts::clients::MemoryClientCache;
use tting_os_accounts::flow::Env;
use tting_os_accounts::login::{self, LoginArgs};
use tting_os_accounts::providers::LoginKind;
use tting_os_accounts::store;
use tting_os_config::Paths;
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
            redirect_uri: "http://127.0.0.1:7990/oauth/callback".into(),
            cimd_url: "http://127.0.0.1:9/oauth/client.json".into(),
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

fn args(provider: &str, kind: LoginKind, secret: &str) -> LoginArgs {
    LoginArgs {
        provider: provider.into(),
        kind,
        username: None,
        secret: secret.into(),
        server: None,
        vault: None,
        account: None,
    }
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
    let saved = login::save(
        &rig.env(github()),
        args("github", LoginKind::ApiKey, " key-1 "),
    )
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
        rig.secret("accounts/work_github/token").await.as_deref(),
        Some("key-1")
    );
    let text = std::fs::read_to_string(rig.paths.config_file()).unwrap();
    assert!(!text.contains("key-1"), "비밀은 설정 파일에 없다");
    assert_eq!(cfg.people[0].github.as_deref(), Some("jin"));

    let again = login::save(
        &rig.env(github()),
        args("github", LoginKind::ApiKey, "key-2"),
    )
    .await
    .unwrap();
    assert_eq!(
        again.accounts,
        vec!["work_github".to_string()],
        "같은 사람이면 같은 계정"
    );
    assert_eq!(
        rig.secret("accounts/work_github/token").await.as_deref(),
        Some("key-2")
    );

    let mut change = args("github", LoginKind::ApiKey, "key-3");
    change.account = Some("work_github".into());
    login::save(&rig.env(github()), change).await.unwrap();
    assert_eq!(
        rig.secret("accounts/work_github/token").await.as_deref(),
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
    let e = login::save(&rig.env(http), args("slack", LoginKind::ApiKey, "bad"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_rejected"));
    assert!(
        tting_os_config::load(&rig.paths)
            .unwrap()
            .accounts
            .is_empty()
    );
    assert!(rig.secret("accounts/work_slack/token").await.is_none());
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
    let l = login::save(&env, args("linear", LoginKind::ApiKey, "k"))
        .await
        .unwrap();
    assert_eq!(
        (l.identity.id.as_str(), l.identity.label.as_str()),
        ("o1:u1", "Acme · jin@example.com")
    );
    let env = rig.env(FakeHttp::default().route(
        "GET",
        "api.notion.com/v1/users/me",
        json!({"id": "b1", "name": "bot", "bot": {"workspace_name": "Acme Wiki"}}),
    ));
    let n = login::save(&env, args("notion", LoginKind::ApiKey, "k"))
        .await
        .unwrap();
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
    let s = login::save(&env, args("slack", LoginKind::ApiKey, "k"))
        .await
        .unwrap();
    assert_eq!(s.identity.id, "T1:U1");
}

#[tokio::test]
async fn unsupported_and_empty() {
    let rig = Rig::new(CONFIG);
    let e = login::save(
        &rig.env(github()),
        args("atlassian", LoginKind::ApiKey, "k"),
    )
    .await
    .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_not_supported"));
    let e = login::save(&rig.env(github()), args("github", LoginKind::Password, "k"))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_not_supported"));
    let e = login::save(&rig.env(github()), args("github", LoginKind::ApiKey, "  "))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_secret_required"));
    let mut a = args("github", LoginKind::ApiKey, "k");
    a.server = Some("https://example.com".into());
    assert!(
        login::save(&rig.env(github()), a).await.is_err(),
        "고정 서버는 바꿀 수 없다"
    );
}

#[test]
fn login_group_and_remove() {
    let rig = Rig::new(
        "vaults:\n  work: {default: true}\naccounts:\n  a_mail: {source: imap, provider: naver, method: password, login: a_mail}\n  a_cal: {source: caldav, provider: naver, method: password, login: a_mail}\n  other: {source: linear}\n",
    );
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let mut g = store::login_group(&cfg, "a_cal");
    g.sort();
    assert_eq!(g, vec!["a_cal".to_string(), "a_mail".to_string()]);
    assert_eq!(store::login_group(&cfg, "other"), vec!["other".to_string()]);
    store::remove_accounts(&rig.paths, &cfg, &g).unwrap();
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    assert_eq!(cfg.accounts.keys().collect::<Vec<_>>(), vec!["other"]);
    store::remove_accounts(&rig.paths, &cfg, &["other".into()]).unwrap();
    assert!(
        tting_os_config::load(&rig.paths)
            .unwrap()
            .accounts
            .is_empty()
    );
}

fn password(provider: &str, user: &str, secret: &str) -> LoginArgs {
    LoginArgs {
        username: Some(user.into()),
        ..args(provider, LoginKind::Password, secret)
    }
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
    other.server = Some("https://dav.example.com/cal/".into());
    let saved = login::save(&rig.env(caldav_ok()), other).await.unwrap();
    assert_eq!(saved.accounts, vec!["work_caldav".to_string()]);
    assert_eq!(saved.identity.label, "kim · dav.example.com");
    let cfg = tting_os_config::load(&rig.paths).unwrap();
    let a = &cfg.accounts["work_caldav"];
    assert_eq!(
        store::extra(a, "server").as_deref(),
        Some("https://dav.example.com/cal")
    );
    assert_eq!(store::extra(a, "username").as_deref(), Some("kim"));
    assert_eq!(store::extra(a, "method").as_deref(), Some("password"));
    assert_eq!(
        rig.secret("accounts/work_caldav/password").await.as_deref(),
        Some("pw")
    );

    let e = login::save(
        &rig.env(caldav_ok()),
        args("caldav", LoginKind::Password, "pw"),
    )
    .await
    .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_username_required"));
    let e = login::save(&rig.env(caldav_ok()), password("caldav", "kim", "pw"))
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
    wrong.server = Some("https://dav.example.com/cal/".into());
    let e = login::save(&rig.env(denied), wrong).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_rejected"));
    assert_eq!(
        rig.secret("accounts/work_caldav/password").await.as_deref(),
        Some("pw"),
        "거절되면 그대로"
    );
}

#[tokio::test]
async fn naver_opens_mail_and_calendar_with_one_password() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("app-pw"));
    let saved = login::save(
        &rig.env_mail(caldav_ok(), mailbox.clone()),
        password("naver", "jin", "app-pw"),
    )
    .await
    .unwrap();
    assert_eq!(saved.accounts, vec!["work_imap", "work_caldav"]);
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
    let mut group = store::login_group(&cfg, "work_caldav");
    group.sort();
    assert_eq!(group, vec!["work_caldav", "work_imap"]);
    for n in ["work_imap", "work_caldav"] {
        assert_eq!(
            rig.secret(&format!("accounts/{n}/password"))
                .await
                .as_deref(),
            Some("app-pw")
        );
    }

    let mut fixed = password("naver", "jin", "app-pw");
    fixed.server = Some("https://evil.example.com".into());
    assert!(
        login::save(&rig.env_mail(caldav_ok(), mailbox.clone()), fixed)
            .await
            .is_err(),
        "네이버 주소는 고정"
    );
    let e = login::save(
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

    let mut change = password("naver", "", "new-pw");
    change.username = None;
    change.account = Some("work_caldav".into());
    login::save(
        &rig.env_mail(caldav_ok(), Arc::new(FakeMailbox::new("new-pw"))),
        change,
    )
    .await
    .unwrap();
    for n in ["work_imap", "work_caldav"] {
        assert_eq!(
            rig.secret(&format!("accounts/{n}/password"))
                .await
                .as_deref(),
            Some("new-pw")
        );
    }
}

#[tokio::test]
async fn imap_logins_for_gmail_and_any_server() {
    let rig = Rig::new(CONFIG);
    let mailbox = Arc::new(FakeMailbox::new("pw"));
    let saved = login::save(
        &rig.env_mail(FakeHttp::default(), mailbox.clone()),
        password("google", "Me@Gmail.com", "pw"),
    )
    .await
    .unwrap();
    assert_eq!(saved.accounts, vec!["work_imap"]);
    assert_eq!(saved.identity.email.as_deref(), Some("me@gmail.com"));

    let mut other = password("imap", "me@acme.com", "pw");
    other.server = Some("127.0.0.1:3143".into());
    let saved = login::save(&rig.env_mail(FakeHttp::default(), mailbox.clone()), other)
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
    let mut bad = password("imap", "me@acme.com", "pw");
    bad.server = Some("mail.example.com/x".into());
    let e = login::save(&rig.env_mail(FakeHttp::default(), mailbox), bad)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.login_server_invalid"));
}
