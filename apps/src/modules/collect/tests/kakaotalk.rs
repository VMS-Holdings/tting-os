//! 카카오톡 쌓기: 방 목록 · 알림 · 방 안에서 읽은 같은 글은 하나로 남고, 나에게 온 글만 할 일 판정에 간다.

use std::sync::Arc;

use chrono::{DateTime, Duration, Timelike, Utc};
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::kakaotalk::{list_rooms, open_room};
use tting_task_manager_collect::work::inbox;
use tting_task_manager_collect::{Account, CollectEnv, Report, collect_all};
use tting_task_manager_db::Store;
use tting_task_manager_feed::LiveFeeds;
use tting_task_manager_kakaotalk::fake::Fake;
use tting_task_manager_kakaotalk::{Message, Notice, Room, RoomKind, State, When};
use tting_task_manager_store::items;
use tting_task_manager_store::query::{self, Said};

const CONFIG: &str = "people:
  - {handle: me, name: 김알렉, me: true}
connections:
  kakaotalk: {name: 김알렉, provider: kakaotalk, setup: local_app, method: local_app, identity: {id: 김알렉, label: 김알렉}}
accounts:
  kakaotalk: {source: kakaotalk, connection: kakaotalk, write: true}
";

/// 이 분의 0초. 자정 바로 뒤에 돌아도 같은 날이게 한다.
fn minute() -> DateTime<Utc> {
    Utc::now()
        .with_second(0)
        .unwrap()
        .with_nanosecond(0)
        .unwrap()
}

fn room(name: &str, kind: RoomKind, unread: u32, last: &str, at: DateTime<Utc>) -> Room {
    Room {
        name: name.into(),
        kind,
        members: (kind != RoomKind::Direct).then_some(5),
        unread,
        unread_more: false,
        mentioned: false,
        muted: false,
        last: Some(last.into()),
        at: Some(When { at, minute: true }),
    }
}

fn said_by(from: Option<&str>, text: &str, at: DateTime<Utc>) -> Message {
    Message {
        from: from.map(str::to_string),
        mine: from.is_none(),
        text: text.into(),
        at: Some(at),
    }
}

struct Rig {
    db: tting_task_manager_testkit::TestStore,
    app: Arc<Fake>,
}

impl Rig {
    async fn new() -> Self {
        Self {
            db: tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await,
            app: Arc::new(Fake::default()),
        }
    }

    fn store(&self) -> &Store {
        &self.db.store
    }

    fn env(&self) -> CollectEnv {
        CollectEnv {
            store: self.db.store.clone(),
            config: serde_yaml::from_str(CONFIG).unwrap(),
            http: Arc::new(FakeHttp::default()),
            tokens: Arc::new(FakeTokens::default()),
            mailbox: Arc::new(FakeMailbox::new("")),
            feeds: Arc::new(LiveFeeds::loopback()),
            kakaotalk: self.app.clone(),
            teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
            chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
        }
    }

    fn account(&self) -> Account {
        let cfg = self.env().config;
        Account::from_config("kakaotalk", &cfg.accounts["kakaotalk"])
    }

    async fn collect(&self) -> Report {
        collect_all(&self.env(), None).await.unwrap().remove(0)
    }

    /// (방, 보낸 사람, 글), 오래된 것부터.
    async fn all(&self) -> Vec<(String, Option<String>, String)> {
        let want = Said {
            limit: 100,
            ..Default::default()
        };
        let mut rows = query::said(self.store(), "kakaotalk", &want).await.unwrap();
        rows.reverse();
        rows.into_iter()
            .map(|i| {
                let from = i.meta.pointer("/from/name").and_then(|v| v.as_str());
                (
                    i.meta_str("channel_name").unwrap().into(),
                    from.map(str::to_string),
                    i.body.unwrap(),
                )
            })
            .collect()
    }
}

#[tokio::test]
async fn one_message_seen_three_ways_is_kept_once_in_full() {
    let r = Rig::new().await;
    let at = minute();
    let full = "이번 주 토요일 합주 장소가 바뀌었습니다. 새 주소는 공지를 봐 주세요";
    let short = "이번 주 토요일 합주 장소가 바뀌었습니다…";
    *r.app.rooms.lock().unwrap() = vec![room("합주팟", RoomKind::Group, 2, short, at)];
    let rep = r.collect().await;
    assert_eq!(
        (rep.status.as_str(), rep.counts["inserted"]),
        ("ok", 1),
        "{:?}",
        rep.note
    );
    assert_eq!(r.collect().await.counts["seen"], 1);

    // 알림은 다음 분에 도착했다
    *r.app.notices.lock().unwrap() = vec![Notice {
        room_id: 12,
        message_id: 1,
        title: "하준".into(),
        subtitle: None,
        body: full.into(),
        at: Some(at + Duration::seconds(65)),
    }];
    assert_eq!(r.collect().await.counts["changed"], 1);
    let want = [(
        "합주팟".to_string(),
        Some("하준".to_string()),
        full.to_string(),
    )];
    assert_eq!(r.all().await, want);

    // 뒤에 줄인 글을 다시 봐도 온전한 글이 남는다
    r.collect().await;
    *r.app.messages.lock().unwrap() = vec![(
        "합주팟".into(),
        vec![
            said_by(Some("하준"), "네", at - Duration::minutes(1)),
            said_by(Some("민지"), "네", at - Duration::minutes(1)),
            said_by(Some("하준"), full, at),
        ],
    )];
    let acc = r.account();
    open_room(r.store(), r.app.as_ref(), &acc, "합주팟", 30)
        .await
        .unwrap();
    open_room(r.store(), r.app.as_ref(), &acc, "합주팟", 30)
        .await
        .unwrap();
    let all = r.all().await;
    assert_eq!(all.len(), 3, "{all:?}");
    let who = |i: usize| all[i].1.as_deref();
    assert_eq!(
        (who(0), who(1), who(2)),
        (Some("하준"), Some("민지"), Some("하준"))
    );
}

#[tokio::test]
async fn only_what_came_to_me_is_judged_as_a_task() {
    let r = Rig::new().await;
    let at = minute();
    *r.app.rooms.lock().unwrap() = vec![
        room("민지", RoomKind::Direct, 1, "견적서 내일까지 부탁해", at),
        room("하준", RoomKind::Direct, 0, "내가 보낸 글일 수 있다", at),
        room("동아리", RoomKind::Group, 3, "알렉이 장소 예약해 줘", at),
        room("기타 모임", RoomKind::Open, 9, "다들 안녕하세요", at),
        room("쇼핑", RoomKind::Direct, 1, "(광고) 오늘만 할인", at),
    ];
    r.collect().await;
    assert_eq!(r.all().await.len(), 5);
    let work = inbox::mine(r.store(), "kakaotalk", &[]).await.unwrap();
    let mut got: Vec<_> = work.iter().map(|w| w.title.as_str()).collect();
    got.sort();
    assert_eq!(got, ["견적서 내일까지 부탁해", "알렉이 장소 예약해 줘"]);
    let from = |t: &str| work.iter().find(|w| w.title == t).unwrap().from.clone();
    assert_eq!(from("견적서 내일까지 부탁해").as_deref(), Some("민지"));
    assert!(work.iter().all(|w| w.judge));
}

/// 사적인 대화는 요약하려고 모델에 보내지 않는다.
#[tokio::test]
async fn chats_are_not_sent_to_the_model_for_summaries() {
    let r = Rig::new().await;
    *r.app.rooms.lock().unwrap() = vec![room("민지", RoomKind::Direct, 1, "비밀이야", minute())];
    r.collect().await;
    assert_eq!(
        items::pending_enrich(r.store(), &["message"], 10)
            .await
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn logged_out_is_skipped_but_notifications_are_still_read() {
    let r = Rig::new().await;
    r.app.status.lock().unwrap().state = State::LoggedOut;
    *r.app.notices.lock().unwrap() = vec![Notice {
        room_id: 11,
        message_id: 1,
        title: "민지".into(),
        subtitle: None,
        body: "점심 먹자".into(),
        at: Some(minute()),
    }];
    let rep = r.collect().await;
    assert_eq!(rep.status, "skipped", "{:?}", rep.note);
    assert_eq!(r.all().await.len(), 1);
}

#[tokio::test]
async fn listing_never_opens_a_room() {
    let r = Rig::new().await;
    let at = minute();
    *r.app.rooms.lock().unwrap() = vec![
        room("민지", RoomKind::Direct, 0, "응", at),
        room("동아리", RoomKind::Group, 3, "공지", at),
        room("하준", RoomKind::Direct, 2, "봤어?", at),
    ];
    let acc = r.account();
    let list = async |unread, kind| -> Vec<String> {
        let got = list_rooms(r.store(), r.app.as_ref(), &acc, unread, kind, 30)
            .await
            .unwrap();
        got.into_iter().map(|r| r.name).collect()
    };
    assert_eq!(list(false, None).await, ["민지", "동아리", "하준"]);
    assert_eq!(list(true, None).await, ["동아리", "하준"]);
    assert_eq!(list(true, Some("direct")).await, ["하준"]);
    assert!(r.app.opened.lock().unwrap().is_empty());
}
