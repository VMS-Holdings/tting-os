//! outbox 회차 DB 시험 — 가짜 Linear·Slack 서버로 발송·직전 재확인 취소·허용목록 거부·보류.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_task_manager_outputs::{NewOutput, Outbox, enqueue, list, stuck_queued};
use tting_task_manager_testkit::TestCtx;

type Log = Arc<Mutex<Vec<Value>>>;

async fn mock() -> (String, Log) {
    let log: Log = Arc::default();
    let l1 = log.clone();
    let l2 = log.clone();
    let app = Router::new()
        .route(
            "/graphql",
            post(move |Json(b): Json<Value>| {
                let l = l1.clone();
                async move {
                    l.lock().unwrap().push(b.clone());
                    let q = b["query"].as_str().unwrap_or_default();
                    let closed = b["variables"]["id"] == "CLOSED-1";
                    let v = if q.contains("issue(id") {
                        json!({"data": {"issue": {"id": "uuid-1", "identifier": b["variables"]["id"],
                            "state": {"name": if closed {"Done"} else {"Todo"}, "type": if closed {"completed"} else {"unstarted"}},
                            "team": {"states": {"nodes": [{"id":"s-rev","name":"In Review","type":"started"},{"id":"s-done","name":"Done","type":"completed"}]}}}}})
                    } else if q.contains("commentCreate") {
                        json!({"data": {"commentCreate": {"success": true, "comment": {"id": "c1", "url": "u"}}}})
                    } else if q.contains("issueUpdate") {
                        json!({"data": {"issueUpdate": {"success": true, "issue": {"id": "uuid-1"}}}})
                    } else {
                        json!({"errors": [{"message": "unexpected"}]})
                    };
                    Json(v)
                }
            }),
        )
        .route(
            "/slack/chat.postMessage",
            post(move |Json(b): Json<Value>| {
                let l = l2.clone();
                async move {
                    l.lock().unwrap().push(b);
                    Json(json!({"ok": true, "channel": "D1", "ts": "1.0"}))
                }
            }),
        );
    (tting_task_manager_testkit::serve(app).await, log)
}

fn out(kind: &str, payload: Value, key: &str) -> NewOutput {
    NewOutput {
        target: if kind == "slack_dm" {
            "slack".into()
        } else {
            "linear".into()
        },
        kind: kind.into(),
        task_id: None,
        run_id: None,
        account: None,
        payload,
        idempotency_key: key.into(),
        held: false,
    }
}

#[tokio::test]
async fn outbox_round() {
    let (base, log) = mock().await;
    // SAFETY: 이 시험 파일 안에서만 쓰는 환경 변수.
    unsafe {
        std::env::set_var(
            "TTING_TASK_MANAGER_LINEAR_API_URL",
            format!("{base}/graphql"),
        );
        std::env::set_var("TTING_TASK_MANAGER_SLACK_API_URL", format!("{base}/slack"));
    }
    let cfg = |enabled: bool| {
        format!(
            "accounts:\n  work_slack: {{source: slack}}\n  work_linear: {{source: linear}}\noutputs:\n  enabled: {enabled}\n  slack_dm_user: U_ME\n"
        )
    };
    // 꺼져 있으면 아무것도 안 보낸다.
    let off = TestCtx::sqlite(&cfg(false)).await;
    let ctx = &off.ctx;
    enqueue(
        ctx.app_sqlite().unwrap(),
        &out("slack_dm", json!({"text": "hi"}), "k1"),
    )
    .await
    .unwrap();
    let ob = Outbox::new();
    assert_eq!(ob.tick(ctx).await.unwrap(), 0);
    assert!(log.lock().unwrap().is_empty());

    let on = TestCtx::sqlite(&cfg(true)).await;
    let ctx = &on.ctx;
    let pool = ctx.app_sqlite().unwrap().clone();
    for (k, v) in [
        ("accounts/work_slack/token", "xoxb-test"),
        ("accounts/work_linear/token", "lin_api_test"),
    ] {
        ctx.secrets
            .set(
                &tting_task_manager_secrets::SecretKey::parse(k).unwrap(),
                tting_task_manager_secrets::SecretString::new(v),
            )
            .await
            .unwrap();
    }
    // 같은 키는 한 번만
    let a = enqueue(&pool, &out("slack_dm", json!({"text": "hi"}), "k1"))
        .await
        .unwrap();
    let b = enqueue(&pool, &out("slack_dm", json!({"text": "hi"}), "k1"))
        .await
        .unwrap();
    assert_eq!(a, b);
    enqueue(
        &pool,
        &out(
            "linear_comment",
            json!({"issue_id": "OPEN-1", "body": "진행 중"}),
            "k2",
        ),
    )
    .await
    .unwrap();
    enqueue(
        &pool,
        &out(
            "linear_comment",
            json!({"issue_id": "CLOSED-1", "body": "늦음"}),
            "k3",
        ),
    )
    .await
    .unwrap();
    enqueue(
        &pool,
        &out(
            "linear_state",
            json!({"issue_id": "OPEN-1", "state": "review"}),
            "k4",
        ),
    )
    .await
    .unwrap();
    // 허용목록 밖 (DB CHECK 를 피하려 linear 대상의 모르는 kind)
    enqueue(
        &pool,
        &out("linear_delete", json!({"issue_id": "OPEN-1"}), "k5"),
    )
    .await
    .unwrap();

    let sent = ob.tick(ctx).await.unwrap();
    assert_eq!(sent, 3, "slack_dm · comment(open) · state");
    let rows = list(&pool, None, 100).await.unwrap();
    let st = |k: &str| {
        rows.iter()
            .find(|r| r.idempotency_key == k)
            .unwrap()
            .state
            .clone()
    };
    assert_eq!(st("k1"), "sent");
    assert_eq!(st("k2"), "sent");
    assert_eq!(st("k3"), "canceled");
    assert_eq!(st("k4"), "sent");
    assert_eq!(st("k5"), "failed");
    // 취소 알림 DM 이 적재됐다.
    let notice = rows
        .iter()
        .find(|r| r.idempotency_key.starts_with("canceled-notice:"))
        .expect("취소 알림");
    assert_eq!(notice.state, "queued");
    // Slack 은 본인 DM 으로만.
    {
        let l = log.lock().unwrap();
        let dm = l.iter().find(|b| b.get("channel").is_some()).unwrap();
        assert_eq!(dm["channel"], "U_ME");
    }
    let n: i64 = pool
        .read(|c| tting_task_manager_db::scalar(c, "SELECT count(*) FROM outputs", []))
        .await
        .unwrap();
    assert_eq!(n, 6);
}

#[tokio::test]
async fn waiting_for_the_switch_is_not_stuck() {
    let t = TestCtx::sqlite("outputs:\n  enabled: false\n").await;
    let ctx = &t.ctx;
    let switch = |on: bool| {
        let file = ctx.paths.config_file();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, format!("outputs:\n  enabled: {on}\n")).unwrap();
        ctx.reload_config().unwrap();
    };
    let pool = ctx.app_sqlite().unwrap();
    // 이 루프가 집지 않는 대상이라 켜도 queued 로 남는다
    let mut waiting = out("teams_send", json!({"text": "hi"}), "w1");
    waiting.target = "teams".into();
    enqueue(pool, &waiting).await.unwrap();
    pool.write(|tx| {
        tting_task_manager_db::exec(
            tx,
            "UPDATE outputs SET created_at = created_at - 3600000",
            [],
        )
    })
    .await
    .unwrap();

    let ob = Outbox::new();
    ob.tick(ctx).await.unwrap();
    assert_eq!(stuck_queued(ctx).await.unwrap(), 0, "꺼져 있다");
    switch(true);
    assert_eq!(
        stuck_queued(ctx).await.unwrap(),
        0,
        "아직 한 회차도 안 돌았다"
    );
    ob.tick(ctx).await.unwrap();
    assert_eq!(stuck_queued(ctx).await.unwrap(), 0, "막 켰다");

    let ago = |min: u64| SystemTime::now() - Duration::from_secs(min * 60);
    *ctx.sending_since.lock().unwrap() = Some(ago(11));
    ob.tick(ctx).await.unwrap();
    assert_eq!(stuck_queued(ctx).await.unwrap(), 1, "11분째 못 보냈다");

    switch(false);
    assert_eq!(stuck_queued(ctx).await.unwrap(), 0);
    ob.tick(ctx).await.unwrap();
    switch(true);
    ob.tick(ctx).await.unwrap();
    assert_eq!(
        stuck_queued(ctx).await.unwrap(),
        0,
        "다시 켜면 처음부터 센다"
    );
}
