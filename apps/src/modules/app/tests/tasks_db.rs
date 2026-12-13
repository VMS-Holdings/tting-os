use serde_json::json;
use tting_os_app::tasks::{self, NewTask};
use tting_os_db::Db;

#[tokio::test]
async fn create_status_meta_roundtrip() {
    let Some(pool) = tting_os_db::testing_db(Db::App).await else {
        return;
    };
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
