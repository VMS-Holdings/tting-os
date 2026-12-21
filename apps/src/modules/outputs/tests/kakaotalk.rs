//! 카카오톡으로 보낼 글: 쌓기 → 화면에서 확인 → 보내기. 확인 없이는 나가지 않고, 두 번 나가지 않는다.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tting_task_manager_kakaotalk::fake::Fake;
use tting_task_manager_kakaotalk::{Sent, State};
use tting_task_manager_outputs::testing::{queue, release};
use tting_task_manager_outputs::{Outbox, WaitingMessage, get, waiting_messages};
use tting_task_manager_server_kit::as_screen;
use tting_task_manager_testkit::TestCtx;

fn config(write: bool) -> String {
    format!(
        "connections:
  kakaotalk: {{name: 진, provider: kakaotalk, setup: local_app, method: local_app}}
accounts:
  kakaotalk: {{source: kakaotalk, connection: kakaotalk, write: {write}}}
"
    )
}

struct Rig {
    t: TestCtx,
    app: Arc<Fake>,
}

impl Rig {
    async fn new() -> Self {
        Self {
            t: TestCtx::sqlite(&config(true)).await,
            app: Arc::new(Fake::default()),
        }
    }

    async fn queue(&self, room: &str, text: &str) -> String {
        queue(&self.t.ctx, room, text, None, None).await.unwrap()
    }

    async fn waiting(&self) -> Vec<WaitingMessage> {
        waiting_messages(&self.t.ctx).await.unwrap()
    }

    async fn settled(&self, id: &str) -> String {
        for _ in 0..100 {
            let s = get(self.t.ctx.app_sqlite().unwrap(), id)
                .await
                .unwrap()
                .state;
            if s != "sending" {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("still sending");
    }

    async fn release(&self, id: &str) -> tting_task_manager_base::AppResult<()> {
        release(&self.t.ctx, self.app.clone(), id, false).await
    }
}

#[tokio::test]
async fn goes_out_only_after_the_user_confirms() {
    let r = Rig::new().await;
    let id = r.queue(" 민지 ", "내일 3시에 봐").await;
    assert_eq!(
        r.queue("민지", "내일 3시에 봐").await,
        id,
        "같은 글을 두 번 쌓지 않는다"
    );
    assert_eq!(Outbox::new().tick(&r.t.ctx).await.unwrap(), 0);
    assert!(r.app.sent.lock().unwrap().is_empty());
    let w = r.waiting().await;
    assert_eq!(
        (w.len(), w[0].room.as_str(), w[0].text.as_str()),
        (1, "민지", "내일 3시에 봐")
    );

    r.release(&id).await.unwrap();
    assert_eq!(r.settled(&id).await, "sent");
    assert_eq!(
        *r.app.sent.lock().unwrap(),
        [("민지".to_string(), "내일 3시에 봐".to_string())]
    );
    assert_eq!(r.release(&id).await.unwrap_err().code(), "conflict");
    assert!(r.waiting().await.is_empty());
    assert_ne!(
        r.queue("민지", "내일 3시에 봐").await,
        id,
        "보낸 뒤 같은 말은 새 글이다"
    );
}

#[tokio::test]
async fn an_uncertain_message_is_never_sent_again() {
    let r = Rig::new().await;
    *r.app.delivery.lock().unwrap() = Sent::Uncertain;
    let id = r.queue("민지", "도착했어").await;
    r.release(&id).await.unwrap();
    assert_eq!(r.settled(&id).await, "failed");
    assert!(r.waiting().await[0].uncertain);
    assert_eq!(r.release(&id).await.unwrap_err().code(), "conflict");
    assert_eq!(r.app.sent.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn stays_waiting_while_kakaotalk_cannot_send() {
    let r = Rig::new().await;
    let id = r.queue("민지", "도착했어").await;
    r.app.status.lock().unwrap().state = State::LoggedOut;
    let e = r.release(&id).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.kakaotalk_logged_out"));
    assert_eq!(r.settled(&id).await, "held");
    r.app.status.lock().unwrap().state = State::Ready;
    r.release(&id).await.unwrap();
    assert_eq!(r.settled(&id).await, "sent");
}

#[tokio::test]
async fn needs_the_connection_the_switch_and_a_person() {
    let off = TestCtx::sqlite(&config(false)).await;
    let e = queue(&off.ctx, "민지", "안녕", None, None)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.kakaotalk_write_off"));
    let none = TestCtx::sqlite("{}").await;
    assert_eq!(
        queue(&none.ctx, "민지", "안녕", None, None)
            .await
            .unwrap_err()
            .code(),
        "not_found"
    );

    let r = Rig::new().await;
    for (room, text) in [("", "안녕"), ("민지", "  ")] {
        assert_eq!(
            queue(&r.t.ctx, room, text, None, None)
                .await
                .unwrap_err()
                .code(),
            "invalid"
        );
    }
    let e = queue(&r.t.ctx, "민지", "password: not-a-real-one", None, None)
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.kakaotalk_has_secret"));
    let id = r.queue("민지", "안녕").await;
    let rpc = tting_task_manager_outputs::rpc(r.t.ctx.clone());
    let e = rpc
        .call("outputs.release", json!({"id": id}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.screen_only"));
    let plugin = release(&r.t.ctx, r.app.clone(), &id, true)
        .await
        .unwrap_err();
    assert_eq!(plugin.key(), Some("server.error.screen_only"));
    as_screen(rpc.call("outputs.cancel", json!({"id": id})))
        .await
        .unwrap();
    assert!(r.waiting().await.is_empty());
    assert!(r.app.sent.lock().unwrap().is_empty());
}
