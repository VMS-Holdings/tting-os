//! note.* — vault `note/` 페이지 폴더를 만들고 고치고 옮기고 지운다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_os_runtime::Ctx;
use tting_os_testkit::TestCtx;

async fn call(c: &Arc<Ctx>, m: &str, a: Value) -> Result<Value, tting_os_base::AppError> {
    tting_os_vault::rpc(c.clone()).call(m, a).await
}

async fn ok(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    call(c, m, a).await.unwrap_or_else(|e| panic!("{m}: {e:?}"))
}

async fn setup() -> (TestCtx, Arc<Ctx>) {
    let t = TestCtx::new("{}");
    let c = t.ctx.clone();
    ok(&c, "vault.save", json!({"name": "work"})).await;
    (t, c)
}

fn titles(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["title"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn create_save_tree() {
    let (_t, c) = setup().await;
    let root = c.paths.vault_dir("work").join("note");

    let a = ok(&c, "note.create", json!({"title": "회의 노트"})).await;
    assert_eq!(a["path"], "회의-노트");
    assert!(root.join("회의-노트/page.md").is_file());
    let idx: Value = serde_json::from_str(
        &std::fs::read_to_string(c.paths.vault_dir("work").join("index.json")).unwrap(),
    )
    .unwrap();
    assert!(
        idx["categories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == "note")
    );

    let child = ok(
        &c,
        "note.create",
        json!({"parent": "회의-노트", "title": "12월", "body": "첫 줄"}),
    )
    .await;
    assert_eq!(child["path"], "회의-노트/12월");
    assert_eq!(child["body"], "첫 줄");
    let again = ok(&c, "note.create", json!({"title": "회의 노트"})).await;
    assert_eq!(again["path"], "회의-노트-2");

    let page = ok(&c, "note.get", json!({"path": "회의-노트/12월"})).await;
    let saved = ok(
        &c,
        "note.save",
        json!({"path": "회의-노트/12월", "title": "12월 회의", "body": "# 안건\n- 하나", "revision": page["revision"]}),
    )
    .await;
    assert_ne!(saved["revision"], page["revision"]);
    let stale = call(
        &c,
        "note.save",
        json!({"path": "회의-노트/12월", "body": "x", "revision": page["revision"]}),
    )
    .await
    .unwrap_err();
    assert_eq!(stale.key(), Some("server.error.note_changed"));
    let page = ok(&c, "note.get", json!({"path": "회의-노트/12월"})).await;
    assert_eq!(page["title"], "12월 회의");
    assert_eq!(page["body"], "# 안건\n- 하나");

    let tree = ok(&c, "note.tree", json!({})).await;
    assert_eq!(tree["vault"], "work");
    assert_eq!(titles(&tree["items"]), vec!["회의 노트", "회의 노트"]);
    assert_eq!(titles(&tree["items"][0]["children"]), vec!["12월 회의"]);

    let bad = call(&c, "note.get", json!({"path": "../x"}))
        .await
        .unwrap_err();
    assert_eq!(bad.key(), Some("server.error.note_bad_path"));
    let missing = call(&c, "note.get", json!({"path": "없음"}))
        .await
        .unwrap_err();
    assert_eq!(missing.key(), Some("server.error.note_not_found"));
}

#[tokio::test]
async fn move_reorder_delete() {
    let (_t, c) = setup().await;
    for t in ["a", "b", "c"] {
        ok(&c, "note.create", json!({"title": t})).await;
    }
    ok(&c, "note.move", json!({"path": "c", "before": "a"})).await;
    let tree = ok(&c, "note.tree", json!({})).await;
    assert_eq!(titles(&tree["items"]), vec!["c", "a", "b"]);

    let moved = ok(&c, "note.move", json!({"path": "b", "parent": "a"})).await;
    assert_eq!(moved["path"], "a/b");
    let into_self = call(&c, "note.move", json!({"path": "a", "parent": "a/b"}))
        .await
        .unwrap_err();
    assert_eq!(into_self.key(), Some("server.error.note_move_into_self"));

    ok(&c, "note.delete", json!({"path": "a"})).await;
    let tree = ok(&c, "note.tree", json!({})).await;
    assert_eq!(titles(&tree["items"]), vec!["c"]);
    let trash = c.paths.vault_dir("work").join("note/.trash");
    let kept: Vec<_> = std::fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    assert!(
        kept[0].path().join("b/page.md").is_file(),
        "하위 페이지도 같이 휴지통으로"
    );
}

#[tokio::test]
async fn images() {
    let (_t, c) = setup().await;
    ok(&c, "note.create", json!({"title": "p"})).await;
    ok(&c, "note.create", json!({"parent": "p", "title": "q"})).await;
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    let up = ok(
        &c,
        "note.add_image",
        json!({"path": "p", "mime": "image/png", "data": png}),
    )
    .await;
    let src = up["src"].as_str().unwrap();
    assert!(src.starts_with("img-") && src.ends_with(".png"));
    let img = ok(&c, "note.image", json!({"path": "p", "src": src})).await;
    assert_eq!(img["url"], format!("data:image/png;base64,{png}"));
    let from_child = ok(
        &c,
        "note.image",
        json!({"path": "p/q", "src": format!("../{src}")}),
    )
    .await;
    assert_eq!(from_child["url"], img["url"]);

    let svg = call(
        &c,
        "note.add_image",
        json!({"path": "p", "mime": "image/svg+xml", "data": png}),
    )
    .await
    .unwrap_err();
    assert_eq!(svg.key(), Some("server.error.note_bad_image"));
    let escape = call(
        &c,
        "note.image",
        json!({"path": "p", "src": "../../index.json"}),
    )
    .await
    .unwrap_err();
    assert_eq!(escape.key(), Some("server.error.note_bad_path"));
}

#[tokio::test]
async fn trash_restore_purge_empty() {
    let (_t, c) = setup().await;
    ok(&c, "note.create", json!({"title": "plan"})).await;
    ok(&c, "note.create", json!({"parent": "plan", "title": "q1"})).await;
    ok(
        &c,
        "note.create",
        json!({"parent": "plan/q1", "title": "jan"}),
    )
    .await;
    ok(&c, "note.create", json!({"title": "other"})).await;

    ok(&c, "note.delete", json!({"path": "plan/q1"})).await;
    let t = ok(&c, "note.trash", json!({})).await;
    let item = &t["items"][0];
    assert_eq!(item["title"], "q1");
    assert_eq!(item["path"], "plan/q1");
    assert_eq!(item["pages"], 2);
    assert!(item["deleted_at"].as_str().is_some());

    let id = item["id"].as_str().unwrap().to_string();
    let r = ok(&c, "note.restore", json!({"id": id})).await;
    assert_eq!(r, json!({"path": "plan/q1", "to_top": false}));
    let page = ok(&c, "note.get", json!({"path": "plan/q1/jan"})).await;
    assert_eq!(page["title"], "jan");
    assert!(
        !c.paths
            .vault_dir("work")
            .join("note/plan/q1/.deleted.json")
            .exists()
    );
    assert_eq!(ok(&c, "note.trash", json!({})).await["items"], json!([]));

    // 부모가 없어졌으면 맨 위로, 같은 이름이 있으면 새 이름으로
    ok(&c, "note.delete", json!({"path": "plan/q1"})).await;
    ok(&c, "note.delete", json!({"path": "plan"})).await;
    ok(&c, "note.create", json!({"title": "q1"})).await;
    let items = ok(&c, "note.trash", json!({})).await["items"].clone();
    let q1 = items
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["path"] == "plan/q1")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = ok(&c, "note.restore", json!({"id": q1})).await;
    assert_eq!(r, json!({"path": "q1-2", "to_top": true}));
    let tree = ok(&c, "note.tree", json!({})).await;
    assert_eq!(titles(&tree["items"]), vec!["other", "q1", "q1"]);

    let left = ok(&c, "note.trash", json!({})).await["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let e = call(&c, "note.restore", json!({"id": "../x"}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.note_not_found"));
    ok(&c, "note.purge", json!({"id": left})).await;
    assert_eq!(ok(&c, "note.trash", json!({})).await["items"], json!([]));

    ok(&c, "note.delete", json!({"path": "other"})).await;
    ok(&c, "note.delete", json!({"path": "q1"})).await;
    assert_eq!(
        ok(&c, "note.empty_trash", json!({})).await,
        json!({"removed": 2})
    );
    assert_eq!(ok(&c, "note.trash", json!({})).await["items"], json!([]));
}

fn actions(v: &Value) -> Vec<(String, String, Value)> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|e| {
            (
                e["action"].as_str().unwrap().to_string(),
                e["actor"].as_str().unwrap().to_string(),
                e["origin"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn activity_follows_the_page_through_moves_and_the_trash() {
    let t = TestCtx::sqlite("{}").await;
    let c = t.ctx.clone();
    ok(&c, "vault.save", json!({"name": "work"})).await;
    let via = json!({"plugin": "folders", "origin": "process"});
    ok(&c, "note.create", json!({"title": "plan"})).await;
    ok(
        &c,
        "note.create",
        json!({"title": "q1", "parent": "plan", "_via": via}),
    )
    .await;
    ok(&c, "note.save", json!({"path": "plan/q1", "body": "a"})).await;
    ok(&c, "note.save", json!({"path": "plan/q1", "title": "Q1"})).await;
    ok(&c, "note.create", json!({"title": "archive"})).await;
    ok(
        &c,
        "note.move",
        json!({"path": "plan", "parent": "archive"}),
    )
    .await;

    let a = ok(&c, "note.activity", json!({"path": "archive/plan/q1"})).await;
    let row = |a: &str, who: &str, o: Value| (a.to_string(), who.to_string(), o);
    assert_eq!(
        actions(&a),
        vec![
            row("create", "plugin:folders", json!("process")),
            row("save", "app", Value::Null),
        ]
    );
    assert_eq!(
        a["items"][0]["detail"],
        json!({"fields": ["body", "title"]})
    );
    let plan = ok(&c, "note.activity", json!({"path": "archive/plan"})).await;
    assert_eq!(plan["items"][0]["action"], "move");
    assert_eq!(
        plan["items"][0]["detail"],
        json!({"from": "plan", "to": "archive/plan"})
    );

    ok(&c, "note.delete", json!({"path": "archive/plan"})).await;
    let gone = ok(&c, "note.activity", json!({"path": "archive/plan/q1"})).await;
    assert!(gone["items"].as_array().unwrap().is_empty());
    let id = ok(&c, "note.trash", json!({})).await["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let back = ok(&c, "note.restore", json!({"id": id, "_via": via})).await;
    let q1 = format!("{}/q1", back["path"].as_str().unwrap());
    let a = ok(&c, "note.activity", json!({"path": q1})).await;
    assert_eq!(a["items"].as_array().unwrap().len(), 2);
    let plan = ok(&c, "note.activity", json!({"path": back["path"]})).await;
    assert_eq!(
        actions(&plan).last().unwrap(),
        &row("restore", "plugin:folders", json!("process"))
    );

    ok(&c, "note.delete", json!({"path": "archive"})).await;
    assert_eq!(
        ok(&c, "note.empty_trash", json!({})).await,
        json!({"removed": 1})
    );
    let left: i64 = c
        .app_sqlite()
        .unwrap()
        .read(|c| {
            tting_os_db::scalar(
                c,
                "SELECT count(*) FROM note_activity WHERE action = 'purge'",
                [],
            )
        })
        .await
        .unwrap();
    assert_eq!(left, 1);
}
