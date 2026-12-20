//! `app.to_task` — 받은 메모 · 메일 · 노트 페이지에서 할 일을 만든다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_testkit::TestCtx;

const CONFIG: &str = "people:
  - {handle: alex, name: Alex, me: true}
  - {handle: mina, name: Mina}
";

async fn setup() -> (TestCtx, Arc<Ctx>) {
    let t = TestCtx::sqlite(CONFIG).await;
    let c = t.ctx.clone();
    (t, c)
}

async fn app(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    tting_task_manager_app::rpc(c.clone())
        .call(m, a)
        .await
        .unwrap_or_else(|e| panic!("{m}: {e}"))
}

async fn note(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    tting_task_manager_note::rpc(c.clone())
        .call(m, a)
        .await
        .unwrap_or_else(|e| panic!("{m}: {e}"))
}

fn titles(v: &Value) -> Vec<&str> {
    let items = v["items"].as_array().unwrap();
    items.iter().map(|i| i["title"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn memo_becomes_a_task_and_leaves_the_inbox() {
    let (_t, c) = setup().await;
    let memo = app(
        &c,
        "app.capture",
        json!({"kind": "note", "title": "견적 다시 보기", "body": "수요일까지"}),
    )
    .await;
    let made = app(
        &c,
        "app.to_task",
        json!({"from": {"kind": "memo", "ref": memo["ref"]}}),
    )
    .await;
    let task = &made["items"][0];
    assert_eq!(task["kind"], "task");
    assert_eq!(task["title"], "견적 다시 보기");
    assert_eq!(task["body"], "수요일까지");
    assert_eq!(task["source"], "manual");
    assert_eq!(task["meta"]["origin"]["kind"], "memo");
    let memos = app(&c, "app.memos", json!({})).await;
    assert!(memos["inbox"].as_array().unwrap().is_empty());
    let d = app(&c, "app.item", json!({"ref": task["ref"]})).await;
    assert_eq!(d["activity"][0]["action"], "create");
    assert_eq!(
        d["activity"][0]["detail"]["origin"],
        json!({"kind": "memo", "title": "견적 다시 보기"})
    );
    assert_eq!(d["origin"]["kind"], "memo");

    // 할 일이나 할 일에 달린 메모는 받은 메모가 아니다
    let rpc = tting_task_manager_app::rpc(c.clone());
    let e = rpc
        .call(
            "app.to_task",
            json!({"from": {"kind": "memo", "ref": task["ref"]}}),
        )
        .await;
    assert!(e.is_err());
}

#[tokio::test]
async fn note_lines_become_tasks_and_the_page_keeps_them_through_a_move() {
    let (_t, c) = setup().await;
    let top = note(&c, "note.create", json!({"title": "보관"})).await;
    let page = note(
        &c,
        "note.create",
        json!({"title": "Q1 계획 회의", "body": "- [ ] 견적 보내기\n- [ ] 온보딩 초안"}),
    )
    .await;
    let path = page["path"].as_str().unwrap().to_string();
    let made = app(
        &c,
        "app.to_task",
        json!({"from": {"kind": "note", "path": path}, "tasks": [
            {"title": "견적 보내기", "due": "2026-12-16"},
            {"title": "온보딩 초안", "assignee": "mina"},
        ]}),
    )
    .await;
    assert_eq!(titles(&made), ["견적 보내기", "온보딩 초안"]);
    assert_eq!(made["items"][0]["due"], "2026-12-16");
    assert_eq!(made["items"][1]["meta"]["assignee"], "mina");
    assert_eq!(
        made["items"][0]["meta"]["origin"],
        json!({"kind": "note", "key": path, "title": "Q1 계획 회의"})
    );

    let listed = app(&c, "app.made_from", json!({"kind": "note", "key": path})).await;
    assert_eq!(titles(&listed), ["온보딩 초안", "견적 보내기"]);
    let log = note(&c, "note.activity", json!({"path": path})).await;
    let made_rows: Vec<&Value> = log["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "task")
        .collect();
    assert_eq!(made_rows.len(), 2);
    assert_eq!(made_rows[0]["detail"]["ref"], made["items"][1]["ref"]);

    // 페이지를 옮겨도 서로를 찾는다
    let moved = note(
        &c,
        "note.move",
        json!({"path": path, "parent": top["path"]}),
    )
    .await;
    let new_path = moved["path"].as_str().unwrap();
    assert_ne!(new_path, path);
    let listed = app(
        &c,
        "app.made_from",
        json!({"kind": "note", "key": new_path}),
    )
    .await;
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);
    let r = made["items"][0]["ref"].clone();
    let d = app(&c, "app.item", json!({"ref": r})).await;
    assert_eq!(d["origin"]["key"], new_path);
    assert!(d["origin"].get("gone").is_none());

    // 지운 할 일은 목록에서 빠지고, 페이지를 지우면 원문이 없다고 알린다
    app(&c, "app.delete", json!({"ref": made["items"][1]["ref"]})).await;
    let listed = app(
        &c,
        "app.made_from",
        json!({"kind": "note", "key": new_path}),
    )
    .await;
    assert_eq!(titles(&listed), ["견적 보내기"]);
    note(&c, "note.delete", json!({"path": new_path})).await;
    let d = app(&c, "app.item", json!({"ref": r})).await;
    assert_eq!(d["origin"]["gone"], true);
}

#[tokio::test]
async fn nothing_is_made_when_one_draft_is_wrong() {
    let (_t, c) = setup().await;
    let page = note(&c, "note.create", json!({"title": "회의"})).await;
    let rpc = tting_task_manager_app::rpc(c.clone());
    for bad in [
        json!([{"title": "하나"}, {"title": "  "}]),
        json!([{"title": "하나"}, {"title": "둘", "assignee": "nobody"}]),
        json!([{"title": "하나", "due": "금요일"}]),
    ] {
        let r = rpc
            .call(
                "app.to_task",
                json!({"from": {"kind": "note", "path": page["path"]}, "tasks": bad}),
            )
            .await;
        assert!(r.is_err());
    }
    let r = rpc
        .call(
            "app.to_task",
            json!({"from": {"kind": "note", "path": "없는-페이지"}}),
        )
        .await;
    assert_eq!(r.unwrap_err().key(), Some("server.error.note_not_found"));
    let all = app(&c, "app.tasks", json!({})).await;
    assert!(all["items"].as_array().unwrap().is_empty());
}

/// 받은 메일 하나를 주는 memory 쪽 `memory.mail`. 돌려준 것을 들고 있는 동안만 붙어 있다.
fn memory(c: &Arc<Ctx>) -> Arc<Rpc> {
    let mut r = Rpc::new();
    r.handle(c, "memory.mail", |_c, a: Value| async move {
        Ok(json!({
            "id": a["id"], "kind": "mail", "title": "수요일까지 견적 부탁드립니다",
            "body": "안녕하세요. 견적서를 수요일까지 보내 주세요.", "account": "work_imap",
            "url": "https://mail.example.com/m/q1",
            "meta": {"from": {"email": "mina@partner.com", "name": "Mina Park"}},
        }))
    });
    let r = Arc::new(r);
    c.set_rpc(&r);
    r
}

#[tokio::test]
async fn mail_becomes_a_task_that_points_back_to_it() {
    let (_t, c) = setup().await;
    let _memory = memory(&c);
    let made = app(
        &c,
        "app.to_task",
        json!({"from": {"kind": "mail", "id": "m1"}, "tasks": [{"title": "견적 보내기", "assignee": "alex"}]}),
    )
    .await;
    let task = &made["items"][0];
    assert_eq!(task["title"], "견적 보내기");
    assert_eq!(task["body"], "안녕하세요. 견적서를 수요일까지 보내 주세요.");
    assert_eq!(task["url"], "https://mail.example.com/m/q1");
    assert_eq!(
        task["meta"]["origin"],
        json!({
            "kind": "mail", "key": "m1", "title": "수요일까지 견적 부탁드립니다",
            "from": "Mina Park <mina@partner.com>", "url": "https://mail.example.com/m/q1",
        })
    );
    let listed = app(&c, "app.made_from", json!({"kind": "mail", "key": "m1"})).await;
    assert_eq!(titles(&listed), ["견적 보내기"]);
    let other = app(&c, "app.made_from", json!({"kind": "mail", "key": "m2"})).await;
    assert!(other["items"].as_array().unwrap().is_empty());

    // 내용을 주지 않으면 메일 제목 그대로 하나
    let made = app(
        &c,
        "app.to_task",
        json!({"from": {"kind": "mail", "id": "m1"}}),
    )
    .await;
    assert_eq!(titles(&made), ["수요일까지 견적 부탁드립니다"]);
}
