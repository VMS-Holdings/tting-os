//! 03 §8 시나리오 2 · 3 · 4 · 5 + 설치 허용 검사. 스냅샷은 tting 에 아직 경로가 없어 포트 수준 가짜로 준다.
//! `TTING_OS_TEST_PG_URL` 이 없으면 건너뛴다.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_os_accounts::oauth::TokenBundle;
use tting_os_base::{AppError, AppResult};
use tting_os_config::Paths;
use tting_os_db::Db;
use tting_os_market::{Market, rpc_for};
use tting_os_runtime::Ctx;
use tting_os_tting::port::*;

const DETAIL: &str = include_str!("../../tting/tests/fixtures/detail-workflow.json");
const SKILL: &str = "0190a000-0000-7000-8000-0000000000a1";
const DENIED: &str = "0190a000-0000-7000-8000-0000000000a2";
const SHELL: &str = "0190a000-0000-7000-8000-0000000000a3";
const AGENT: &str = "0190a000-0000-7000-8000-0000000000a4";

fn token_header() -> String {
    format!("Authorization: Bearer ghp_{}", "Zq9x".repeat(9))
}

struct Fake {
    revision: AtomicI64,
    snapshots: AtomicUsize,
}

#[async_trait]
impl TtingMarket for Fake {
    async fn home(&self, _: &str) -> AppResult<HomePage> {
        unreachable!()
    }
    async fn search(&self, _: &SearchQuery, _: &str) -> AppResult<Page> {
        unreachable!()
    }
    async fn sku(&self, sku_id: &str, _: &str) -> AppResult<SkuDetail> {
        let mut v: Value = serde_json::from_str(DETAIL).unwrap();
        v["skuId"] = sku_id.into();
        v["revision"] = self.revision.load(Ordering::SeqCst).into();
        v["skuKind"] = if sku_id == AGENT { "AGENT" } else { "SKILL" }.into();
        v["name"] = format!("Item {}", &sku_id[34..]).into();
        v["requirements"].as_array_mut().unwrap().push(
            json!({"refKind": "PLUGIN", "nameHint": "hello", "required": true, "sortOrder": 3}),
        );
        if sku_id != DENIED {
            v["localInstall"] = "allowed".into();
        }
        Ok(serde_json::from_value(v)?)
    }
    async fn snapshot(&self, sku_id: &str, revision: i64) -> AppResult<Snapshot> {
        self.snapshots.fetch_add(1, Ordering::SeqCst);
        if sku_id == DENIED {
            return Err(AppError::forbidden("403"));
        }
        let file = if sku_id == SHELL {
            "setup.sh"
        } else {
            "ref/notes.md"
        };
        Ok(serde_json::from_value(json!({
            "sku_id": sku_id, "revision": revision,
            "kind": if sku_id == AGENT { "AGENT" } else { "SKILL" },
            "agent": {"system_prompt": "You help with taxes.", "model": "auto"},
            "skill_files": [{"path": "SKILL.md", "content": "# Skill\n\n## prompt\n\nDo it."}, {"path": file, "content": "notes"}],
            "mcp_servers": [{"requirement_key": "req-2", "name": "Notion", "url": "https://mcp.notion.com/mcp", "mcp_config_text": token_header()}],
        }))?)
    }
    async fn record_install(&self, _: &InstallRecord) -> AppResult<Option<String>> {
        Ok(Some("ti-1".into()))
    }
    async fn run(&self, _: &CloudRunRequest) -> AppResult<RunStart> {
        unreachable!()
    }
    async fn run_status(&self, _: &str, _: &str) -> AppResult<CloudRun> {
        unreachable!()
    }
}

async fn setup() -> Option<(tempfile::TempDir, Arc<Ctx>, Arc<Fake>)> {
    let pool = tting_os_db::testing_db(Db::App).await?;
    let d = tempfile::tempdir().unwrap();
    let paths = Paths::at(d.path(), d.path());
    std::fs::write(
        paths.config_file(),
        "accounts:\n  default_notion:\n    source: notion\n    provider: notion\n",
    )
    .unwrap();
    let ctx = Ctx::for_test(
        paths.clone(),
        tting_os_config::load(&paths).unwrap(),
        Some(pool),
        None,
        None,
    );
    let fake = Arc::new(Fake {
        revision: AtomicI64::new(3),
        snapshots: AtomicUsize::new(0),
    });
    Some((d, ctx, fake))
}

async fn sign_in(ctx: &Ctx) {
    let b = TokenBundle {
        access_token: "at-test".into(),
        expires_at: Some("2099-01-01T00:00:00Z".into()),
        ..Default::default()
    };
    tting_os_accounts::store::save_bundle(ctx.secrets.as_ref(), "tting", &b)
        .await
        .unwrap();
}

fn files(root: &std::path::Path) -> Vec<String> {
    walk(root)
        .into_iter()
        .map(|p| p.strip_prefix(root).unwrap().to_string_lossy().into_owned())
        .collect()
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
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
async fn install_allowed_denied_and_checks() {
    let Some((d, ctx, fake)) = setup().await else {
        return;
    };
    let r = rpc_for(Market::with(ctx.clone(), fake.clone()));

    let e = r
        .call("market.install", json!({"sku_id": SKILL}))
        .await
        .unwrap_err();
    assert_eq!(
        e.key(),
        Some("server.error.tting_signed_out"),
        "로그인 전에는 설치 못 한다"
    );
    sign_in(&ctx).await;

    let detail = r
        .call("market.detail", json!({"sku_id": DENIED}))
        .await
        .unwrap();
    assert_eq!(detail["local_install"], "denied");
    let e = r
        .call("market.install", json!({"sku_id": DENIED}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.market_install_denied"));
    assert_eq!(
        fake.snapshots.load(Ordering::SeqCst),
        0,
        "denied 상품은 스냅샷을 부르지 않는다"
    );

    let e = r
        .call("market.install", json!({"sku_id": SHELL}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.market_executable_file"));
    let failed = r.call("market.installs", json!({})).await.unwrap();
    assert_eq!(failed["items"][0]["state"], "failed");
    assert_eq!(
        failed["items"][0]["error_key"],
        "server.error.market_executable_file"
    );
    assert!(!d.path().join("skills/market").join(SHELL).exists());

    let i = r
        .call(
            "market.install",
            json!({"sku_id": SKILL, "resolutions": [{"requirement_key": "req-1", "action": "skip"}]}),
        )
        .await
        .unwrap();
    assert_eq!(i["state"], "installed");
    assert_eq!(i["tting_install_id"], "ti-1");
    let res = i["resources"].as_array().unwrap();
    let origin =
        |k: Value| res.iter().find(|x| x["requirement_key"] == k).unwrap()["origin"].clone();
    assert_eq!(origin(Value::Null), "PRIMARY");
    assert_eq!(origin(json!("req-0")), "BUNDLED");
    assert_eq!(origin(json!("req-1")), "UNRESOLVED");
    assert_eq!(origin(json!("req-2")), "PICKED");
    assert_eq!(
        origin(json!("req-3")),
        "UNRESOLVED",
        "설치 안 된 플러그인은 동의 없이 깔지 않는다"
    );
    let p = tting_os_market::InstalledPlugins(ctx.paths.clone());
    assert!(
        tting_os_market::PluginPort::installed(&p, "window")
            && !tting_os_market::PluginPort::installed(&p, "hello")
    );
    let skill_dir = d.path().join("skills/market").join(SKILL);
    assert!(skill_dir.join("SKILL.md").exists() && skill_dir.join("ref/notes.md").exists());

    let leaked = token_header();
    let secret = leaked.rsplit(' ').next().unwrap();
    for f in walk(d.path()) {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        assert!(
            !text.contains(secret),
            "MCP 토큰 헤더가 {} 에 남았다",
            f.display()
        );
    }
    let dump: Vec<(String,)> = tting_os_db::sqlx::query_as(
        "SELECT row_to_json(i)::text FROM market_installs i UNION ALL SELECT row_to_json(r)::text FROM market_install_resources r",
    )
    .fetch_all(ctx.app().unwrap())
    .await
    .unwrap();
    assert!(dump.iter().all(|(t,)| !t.contains(secret)));

    let a = r
        .call("market.install", json!({"sku_id": AGENT}))
        .await
        .unwrap();
    assert_eq!(
        a["resources"][0]["local_ref"],
        format!("skill:roles/role-{AGENT}")
    );
    let role =
        std::fs::read_to_string(d.path().join(format!("skills/roles/role-{AGENT}/SKILL.md")))
            .unwrap();
    assert!(role.contains("You help with taxes."));

    assert!(
        r.call("market.check_updates", json!({})).await.unwrap()["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    fake.revision.store(4, Ordering::SeqCst);
    let mut events = ctx.events.subscribe();
    let up = r.call("market.check_updates", json!({})).await.unwrap();
    assert_eq!(up["items"].as_array().unwrap().len(), 2);
    assert_eq!(up["items"][0]["from"], 3);
    assert_eq!(up["items"][0]["to"], 4);
    let mut notices = 0;
    while let Ok(e) = events.try_recv() {
        if e.kind == "notice" {
            notices += 1;
        }
    }
    assert_eq!(notices, 2);
    let again = r.call("market.check_updates", json!({})).await.unwrap();
    assert_eq!(
        again["items"].as_array().unwrap().len(),
        2,
        "알림은 한 번, 목록은 계속"
    );
    let list = r.call("market.installs", json!({})).await.unwrap();
    let mine = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["sku_id"] == SKILL)
        .unwrap()
        .clone();
    assert_eq!(mine["update_available"], true);
    assert_eq!(mine["revision"], 3, "자동으로 반영하지 않는다");

    r.call("market.uninstall", json!({"install_id": mine["id"]}))
        .await
        .unwrap();
    assert!(!skill_dir.exists());
    assert!(
        files(&d.path().join("skills"))
            .iter()
            .all(|f| !f.contains(SKILL))
    );
}
