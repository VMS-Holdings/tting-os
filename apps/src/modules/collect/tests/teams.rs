//! Teams 쌓기와 읽기: 새 글 · 고친 글만 저장하고, 나에게 온 글만 할 일 판정에 가고, 앱이 치운 옛 글도 찾는다.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::teams::answer;
use tting_task_manager_collect::work::inbox;
use tting_task_manager_collect::{Account, CollectEnv, Report, collect_all};
use tting_task_manager_feed::LiveFeeds;
use tting_task_manager_store::items;
use tting_task_manager_teams::fake::Fake;
use tting_task_manager_teams::{Message, Room, RoomKind, State};

const CONFIG: &str = "people:
  - {handle: me, name: Alex Morgan, me: true}
connections:
  teams: {name: Alex Morgan, provider: teams, setup: local_app, method: local_app}
accounts:
  teams: {source: teams, connection: teams, write: true}
";

struct Rig {
    db: tting_task_manager_testkit::TestStore,
    app: Arc<Fake>,
    start: DateTime<Utc>,
}

impl Rig {
    async fn new() -> Self {
        Self {
            db: tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await,
            app: Arc::new(Fake::default()),
            start: Utc::now() - Duration::hours(2),
        }
    }

    fn env(&self) -> CollectEnv {
        CollectEnv {
            store: self.db.store.clone(),
            config: serde_yaml::from_str(CONFIG).unwrap(),
            http: Arc::new(FakeHttp::default()),
            tokens: Arc::new(FakeTokens::default()),
            mailbox: Arc::new(FakeMailbox::new("")),
            feeds: Arc::new(LiveFeeds::loopback()),
            kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
            teams: self.app.clone(),
            chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
        }
    }

    fn room(&self, id: &str, name: &str, kind: RoomKind, unread: usize) {
        self.app.now.lock().unwrap().rooms.push(Room {
            id: id.into(),
            account: "t:u".into(),
            name: name.into(),
            kind,
            members: None,
            unread,
            mentioned: false,
            last: Some("last".into()),
            last_from: None,
            at: Some(self.start),
            draft: false,
        });
    }

    /// `room` 에 `min` 분 뒤에 온 글. `id` 는 시각이다.
    fn say(&self, room: &str, from: Option<&str>, text: &str, min: i64) -> i64 {
        let at = self.start + Duration::minutes(min);
        let id = at.timestamp_millis();
        self.app.now.lock().unwrap().messages.push(Message {
            id: id.to_string(),
            room: room.into(),
            from: from.map(str::to_string),
            from_id: from.map(|f| format!("8:{f}")),
            mine: from.is_none(),
            text: text.into(),
            at,
            version: id,
            reply_to: None,
            mentions_me: text.contains("@Alex"),
            bot: from == Some("Build bot"),
        });
        id
    }

    async fn collect(&self) -> Report {
        collect_all(&self.env(), None).await.unwrap().remove(0)
    }

    async fn ask(&self, a: Value) -> tting_task_manager_base::AppResult<Value> {
        let cfg = self.env().config;
        let acc = Account::from_config("teams", &cfg.accounts["teams"]);
        let out = answer(&self.db.store, self.app.as_ref(), &acc, &a).await?;
        Ok(out.result)
    }

    async fn texts(&self, a: Value) -> Vec<String> {
        let out = self.ask(a).await.unwrap();
        let all = out["messages"].as_array().unwrap().iter();
        all.map(|m| m["text"].as_str().unwrap().to_string())
            .collect()
    }
}

#[tokio::test]
async fn only_new_and_edited_messages_are_saved_again() {
    let r = Rig::new().await;
    r.room("dm", "Mina Park", RoomKind::Direct, 1);
    r.say("dm", Some("Mina Park"), "견적서 봤어요?", 0);
    r.say("dm", None, "네", 1);
    let rep = r.collect().await;
    assert_eq!(
        (rep.status.as_str(), rep.counts["inserted"]),
        ("ok", 2),
        "{:?}",
        rep.note
    );
    assert_eq!(r.collect().await.counts["seen"], 2);

    {
        let mut now = r.app.now.lock().unwrap();
        now.messages[0].text = "계약서 봤어요?".into();
        now.messages[0].version += 1;
    }
    let rep = r.collect().await;
    assert_eq!((rep.counts["changed"], rep.counts["seen"]), (1, 1));
    assert_eq!(
        r.texts(json!({"room": "Mina Park"})).await,
        ["계약서 봤어요?", "네"]
    );
}

#[tokio::test]
async fn only_what_came_to_me_is_judged_as_a_task() {
    let r = Rig::new().await;
    r.room("dm", "Mina Park", RoomKind::Direct, 0);
    r.room("team", "Design / Launch", RoomKind::Channel, 0);
    r.room("bot", "Build bot", RoomKind::Direct, 0);
    r.say("dm", Some("Mina Park"), "금요일까지 부탁해요", 0);
    r.say("dm", None, "내가 쓴 글", 1);
    r.say("team", Some("Leo Kim"), "모두 안녕하세요", 2);
    r.say("team", Some("Leo Kim"), "@Alex 3쪽 확인해 주세요", 3);
    r.say("bot", Some("Build bot"), "빌드가 끝났습니다", 4);
    r.collect().await;
    let work = inbox::mine(&r.db.store, "teams", &[]).await.unwrap();
    let mut got: Vec<_> = work.iter().map(|w| w.title.as_str()).collect();
    got.sort();
    assert_eq!(got, ["@Alex 3쪽 확인해 주세요", "금요일까지 부탁해요"]);
    assert!(work.iter().all(|w| w.judge));
    let waiting = items::pending_enrich(&r.db.store, &["message"], 10)
        .await
        .unwrap();
    assert!(
        waiting.is_empty(),
        "사적인 대화는 요약하려고 모델에 보내지 않는다"
    );
}

#[tokio::test]
async fn lists_rooms_and_finds_messages_teams_has_dropped() {
    let r = Rig::new().await;
    r.room("dm", "Mina Park", RoomKind::Direct, 2);
    r.room("g1", "Launch", RoomKind::Group, 0);
    r.room("g2", "Launch", RoomKind::Group, 0);
    r.say("dm", Some("Mina Park"), "오래된 글", 0);
    r.say("dm", Some("Mina Park"), "새 글", 5);
    r.say("g1", Some("Leo Kim"), "첫 방", 6);
    r.say("g2", Some("Leo Kim"), "둘째 방", 7);

    let names = async |a: Value| -> Vec<String> {
        let out = r.ask(a).await.unwrap();
        let all = out["rooms"].as_array().unwrap().iter();
        all.map(|r| r["id"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(names(json!({})).await, ["dm", "g1", "g2"]);
    assert_eq!(names(json!({"unread_only": true})).await, ["dm"]);
    assert_eq!(names(json!({"kind": "group", "limit": 1})).await, ["g1"]);

    // 이름이 같은 방은 id 로 고른다
    let e = r.ask(json!({"room": "Launch"})).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.teams_same_name"));
    assert_eq!(r.texts(json!({"room": "g2"})).await, ["둘째 방"]);
    assert_eq!(r.texts(json!({"from": "leo", "q": "첫"})).await, ["첫 방"]);

    // Teams 가 옛 글과 방을 치워도 저장해 둔 것은 남는다
    {
        let mut now = r.app.now.lock().unwrap();
        now.messages.remove(0);
        now.rooms.retain(|r| r.id != "g1");
    }
    assert_eq!(
        r.texts(json!({"room": "Mina Park"})).await,
        ["오래된 글", "새 글"]
    );
    assert_eq!(r.texts(json!({"room": "g1"})).await, ["첫 방"]);
    let e = r.ask(json!({"room": "Nobody"})).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.teams_no_room"));
}

#[tokio::test]
async fn without_permission_collecting_is_skipped() {
    let r = Rig::new().await;
    r.app.status.lock().unwrap().state = State::NoPermission;
    assert_eq!(r.collect().await.status, "skipped");
    assert_eq!(
        r.ask(json!({})).await.unwrap_err().key(),
        Some("server.error.teams_permission")
    );
}
