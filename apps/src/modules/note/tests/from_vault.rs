//! 예전 vault `note/` 페이지를 처음 열 때 `~/.tting/note/` 로 옮겨 온다.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::TestCtx;

async fn ok(c: &Arc<Ctx>, m: &str, a: Value) -> Value {
    tting_task_manager_note::rpc(c.clone())
        .call(m, a)
        .await
        .unwrap_or_else(|e| panic!("{m}: {e:?}"))
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn page(dir: &Path, title: &str, order: i64) {
    write(
        &dir.join("page.md"),
        &format!(
            "---\ntitle: {title}\nupdated: 2026-12-01T09:00:00+09:00\norder: {order}\n---\n{title} 본문\n"
        ),
    );
}

fn paths(items: &Value) -> Vec<(String, String)> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["path"].as_str().unwrap().into(),
                n["title"].as_str().unwrap().into(),
            )
        })
        .collect()
}

#[tokio::test]
async fn pages_move_out_of_every_vault_without_overwriting() {
    // personal 이 이름순으로 앞이지만 기본 vault 인 work 가 먼저 옮겨져 원래 이름을 갖는다.
    let t = TestCtx::new("vaults: {personal: {}, work: {default: true}}");
    let c = t.ctx.clone();
    let root = c.paths.home.join("note");
    let work = c.paths.vault_dir("work");
    let personal = c.paths.vault_dir("personal");

    page(&root.join("plan"), "이미 있던 페이지", 1);
    page(&work.join("note/plan"), "계획", 1);
    page(&work.join("note/plan/q1"), "1분기", 1);
    write(&work.join("note/plan/img-a.png"), "png");
    page(&work.join("note/.trash/20261210090000-q2"), "2분기", 2);
    write(
        &work.join("note/.trash/20261210090000-q2/.deleted.json"),
        r#"{"path":"plan/q2","deleted_at":"2026-12-10T18:00:00+09:00"}"#,
    );
    page(
        &work.join("note/.trash/20261201000000-old"),
        "예전에 지운 것",
        1,
    );
    write(
        &work.join("index.json"),
        r#"{"name":"work","categories":[{"id":"episodic","path":"episodic"},{"id":"note","path":"note"}]}"#,
    );
    page(&personal.join("note/plan"), "개인 계획", 2);
    page(&personal.join("note/diary"), "일기", 1);

    let tree = ok(&c, "note.tree", json!({})).await;
    assert_eq!(
        paths(&tree["items"]),
        vec![
            ("plan".into(), "이미 있던 페이지".into()),
            ("plan-2".into(), "계획".into()),
            ("diary".into(), "일기".into()),
            ("plan-3".into(), "개인 계획".into()),
        ]
    );
    assert_eq!(
        paths(&tree["items"][1]["children"]),
        vec![("plan-2/q1".into(), "1분기".into())]
    );
    assert_eq!(
        std::fs::read_to_string(root.join("plan/page.md")).unwrap(),
        "---\ntitle: 이미 있던 페이지\nupdated: 2026-12-01T09:00:00+09:00\norder: 1\n---\n이미 있던 페이지 본문\n",
        "이미 있던 페이지는 그대로"
    );
    let moved = ok(&c, "note.get", json!({"path": "plan-2"})).await;
    assert_eq!(moved["body"], "계획 본문\n");
    assert_eq!(moved["updated"], "2026-12-01T09:00:00+09:00");
    let img = ok(
        &c,
        "note.image",
        json!({"path": "plan-2", "src": "img-a.png"}),
    )
    .await;
    assert_eq!(img["url"], "data:image/png;base64,cG5n");

    // 옛 폴더는 이름만 바뀌어 그대로 남는다.
    assert!(!work.join("note").exists() && !personal.join("note").exists());
    assert_eq!(
        std::fs::read_to_string(work.join("note.moved/plan/page.md")).unwrap(),
        "---\ntitle: 계획\nupdated: 2026-12-01T09:00:00+09:00\norder: 1\n---\n계획 본문\n"
    );
    assert!(work.join("note.moved/plan/img-a.png").is_file());
    assert!(personal.join("note.moved/diary/page.md").is_file());
    let idx: Value =
        serde_json::from_str(&std::fs::read_to_string(work.join("index.json")).unwrap()).unwrap();
    assert_eq!(
        idx["categories"],
        json!([{"id": "episodic", "path": "episodic"}])
    );
    assert!(!root.join(".from-vault").exists());

    let trash = ok(&c, "note.trash", json!({})).await;
    let by_title = |title: &str| {
        trash["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["title"] == title)
            .unwrap()
            .clone()
    };
    assert_eq!(by_title("2분기")["path"], "plan-2/q2");
    assert_eq!(by_title("예전에 지운 것")["path"], "old");
    let id = by_title("2분기")["id"].as_str().unwrap().to_string();
    let r = ok(&c, "note.restore", json!({"id": id})).await;
    assert_eq!(r, json!({"path": "plan-2/q2", "to_top": false}));

    // 옮긴 뒤 새로 만든 페이지는 Note 뿌리에만 생긴다.
    ok(&c, "note.create", json!({"title": "새 페이지"})).await;
    assert!(root.join("새-페이지/page.md").is_file());
    assert!(!work.join("note").exists());
}

#[tokio::test]
async fn second_move_keeps_first_backup() {
    let t = TestCtx::new("vaults: {work: {default: true}}");
    let c = t.ctx.clone();
    let work = c.paths.vault_dir("work");
    page(&work.join("note.moved/old"), "지난번에 옮긴 것", 1);
    page(&work.join("note/new"), "새로 생긴 것", 1);

    let tree = ok(&c, "note.tree", json!({})).await;
    assert_eq!(
        paths(&tree["items"]),
        vec![("new".into(), "새로 생긴 것".into())]
    );
    assert!(work.join("note.moved/old/page.md").is_file());
    assert!(work.join("note.moved-2/new/page.md").is_file());
}
