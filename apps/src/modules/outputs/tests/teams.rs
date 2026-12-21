//! Teams 로 보낼 글: 받는 대화를 쌓을 때 정하고, 화면에서 확인해야 나간다.

use std::sync::Arc;
use std::time::Duration;

use tting_task_manager_base::AppResult;
use tting_task_manager_outputs::testing::{queue_teams, release_teams};
use tting_task_manager_outputs::{get, waiting_messages};
use tting_task_manager_teams::fake::Fake;
use tting_task_manager_teams::{Room, RoomKind, Sent};
use tting_task_manager_testkit::TestCtx;

fn config(write: bool) -> String {
    format!(
        "connections:
  teams: {{name: Alex, provider: teams, setup: local_app, method: local_app}}
accounts:
  teams: {{source: teams, connection: teams, write: {write}}}
"
    )
}

struct Rig {
    t: TestCtx,
    app: Arc<Fake>,
}

impl Rig {
    async fn new(write: bool) -> Self {
        let app = Fake::default();
        for (id, name, kind) in [
            ("19:a@thread.v2", "Mina Park", RoomKind::Direct),
            ("19:b@thread.v2", "Launch", RoomKind::Group),
            ("19:c@thread.v2", "Launch", RoomKind::Group),
            ("19:d@thread.tacv2", "Design / General", RoomKind::Channel),
        ] {
            app.now.lock().unwrap().rooms.push(Room {
                id: id.into(),
                account: "t:u".into(),
                name: name.into(),
                kind,
                members: None,
                unread: 0,
                mentioned: false,
                last: None,
                last_from: None,
                at: None,
                draft: false,
            });
        }
        Self {
            t: TestCtx::sqlite(&config(write)).await,
            app: Arc::new(app),
        }
    }

    async fn queue(&self, room: &str, text: &str) -> AppResult<String> {
        let q = queue_teams(&self.t.ctx, self.app.as_ref(), room, text, None, None);
        Ok(q.await?.0)
    }

    async fn release(&self, id: &str, plugin: bool) -> AppResult<()> {
        release_teams(&self.t.ctx, self.app.clone(), id, plugin).await
    }

    async fn settled(&self, id: &str) -> String {
        for _ in 0..100 {
            let row = get(self.t.ctx.app_sqlite().unwrap(), id).await.unwrap();
            if row.state != "sending" {
                return row.state;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("still sending");
    }
}

#[tokio::test]
async fn goes_to_the_chat_that_was_chosen() {
    let r = Rig::new(true).await;
    let id = r
        .queue("Mina Park", " 3시에 봐요\n늦지 마세요 ")
        .await
        .unwrap();
    let w = waiting_messages(&r.t.ctx).await.unwrap();
    assert_eq!(
        (
            w[0].service.as_str(),
            w[0].room.as_str(),
            w[0].text.as_str()
        ),
        ("teams", "Mina Park", "3시에 봐요\n늦지 마세요")
    );
    assert!(r.app.sent.lock().unwrap().is_empty());
    assert_eq!(
        r.release(&id, true).await.unwrap_err().key(),
        Some("server.error.screen_only")
    );
    // 쌓은 뒤 대화 이름이 바뀌어도 고른 대화로 간다
    r.app.now.lock().unwrap().rooms[0].name = "Mina (Design)".into();
    r.release(&id, false).await.unwrap();
    assert_eq!(r.settled(&id).await, "sent");
    let want = (
        "19:a@thread.v2".to_string(),
        "3시에 봐요\n늦지 마세요".to_string(),
    );
    assert_eq!(*r.app.sent.lock().unwrap(), [want]);
}

#[tokio::test]
async fn refuses_places_it_cannot_be_sure_of() {
    let r = Rig::new(true).await;
    for (room, key) in [
        ("Launch", "server.error.teams_same_name"),
        ("Nobody", "server.error.teams_no_room"),
        ("Design / General", "server.error.teams_channel"),
    ] {
        assert_eq!(
            r.queue(room, "안녕하세요").await.unwrap_err().key(),
            Some(key),
            "{room}"
        );
    }
    r.queue("19:c@thread.v2", "안녕하세요").await.unwrap();
    let off = Rig::new(false).await;
    let e = off.queue("Mina Park", "안녕하세요").await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.teams_write_off"));
}

#[tokio::test]
async fn waits_for_the_permission_and_never_sends_twice() {
    let r = Rig::new(true).await;
    let id = r.queue("Mina Park", "도착했어요").await.unwrap();
    r.app.status.lock().unwrap().accessibility = false;
    let e = r.release(&id, false).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.teams_send_permission"));
    assert_eq!(r.settled(&id).await, "held");

    r.app.status.lock().unwrap().accessibility = true;
    *r.app.delivery.lock().unwrap() = Sent::Uncertain;
    r.release(&id, false).await.unwrap();
    assert_eq!(r.settled(&id).await, "failed");
    assert!(waiting_messages(&r.t.ctx).await.unwrap()[0].uncertain);
    assert_eq!(r.release(&id, false).await.unwrap_err().code(), "conflict");
    assert_eq!(r.app.sent.lock().unwrap().len(), 1);
}
