//! 연결이 없던 설치본 설정(0.1.2x)을 옮겨도 다시 로그인하지 않는다.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_accounts::migrate;
use tting_task_manager_accounts::oauth::{TokenBundle, random_token};
use tting_task_manager_accounts::store::{self, Owner};
use tting_task_manager_config::Paths;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};
use tting_task_manager_testkit::oauth::{Shape, start};

struct Old {
    _tmp: tempfile::TempDir,
    paths: Paths,
    secrets: Arc<MemoryStore>,
}

impl Old {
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

    async fn put(&self, key: &str, v: &str) {
        let key = SecretKey::parse(key).unwrap();
        self.secrets.set(&key, SecretString::new(v)).await.unwrap();
    }

    async fn keys(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .secrets
            .list("")
            .await
            .unwrap()
            .iter()
            .map(|k| k.as_str().to_string())
            .collect();
        v.sort();
        v
    }

    fn ctx(&self) -> Arc<Ctx> {
        let cfg = tting_task_manager_config::load(&self.paths).unwrap();
        Ctx::build(
            self.paths.clone(),
            cfg,
            self.secrets.clone(),
            Default::default(),
        )
    }

    async fn run(&self) -> Vec<String> {
        migrate::run(&self.paths, self.secrets.as_ref(), |c, p, l| {
            migrate::default_name(c, p, p, l)
        })
        .await
        .unwrap()
    }
}

fn bundle(resource: &str, token_endpoint: &str, expires_at: &str, scope: &str) -> TokenBundle {
    TokenBundle {
        access_token: format!("at{}", random_token()),
        refresh_token: Some(format!("rt{}", random_token())),
        expires_at: Some(expires_at.into()),
        token_endpoint: token_endpoint.into(),
        client_id: "https://task-manager.tting.ai/oauth/client.json".into(),
        resource: resource.into(),
        scope: scope.into(),
        method: "cimd".into(),
        ..Default::default()
    }
}

/// 설치된 앱의 모양 그대로: `default_notion` · `default_linear` 는 OAuth, tting 로그인은 따로.
const INSTALLED: &str = r#"# 손으로 쓴 주석
language: ko
vaults:
  default: {title: default, default: true}
accounts:
  default_linear:
    source: linear
    provider: linear
    method: cimd
    mcp_url: https://mcp.linear.app/mcp
    vault: default
    identity:
      id: org-1:user-1
      label: Acme · ada@acme.test
  default_notion:
    source: notion
    provider: notion
    method: cimd
    mcp_url: https://mcp.notion.com/mcp
    vault: default
    collect_from: "2026-12-01"
    identity:
      id: w-1:n-1
      label: Acme · ada@acme.test
  tting:
    provider: tting
    method: dcr
    mcp_url: https://mcp.tting.ai/mcp
    identity:
      id: w:u
      label: ''
people:
  - handle: me
    me: true
"#;

#[tokio::test]
async fn installed_oauth_accounts_keep_working_without_signing_in() {
    let f = start(Shape::default()).await;
    let old = Old::new(INSTALLED);
    let linear = bundle(
        "https://mcp.linear.app/mcp",
        "",
        "2099-01-01T00:00:00Z",
        "read",
    );
    let mut notion = bundle(
        &format!("{}/mcp", f.base()),
        &format!("{}/token", f.base()),
        "2020-01-01T00:00:00Z",
        "",
    );
    notion.write = true;
    old.put("accounts/default_linear/oauth", &linear.to_json())
        .await;
    old.put("accounts/default_notion/oauth", &notion.to_json())
        .await;
    old.put("accounts/tting/oauth", &linear.to_json()).await;

    let ctx = old.ctx();
    tting_task_manager_accounts::boot(&ctx).await;
    assert_eq!(
        old.keys().await,
        [
            "accounts/tting/oauth",
            "connections/default_linear/oauth",
            "connections/default_notion/oauth"
        ]
    );
    let moved = store::load_bundle(old.secrets.as_ref(), &Owner::connection("default_linear"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        moved.to_json(),
        linear.to_json(),
        "토큰 묶음이 글자 하나 바뀌지 않는다"
    );

    let list = tting_task_manager_accounts::rpc(ctx.clone())
        .call("accounts.list", json!({}))
        .await
        .unwrap();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "tting 로그인은 목록에 없다");
    for (i, name, account) in [
        (0, "Linear", "default_linear"),
        (1, "Notion", "default_notion"),
    ] {
        assert_eq!(items[i]["name"], name);
        assert_eq!(items[i]["status"], "connected");
        assert_eq!(items[i]["identity"], "Acme · ada@acme.test");
        assert_eq!(
            items[i]["accounts"][0]["name"], account,
            "수집 기록의 계정 이름은 그대로"
        );
    }
    assert_eq!(items[0]["accounts"][0]["write"], false);
    assert_eq!(items[1]["accounts"][0]["write"], true);

    // 수집기가 쓰는 길로 토큰을 받는다. 만료된 Notion 은 옮긴 갱신 토큰으로 갱신된다.
    let got = tting_task_manager_accounts::access_token(
        &ctx,
        "default_linear",
        Some("https://mcp.linear.app/mcp"),
    )
    .await
    .unwrap();
    assert_eq!(got, linear.access_token);
    let renewed = tting_task_manager_accounts::access_token(&ctx, "default_notion", None)
        .await
        .unwrap();
    assert_ne!(renewed, notion.access_token);
    let form = f.token_forms.lock().unwrap()[0].clone();
    assert_eq!(form["refresh_token"], notion.refresh_token.clone().unwrap());

    let cfg = ctx.config();
    assert_eq!(
        cfg.accounts["default_notion"].collect_from.as_deref(),
        Some("2026-12-01")
    );
    assert_eq!(
        store::extra(&cfg.accounts["default_notion"], "mcp_url").as_deref(),
        Some("https://mcp.notion.com/mcp")
    );
    let text = std::fs::read_to_string(old.paths.config_file()).unwrap();
    assert!(text.starts_with("# 손으로 쓴 주석\n"));
    assert!(
        old.run().await.is_empty(),
        "두 번째 시작에는 옮길 것이 없다"
    );
    assert_eq!(
        std::fs::read_to_string(old.paths.config_file()).unwrap(),
        text
    );
}

#[tokio::test]
async fn shared_logins_become_one_connection() {
    let old = Old::new(
        "accounts:\n  w_imap: {source: imap, provider: naver, method: password, username: jin, server: 'imap.naver.com:993', login: w_imap, write: true, identity: {id: 'imap.naver.com:jin', label: jin · imap.naver.com}}\n  w_caldav: {source: caldav, provider: naver, method: password, username: jin, server: 'https://caldav.calendar.naver.com', login: w_imap, write: true}\n  w_gcal: {source: gcal, provider: google, method: my_app, mcp_url: 'https://c', login: w_gcal}\n  w_gmail: {source: gmail, provider: google, method: my_app, mcp_url: 'https://g', login: w_gcal}\n  w_github: {source: github, provider: github, method: api_key}\n  mcp_x: {provider: custom, method: dcr, mcp_url: 'https://x.example/mcp', identity: {id: i, label: x.example}}\n",
    );
    for a in ["w_imap", "w_caldav"] {
        old.put(&format!("accounts/{a}/password"), "pw").await;
    }
    old.put("accounts/w_github/token", "key").await;
    let scope = "https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/gmail.readonly";
    let mut stale = bundle("", "", "2026-12-15T01:00:00Z", scope);
    let mut fresh = bundle("", "", "2026-12-15T02:00:00Z", scope);
    (stale.write, fresh.write) = (true, true);
    old.put("accounts/w_gcal/oauth", &stale.to_json()).await;
    old.put("accounts/w_gmail/oauth", &fresh.to_json()).await;

    let mut moved = old.run().await;
    moved.sort();
    assert_eq!(moved, ["mcp_x", "w_gcal", "w_github", "w_imap"]);
    assert_eq!(
        old.keys().await,
        [
            "connections/w_gcal/oauth",
            "connections/w_github/token",
            "connections/w_imap/password"
        ]
    );
    let cfg = tting_task_manager_config::load(&old.paths).unwrap();
    assert_eq!(cfg.accounts_of("w_imap"), ["w_caldav", "w_imap"]);
    assert_eq!(
        cfg.connections["w_imap"].setup.as_deref(),
        Some("app_password")
    );
    assert_eq!(
        store::extra(&cfg.accounts["w_caldav"], "username").as_deref(),
        Some("jin")
    );
    assert_eq!(cfg.connections["mcp_x"].name, "x.example");
    let google = store::load_bundle(old.secrets.as_ref(), &Owner::of(&cfg, "w_gcal"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        google.access_token, fresh.access_token,
        "나중에 갱신된 토큰을 쓴다"
    );
    let on = |n: &str| store::writable(&cfg.accounts[n]);
    assert!(on("w_caldav") && on("w_gcal"));
    assert!(
        !on("w_imap") && !on("w_gmail"),
        "읽기만 하는 계정에 쓰기가 남지 않는다"
    );
}

/// 비밀을 옮긴 뒤 설정을 바꾸기 전에, 또는 옛 비밀을 지우기 전에 끊겨도 이어서 끝난다.
#[tokio::test]
async fn interrupted_moves_finish_next_time() {
    let one = "accounts:\n  w_linear: {source: linear, provider: linear, method: dcr, mcp_url: 'https://l'}\n";
    let b = bundle("", "", "2099-01-01T00:00:00Z", "read");
    let old = Old::new(one);
    old.put("accounts/w_linear/oauth", &b.to_json()).await;
    old.put("connections/w_linear/oauth", "half").await;
    assert_eq!(old.run().await, ["w_linear"]);
    assert_eq!(old.keys().await, ["connections/w_linear/oauth"]);

    old.put("accounts/w_linear/oauth", "left over").await;
    assert!(old.run().await.is_empty());
    assert_eq!(old.keys().await, ["connections/w_linear/oauth"]);
    let cfg = tting_task_manager_config::load(&old.paths).unwrap();
    let kept = store::load_bundle(old.secrets.as_ref(), &Owner::of(&cfg, "w_linear"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.access_token, b.access_token);
}

#[tokio::test]
async fn older_mail_connections_gain_a_sending_account() {
    let old = Old::new(
        "connections:\n  naver: {name: 개인, provider: naver, setup: app_password, username: jin}\naccounts:\n  work_imap: {source: imap, connection: naver, vault: work, server: 'imap.naver.com:993'}\n  work_caldav: {source: caldav, connection: naver, vault: work, server: 'https://caldav.calendar.naver.com'}\n",
    );
    for _ in 0..2 {
        tting_task_manager_accounts::boot(&old.ctx()).await;
        let cfg = tting_task_manager_config::load(&old.paths).unwrap();
        assert_eq!(
            cfg.accounts_of("naver"),
            ["work_caldav", "work_imap", "work_smtp"]
        );
        let smtp = &cfg.accounts["work_smtp"];
        assert_eq!(
            store::extra(smtp, "server").as_deref(),
            Some("smtp.naver.com:465")
        );
        assert!(
            store::writable(smtp),
            "새로 생긴 보내기 계정도 켠 채로 시작한다"
        );
    }
}

/// 같은 계정이 두 연결에 들어가 있으면 켤 때 하나로 합친다. Task MCP 를 켠 쪽이 남는다.
#[tokio::test]
async fn connections_of_the_same_account_are_merged_at_boot() {
    let old = Old::new(
        "connections:\n  notion: {name: 업무, provider: notion, setup: oauth, method: cimd, identity: {id: 'w1:u1', label: Acme · ada@acme.test}}\n  notion_2: {name: 업무 2, provider: notion, setup: oauth, method: cimd, identity: {id: 'w1:u1', label: Acme · ada@acme.test}}\n  notion_3: {name: 개인, provider: notion, setup: oauth, method: cimd, identity: {id: 'w2:u1', label: Home · ada@acme.test}}\naccounts:\n  work_notion: {source: notion, connection: notion, vault: work, write: false}\n  work_notion_2: {source: notion, connection: notion_2, vault: work, task: true}\n  work_notion_3: {source: notion, connection: notion_3, vault: work}\n",
    );
    for k in ["notion", "notion_2", "notion_3"] {
        old.put(&format!("connections/{k}/oauth"), "{}").await;
    }
    for _ in 0..2 {
        tting_task_manager_accounts::boot(&old.ctx()).await;
        let cfg = tting_task_manager_config::load(&old.paths).unwrap();
        assert_eq!(
            cfg.connections.keys().collect::<Vec<_>>(),
            ["notion_2", "notion_3"],
            "다른 워크스페이스는 다른 계정이다"
        );
        assert_eq!(cfg.accounts_of("notion_2"), ["work_notion_2"]);
        let kept = &cfg.accounts["work_notion_2"];
        assert_eq!(kept.extra["task"], true);
        assert_eq!(kept.extra["write"], false, "지운 쪽에만 있던 설정은 옮긴다");
        assert!(!cfg.accounts.contains_key("work_notion"));
        assert_eq!(
            old.keys().await,
            ["connections/notion_2/oauth", "connections/notion_3/oauth"]
        );
    }
}
