//! outbox 회차 DB 시험 — 가짜 Linear·Slack 서버로 발송·직전 재확인 취소·허용목록 거부·보류.

use std::sync::{Arc, Mutex};

use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};
use tting_os_config::{Config, Paths};
use tting_os_db::Db;
use tting_os_db::sqlx;
use tting_os_outputs::{NewOutput, Outbox, enqueue, list};
use tting_os_runtime::Ctx;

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
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), log)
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
    let Some(pool) = tting_os_db::testing_db(Db::App).await else {
        return;
    };
    let (base, log) = mock().await;
    // SAFETY: 이 시험 파일 안에서만 쓰는 환경 변수.
    unsafe {
        std::env::set_var("TTING_OS_LINEAR_API_URL", format!("{base}/graphql"));
        std::env::set_var("TTING_OS_SLACK_API_URL", format!("{base}/slack"));
    }
    let home = tempfile::tempdir().unwrap();
    let mut cfg: Config = tting_os_config::parse(
        "accounts:\n  work_slack: {source: slack}\n  work_linear: {source: linear}\n",
    )
    .unwrap();
    cfg.outputs.slack_dm_user = Some("U_ME".into());
    let paths = Paths::at(home.path(), home.path());

    // 꺼져 있으면 아무것도 안 보낸다.
    let ctx = Ctx::for_test(paths.clone(), cfg.clone(), Some(pool.clone()), None, None);
    enqueue(&pool, &out("slack_dm", json!({"text": "hi"}), "k1"))
        .await
        .unwrap();
    let ob = Outbox::new();
    assert_eq!(ob.tick(&ctx).await.unwrap(), 0);
    assert!(log.lock().unwrap().is_empty());

    cfg.outputs.enabled = true;
    let ctx = Ctx::for_test(paths, cfg, Some(pool.clone()), None, None);
    for (k, v) in [
        ("accounts/work_slack/token", "xoxb-test"),
        ("accounts/work_linear/token", "lin_api_test"),
    ] {
        ctx.secrets
            .set(
                &tting_os_secrets::SecretKey::parse(k).unwrap(),
                tting_os_secrets::SecretString::new(v),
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

    let sent = ob.tick(&ctx).await.unwrap();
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
    let states: Vec<String> = sqlx::query_scalar("SELECT state FROM outputs ORDER BY created_at")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(states.len(), 6);
}
