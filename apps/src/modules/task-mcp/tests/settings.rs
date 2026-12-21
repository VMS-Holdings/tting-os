//! 설정에서 연결을 Task MCP 로 켜고 끄기.

use serde_json::{Value, json};
use tting_task_manager_testkit::TestCtx;

const YML: &str = "workspaces: [{name: home}, {name: work}]
connections: {f: {name: Figma, provider: figma}, l: {name: L, provider: linear, identity: {id: 'w:1', label: 'Acme · me@acme.test'}}}
accounts:
  default_linear: {source: linear, connection: l}
  default_figma: {source: figma, connection: f}
  default_gcal: {source: gcal}";
const FILE: &str = "https://www.figma.com/design/AbCdEfGhIjKlMnOpQrStUv/Home";

async fn call(t: &TestCtx, method: &str, args: Value) -> Result<Value, Option<&'static str>> {
    let rpc = tting_task_manager_task_mcp::rpc(t.ctx.clone());
    rpc.call(method, args).await.map_err(|e| e.key())
}

#[tokio::test]
async fn a_received_item_says_which_account_it_came_to() {
    let t = TestCtx::sqlite(YML).await;
    let db = t.ctx.app_sqlite().unwrap();
    db.write(|tx| {
        let work = json!({"id": "T-1#a", "title": "t", "status": "todo", "source_status": "open"});
        tting_task_manager_db::exec(
            tx,
            "INSERT INTO task_intake (id, source, source_id, account, work, hash, received_at, seen_at)
             VALUES ('R1', 'linear', 'T-1#a', 'default_linear', ?1, 'h', 0, 0)",
            [work.to_string()],
        )
    })
    .await
    .unwrap();
    let got = call(&t, "task_mcp.received", json!({"id": "R1"}))
        .await
        .unwrap();
    assert_eq!(got["items"][0]["owner"], "Acme · me@acme.test");
}

#[tokio::test]
async fn notion_turns_on_without_a_link() {
    let yml = "connections: {n: {name: N, provider: notion}}
accounts: {default_notion: {source: notion, connection: n, mcp_url: 'http://127.0.0.1:9/mcp'}}";
    let t = TestCtx::sqlite(yml).await;
    std::fs::create_dir_all(t.paths().config_file().parent().unwrap()).unwrap();
    std::fs::write(t.paths().config_file(), yml).unwrap();
    let on = json!({"account": "default_notion", "enabled": true});
    call(&t, "task_mcp.set", on).await.unwrap();
    let rows = call(&t, "task_mcp.list", json!({})).await.unwrap();
    let row = &rows["items"][0];
    assert_eq!(row["enabled"], true);
    assert_eq!(
        (&row["needs_links"], &row["judges"]),
        (&json!(false), &json!(true))
    );
}

#[tokio::test]
async fn turns_a_connection_into_a_task_mcp() {
    let t = TestCtx::sqlite(YML).await;
    std::fs::create_dir_all(t.paths().config_file().parent().unwrap()).unwrap();
    std::fs::write(t.paths().config_file(), YML).unwrap();
    let rows = call(&t, "task_mcp.list", json!({})).await.unwrap();
    let names: Vec<&str> = rows["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["account"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["default_figma", "default_linear"],
        "캘린더는 할 일이 되지 않는다"
    );

    let on = json!({"account": "default_figma", "enabled": true});
    let e = call(&t, "task_mcp.set", on).await.unwrap_err();
    assert_eq!(e, Some("server.error.task_links_required"));
    let bad = json!({"account": "default_figma", "links": ["https://figma.com/files/team/1"]});
    let e = call(&t, "task_mcp.set", bad).await.unwrap_err();
    assert_eq!(e, Some("server.error.task_link_invalid"));
    let bad = json!({"account": "default_gcal", "enabled": true});
    let e = call(&t, "task_mcp.set", bad).await.unwrap_err();
    assert_eq!(e, Some("server.error.task_mcp_unsupported"));
    let bad = json!({"account": "default_linear", "workspace": "nope"});
    assert!(call(&t, "task_mcp.set", bad).await.is_err());

    let ok = json!({"account": "default_figma", "enabled": true, "links": [FILE, " "], "workspace": "work"});
    call(&t, "task_mcp.set", ok).await.unwrap();
    let rows = call(&t, "task_mcp.list", json!({})).await.unwrap();
    let figma = &rows["items"][0];
    assert_eq!(figma["enabled"], true);
    assert_eq!(figma["links"], json!([FILE]));
    assert_eq!(figma["workspace"], "work");
    let a = &t.ctx.config().accounts["default_figma"];
    assert_eq!(a.extra["task"].as_bool(), Some(true));

    let e = call(&t, "task_mcp.sync", json!({"account": "default_figma"})).await;
    assert!(e.is_err(), "로그인이 없으면 읽지 못한다");
    let rows = call(&t, "task_mcp.list", json!({})).await.unwrap();
    assert!(rows["items"][0]["last"]["error"].is_string());

    let long = json!({"account": "default_figma", "criteria": "가".repeat(2001)});
    let e = call(&t, "task_mcp.set", long).await.unwrap_err();
    assert_eq!(e, Some("server.error.task_criteria_too_long"));
    let set = json!({"account": "default_figma", "criteria": " 배포 알림은 할 일이 아니다 "});
    call(&t, "task_mcp.set", set).await.unwrap();
    let rows = call(&t, "task_mcp.list", json!({})).await.unwrap();
    assert_eq!(rows["items"][0]["criteria"], "배포 알림은 할 일이 아니다");
    assert_eq!(rows["items"][0]["judges"], true);
    let id = json!({"account": "default_figma"});
    let got = call(&t, "task_mcp.received", id).await.unwrap();
    assert_eq!(got["items"], json!([]));
    assert!(call(&t, "task_mcp.received", json!({})).await.is_err());
    let none = json!({"id": "nope", "task": true});
    assert!(call(&t, "task_mcp.decide", none).await.is_err());

    let off = json!({"account": "default_figma", "enabled": false, "workspace": ""});
    call(&t, "task_mcp.set", off).await.unwrap();
    let a = t.ctx.config().accounts["default_figma"].clone();
    assert!(!a.extra.contains_key("task") && !a.extra.contains_key("task_workspace"));
    assert!(a.extra.contains_key("task_links"), "고른 링크는 남긴다");
}
