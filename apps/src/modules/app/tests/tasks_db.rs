use serde_json::json;
use tting_task_manager_app::tasks::{self, NewTask};
use tting_task_manager_db::{DbFile, Op};

#[tokio::test]
async fn create_status_meta_roundtrip() {
    let pool = tting_task_manager_testkit::sqlite(DbFile::App).await;
    let t = tasks::create(
        &pool,
        NewTask {
            title: "광고 캐시 TTL 조정".into(),
            body: Some("token=xxxxxxxxxxxx".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t.status.as_deref(), Some("todo"));
    assert!(t.body.unwrap().contains("[REDACTED]"));
    let d = tasks::set_status(&pool, &t.id, "done").await.unwrap();
    assert!(d.done_at.is_some());
    let r = tasks::set_status(&pool, &t.id, "in_progress")
        .await
        .unwrap();
    assert!(r.done_at.is_none());
    tasks::set_meta(&pool, &t.id, "finish_ask", Some(json!({"at": "now"})))
        .await
        .unwrap();
    assert_eq!(
        tasks::get(&pool, &t.id).await.unwrap().meta["finish_ask"]["at"],
        "now"
    );
    tasks::set_meta(&pool, &t.id, "finish_ask", None)
        .await
        .unwrap();
    assert!(
        tasks::get(&pool, &t.id)
            .await
            .unwrap()
            .meta
            .get("finish_ask")
            .is_none()
    );
    assert!(tasks::set_status(&pool, &t.id, "nope").await.is_err());
}

#[tokio::test]
async fn item_writes_leave_outbox_rows() {
    let pool = tting_task_manager_testkit::sqlite(DbFile::App).await;
    let t = tasks::create(
        &pool,
        NewTask {
            title: "색인될 일".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::set_status(&pool, &t.id, "done").await.unwrap();
    assert_eq!(tasks::delete(&pool, &t.id).await.unwrap(), "deleted");
    let rows = pool.outbox_since(0, 10).await.unwrap();
    let ops: Vec<(&str, &str, Op)> = rows
        .iter()
        .map(|r| (r.table.as_str(), r.key.as_str(), r.op))
        .collect();
    assert_eq!(
        ops,
        [
            ("items", t.id.as_str(), Op::Upsert),
            ("items", t.id.as_str(), Op::Upsert),
            ("items", t.id.as_str(), Op::Delete),
        ]
    );
}

#[tokio::test]
async fn a_task_goes_into_a_workspace_named_with_hangul_and_a_space() {
    let pool = tting_task_manager_testkit::sqlite(DbFile::App).await;
    let t = tasks::create(
        &pool,
        NewTask {
            title: "로그인 문구 다듬기".into(),
            workspace: Some("우리 팀".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t.workspace, "우리 팀");
    for bad in ["", ".hidden", "a/b", "끝 ", "con"] {
        let made = tasks::create(
            &pool,
            NewTask {
                title: "x".into(),
                workspace: Some(bad.into()),
                ..Default::default()
            },
        )
        .await;
        assert!(made.is_err(), "{bad:?}");
    }
}
