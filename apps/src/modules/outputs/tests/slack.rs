//! Slack 으로 보낼 글: 쌓기 → 화면에서 확인 → 내 이름으로 보내기. 확인 없이는 나가지 않고, 두 번 나가지 않는다.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::HeaderMap;
use axum::routing::post;
use serde_json::{Value, json};
use tting_task_manager_mcp::fake::FakeHttp;
use tting_task_manager_outputs::testing::{SlackMessage, queue_slack, release_slack};
use tting_task_manager_outputs::{Outbox, get, waiting_messages};
use tting_task_manager_secrets::{SecretKey, SecretString};
use tting_task_manager_testkit::{TestCtx, serve};

fn config(write: bool) -> String {
    format!("accounts:\n  work_slack: {{source: slack, write: {write}}}\n")
}

async fn rig(write: bool) -> TestCtx {
    let t = TestCtx::sqlite(&config(write)).await;
    let key = SecretKey::parse("accounts/work_slack/token").unwrap();
    let token = SecretString::new("test-token");
    t.ctx.secrets.set(&key, token).await.unwrap();
    t
}

fn acme() -> FakeHttp {
    let ada = json!({"id": "U0000000001", "name": "ada", "profile": {"display_name": "Ada"}});
    let release = json!({"id": "C0000000001", "name": "release"});
    FakeHttp::default()
        .route(
            "GET",
            "users.conversations",
            json!({"ok": true, "channels": [release]}),
        )
        .route("GET", "users.list", json!({"ok": true, "members": [ada]}))
        .route("GET", "users.info", json!({"ok": true, "user": ada}))
}

async fn queue(t: &TestCtx, to: &str, text: &str) -> (String, String) {
    let m = SlackMessage {
        to,
        text,
        ..Default::default()
    };
    queue_slack(&t.ctx, &acme(), m).await.unwrap()
}

async fn settled(t: &TestCtx, id: &str) -> String {
    for _ in 0..500 {
        let s = get(t.ctx.app_sqlite().unwrap(), id).await.unwrap().state;
        if s != "sending" {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("still sending");
}

#[tokio::test]
async fn goes_out_as_me_only_after_the_user_confirms() {
    let answer = Arc::new(Mutex::new(
        json!({"ok": true, "channel": "C0000000001", "ts": "1.0"}).to_string(),
    ));
    let sent: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let (a, s) = (answer.clone(), sent.clone());
    let send = move |headers: HeaderMap, body: String| {
        let auth = headers["authorization"].to_str().unwrap().to_string();
        s.lock()
            .unwrap()
            .push((auth, serde_json::from_str(&body).unwrap()));
        let answer = a.lock().unwrap().clone();
        async move { answer }
    };
    let base = serve(Router::new().route("/chat.postMessage", post(send))).await;
    // SAFETY: 이 시험 파일에서 보내는 시험은 이것 하나다.
    unsafe { std::env::set_var("TTING_TASK_MANAGER_SLACK_API_URL", &base) };

    let t = rig(true).await;
    let link = "https://acme.slack.com/archives/C0000000001/p1700000000000100";
    let (id, room) = queue(&t, link, " <@U0000000001> 나갔어요 ").await;
    assert_eq!(room, "#release");
    assert_eq!(
        queue(&t, link, "<@U0000000001> 나갔어요").await.0,
        id,
        "같은 글을 두 번 쌓지 않는다"
    );
    assert_eq!(Outbox::new().tick(&t.ctx).await.unwrap(), 0);
    assert!(sent.lock().unwrap().is_empty());
    let w = waiting_messages(&t.ctx).await.unwrap();
    assert_eq!(w.len(), 1);
    assert_eq!(
        (
            w[0].service.as_str(),
            w[0].room.as_str(),
            w[0].text.as_str()
        ),
        ("slack", "#release", "@Ada 나갔어요"),
        "화면에는 이름으로 보인다"
    );

    release_slack(&t.ctx, &id, false).await.unwrap();
    assert_eq!(settled(&t, &id).await, "sent");
    let body = json!({"channel": "C0000000001", "text": "<@U0000000001> 나갔어요", "thread_ts": "1700000000.000100"});
    assert_eq!(
        *sent.lock().unwrap(),
        [("Bearer test-token".to_string(), body)]
    );
    assert_eq!(
        release_slack(&t.ctx, &id, false).await.unwrap_err().code(),
        "conflict"
    );

    // 답글이 아니면 `thread_ts` 를 싣지 않는다. 사람 이름이면 그 사람에게 간다
    *answer.lock().unwrap() = json!({"ok": false, "error": "is_archived"}).to_string();
    let (id, room) = queue(&t, "@ada", "확인했어요").await;
    assert_eq!(room, "@Ada");
    release_slack(&t.ctx, &id, false).await.unwrap();
    assert_eq!(
        settled(&t, &id).await,
        "held",
        "안 나간 것은 다시 보낼 수 있다"
    );
    let body = json!({"channel": "U0000000001", "text": "확인했어요"});
    assert_eq!(sent.lock().unwrap().last().unwrap().1, body);
    let w = waiting_messages(&t.ctx).await.unwrap();
    let why = w[0].error.as_ref().unwrap()["message"].as_str().unwrap();
    assert!(why.contains("is_archived"), "{why}");

    *answer.lock().unwrap() = "<html>502</html>".into();
    release_slack(&t.ctx, &id, false).await.unwrap();
    assert_eq!(settled(&t, &id).await, "failed");
    assert!(waiting_messages(&t.ctx).await.unwrap()[0].uncertain);
    assert_eq!(
        release_slack(&t.ctx, &id, false).await.unwrap_err().code(),
        "conflict",
        "나갔는지 모르면 다시 보내지 않는다"
    );
}

#[tokio::test]
async fn needs_the_connection_the_switch_and_a_person() {
    let m = || SlackMessage {
        to: "#release",
        text: "안녕",
        ..Default::default()
    };
    let off = rig(false).await;
    let e = queue_slack(&off.ctx, &acme(), m()).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.slack_write_off"));
    let none = TestCtx::sqlite("{}").await;
    let e = queue_slack(&none.ctx, &acme(), m()).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.account_not_connected"));

    let t = rig(true).await;
    let (id, _) = queue(&t, "#release", "안녕").await;
    let e = release_slack(&t.ctx, &id, true).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.screen_only"));
    let long = "가".repeat(4_001);
    let e = queue_slack(&t.ctx, &acme(), SlackMessage { text: &long, ..m() }).await;
    assert_eq!(e.unwrap_err().code(), "invalid");
    let text = "password: not-a-real-one";
    let e = queue_slack(&t.ctx, &acme(), SlackMessage { text, ..m() }).await;
    assert_eq!(
        e.unwrap_err().key(),
        Some("server.error.message_has_secret")
    );
}
