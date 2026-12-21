//! 지운 할 일은 되돌리기로 살아난다.

use serde_json::json;
use tting_task_manager_testkit::TestCtx;

#[tokio::test]
async fn undo_brings_a_deleted_task_back() {
    let t = TestCtx::sqlite("{}").await;
    let rpc = tting_task_manager_app::rpc(t.ctx.clone());
    let made = rpc
        .call("app.capture", json!({"title": "캐시 점검"}))
        .await
        .unwrap();
    let r = json!({"ref": made["ref"]});
    rpc.call(
        "app.move",
        json!({"ref": made["ref"], "status": "in_review"}),
    )
    .await
    .unwrap();
    rpc.call("app.delete", r.clone()).await.unwrap();
    assert!(rpc.call("app.item", r.clone()).await.is_err());
    assert!(rpc.call("app.delete", r.clone()).await.is_err());

    let back = rpc.call("app.undo", r.clone()).await.unwrap();
    assert_eq!(back["title"], "캐시 점검");
    assert_eq!(back["status"], "in_review");
    let listed = rpc.call("app.tasks", json!({})).await.unwrap();
    assert_eq!(listed["items"].as_array().unwrap().len(), 1);
    assert!(rpc.call("app.undo", r).await.is_err(), "되돌릴 것이 없다");
}
