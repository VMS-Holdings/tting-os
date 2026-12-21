//! Figma 댓글: 쌓기 → 화면에서 확인 → 내 이름으로 달기. 확인 없이는 달리지 않고, 두 번 달리지 않는다.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use serde_json::{Value, json};
use tting_task_manager_mcp::fake::FakeHttp;
use tting_task_manager_outputs::testing::{FigmaNote, queue_figma, release_figma};
use tting_task_manager_outputs::{get, waiting_messages};
use tting_task_manager_secrets::{SecretKey, SecretString};
use tting_task_manager_testkit::{TestCtx, serve};

const KEY: &str = "AbCdEfGhIjKlMnOpQrStUv";
const TOKEN: &str =
    r#"{"access_token": "test-token", "provider": "figma", "method": "personal_token"}"#;

async fn rig(write: bool) -> TestCtx {
    let t = TestCtx::sqlite(&format!(
        "accounts:\n  work_figma: {{source: figma, write: {write}}}\n"
    ))
    .await;
    let key = SecretKey::parse("accounts/work_figma/oauth").unwrap();
    let token = SecretString::new(TOKEN);
    t.ctx.secrets.set(&key, token).await.unwrap();
    t
}

fn home() -> FakeHttp {
    let c = |id: &str, parent: &str, by: &str| json!({"id": id, "parent_id": parent, "user": {"id": by, "handle": by}, "message": "글"});
    FakeHttp::default()
        .route(
            "GET",
            "/meta",
            json!({"file": {"name": "Home", "version": "7"}}),
        )
        .route(
            "GET",
            "/comments",
            json!({"comments": [c("11", "", "Ada"), c("12", "11", "Bob")]}),
        )
        .route(
            "GET",
            "/nodes?ids=9%3A9",
            json!({"version": "7", "nodes": {"9:9": null}}),
        )
        .route(
            "GET",
            "/nodes?",
            json!({"version": "7", "nodes": {"1:2": {"document": {"name": "Login"}}}}),
        )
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
async fn posted_as_me_only_after_the_user_confirms() {
    let answer = Arc::new(Mutex::new((200, json!({"id": "99"}).to_string())));
    let sent: Arc<Mutex<Vec<(String, String, Value)>>> = Arc::default();
    let (a, s) = (answer.clone(), sent.clone());
    let send = move |Path(file): Path<String>, headers: HeaderMap, body: String| {
        let token = headers["x-figma-token"].to_str().unwrap().to_string();
        let body = serde_json::from_str(&body).unwrap();
        s.lock().unwrap().push((file, token, body));
        let (code, text) = a.lock().unwrap().clone();
        async move { (StatusCode::from_u16(code).unwrap(), text) }
    };
    let base = serve(Router::new().route("/files/{file}/comments", post(send))).await;
    // SAFETY: 이 시험 파일에서 보내는 시험은 이것 하나다.
    unsafe { std::env::set_var("TTING_TASK_MANAGER_FIGMA_API_URL", &base) };

    let t = rig(true).await;
    let queue = |file: String, node: Option<&'static str>, reply: Option<&'static str>| {
        let ctx = t.ctx.clone();
        async move {
            let n = FigmaNote {
                file: &file,
                text: " 여백을 16 으로 ",
                node,
                reply_to: reply,
                ..Default::default()
            };
            queue_figma(&ctx, &home(), n).await
        }
    };
    let link = |tail: &str| format!("https://www.figma.com/design/{KEY}/Home{tail}");
    let (id, room) = queue(link("?node-id=1-2"), None, None).await.unwrap();
    assert_eq!(room, "Home · Login");
    assert_eq!(queue(KEY.into(), Some("1-2"), None).await.unwrap().0, id);
    assert!(sent.lock().unwrap().is_empty());
    let w = waiting_messages(&t.ctx).await.unwrap();
    assert_eq!(
        (w.len(), w[0].service.as_str(), w[0].text.as_str()),
        (1, "figma", "여백을 16 으로")
    );
    release_figma(&t.ctx, &id, false).await.unwrap();
    assert_eq!(settled(&t, &id).await, "sent");
    let body = json!({"message": "여백을 16 으로", "client_meta": {"node_id": "1:2", "node_offset": {"x": 0, "y": 0}}});
    assert_eq!(
        *sent.lock().unwrap(),
        [(KEY.to_string(), "test-token".to_string(), body)]
    );
    let e = release_figma(&t.ctx, &id, false).await.unwrap_err();
    assert_eq!(e.code(), "conflict");

    // 답글에 답하면 첫 댓글에 달린다. 거절되면 다시 올릴 수 있게 돌아온다
    *answer.lock().unwrap() = (404, json!({"status": 404, "err": "Not found"}).to_string());
    let (id, room) = queue(link("#12"), None, None).await.unwrap();
    assert_eq!(room, "Home · @Bob");
    release_figma(&t.ctx, &id, false).await.unwrap();
    assert_eq!(settled(&t, &id).await, "held");
    let last = sent.lock().unwrap().last().unwrap().2.clone();
    assert_eq!(
        last,
        json!({"message": "여백을 16 으로", "comment_id": "11"})
    );

    *answer.lock().unwrap() = (502, "<html>".into());
    release_figma(&t.ctx, &id, false).await.unwrap();
    assert_eq!(settled(&t, &id).await, "failed", "달렸는지 모른다");

    let e = queue(KEY.into(), None, Some("404")).await.unwrap_err();
    assert_eq!(e.code(), "not_found");
    let e = queue(link("?node-id=9-9"), None, None).await.unwrap_err();
    assert_eq!(e.code(), "not_found");

    *answer.lock().unwrap() = (
        401,
        json!({"status": 401, "err": "Invalid token"}).to_string(),
    );
    let (id, room) = queue(KEY.into(), None, None).await.unwrap();
    assert_eq!(room, "Home");
    release_figma(&t.ctx, &id, false).await.unwrap();
    assert_eq!(settled(&t, &id).await, "held");
    let e = queue(link("#11"), None, None).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.account_needs_reauth"));
}

#[tokio::test]
async fn needs_the_switch_and_a_person() {
    let n = || FigmaNote {
        file: KEY,
        text: "안녕",
        ..Default::default()
    };
    let off = rig(false).await;
    let e = queue_figma(&off.ctx, &home(), n()).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.figma_write_off"));
    let t = rig(true).await;
    let (id, _) = queue_figma(&t.ctx, &home(), n()).await.unwrap();
    let e = release_figma(&t.ctx, &id, true).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.screen_only"));
    let e = queue_figma(
        &t.ctx,
        &home(),
        FigmaNote {
            file: "Home",
            ..n()
        },
    )
    .await;
    assert_eq!(e.unwrap_err().code(), "invalid");
}
