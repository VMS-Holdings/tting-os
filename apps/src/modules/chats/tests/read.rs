//! 앱들이 두는 것과 같은 모양의 합성 저장소를 읽는다.

use chrono::{DateTime, Utc};
use tting_task_manager_chats::fake::{Fake, write_messages, write_whatsapp};
use tting_task_manager_chats::{App, Chats, Live, Message, RoomKind, Rooms, State, Want};

const START: i64 = 1_797_811_200;

fn minute(n: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(START + n * 60, 0).unwrap()
}

fn rooms(limit: usize) -> Rooms {
    Rooms {
        limit,
        ..Default::default()
    }
}

fn want(room: Option<&str>) -> Want {
    Want {
        room: room.map(str::to_string),
        limit: 30,
        ..Default::default()
    }
}

fn texts(all: &[Message]) -> Vec<(&str, Option<&str>)> {
    all.iter()
        .map(|m| (m.text.as_str(), m.from.as_deref()))
        .collect()
}

#[tokio::test]
async fn messages_shows_one_room_for_a_person_whatever_the_service() {
    let app = Fake::default();
    let all = app.rooms(App::AppleMessages, rooms(10)).await.unwrap();
    let row = |i: usize| {
        let r = &all[i];
        (r.name.as_str(), r.kind, r.members, r.unread)
    };
    assert_eq!(all.len(), 4);
    assert_eq!(row(0), ("박민지, Leo Kim", RoomKind::Group, Some(3), 1));
    assert_eq!(row(1), ("15881234", RoomKind::Direct, None, 1));
    assert_eq!(row(2), ("Weekend trip", RoomKind::Group, Some(3), 1));
    assert_eq!(row(3), ("박민지", RoomKind::Direct, None, 0));
    assert_eq!(all[0].last.as_ref().unwrap().text, "[image]");

    let one = app
        .messages(App::AppleMessages, want(Some("박민지")))
        .await
        .unwrap();
    // 반응은 글이 아니다
    assert_eq!(
        texts(&one),
        [("좋아. 12시에 보자", None), ("점심 먹자", Some("박민지"))]
    );
    assert_eq!((one[0].at, one[1].at), (minute(1), minute(0)));
    assert_eq!(one[1].service.as_deref(), Some("SMS"));
    // 번호는 적는 법이 달라도 같은 사람이다
    let same = app
        .messages(App::AppleMessages, want(Some("010-5550-1234")))
        .await
        .unwrap();
    assert_eq!(same, one);

    let trip = app
        .messages(App::AppleMessages, want(Some("Weekend trip")))
        .await
        .unwrap();
    assert_eq!(
        texts(&trip),
        [("[file] tickets.pdf\nHere are the tickets", Some("Leo Kim"))]
    );
    let me = app.accounts(App::AppleMessages).await.unwrap();
    assert_eq!(me, ["alex@example.com", "+821055500000"]);
}

#[tokio::test]
async fn whatsapp_leaves_out_status_and_channels() {
    let app = Fake::default();
    let all = app.rooms(App::Whatsapp, rooms(10)).await.unwrap();
    let names: Vec<_> = all
        .iter()
        .map(|r| (r.name.as_str(), r.kind, r.members, r.unread))
        .collect();
    assert_eq!(
        names,
        [
            ("Launch crew", RoomKind::Group, Some(2), 2),
            ("Mina Park", RoomKind::Direct, None, 1),
            ("Sam", RoomKind::Direct, None, 0),
        ]
    );
    let one = app
        .messages(App::Whatsapp, want(Some("+1 415-555-0100")))
        .await
        .unwrap();
    assert_eq!(
        texts(&one),
        [
            ("[file] plan.pdf", Some("Mina Park")),
            ("Can you send the quote?", None)
        ]
    );
    let crew = app
        .messages(App::Whatsapp, want(Some("Launch crew")))
        .await
        .unwrap();
    assert_eq!(
        texts(&crew),
        [("The review moved to 4 pm", Some("Leo Kim"))]
    );
}

#[tokio::test]
async fn finds_by_words_sender_and_time() {
    let app = Fake::default();
    let find = |q: Option<&str>, from: Option<&str>, since: Option<i64>| Want {
        q: q.map(str::to_string),
        from: from.map(str::to_string),
        since: since.map(minute),
        limit: 30,
        ..Default::default()
    };
    for (app_, w, hit) in [
        (App::AppleMessages, find(Some("TICKETS"), None, None), 1),
        (App::AppleMessages, find(None, Some("민지"), None), 2),
        (App::AppleMessages, find(None, None, Some(4)), 3),
        (App::Whatsapp, find(Some("quote"), None, None), 1),
        (App::Whatsapp, find(None, Some("leo"), None), 1),
        (App::Whatsapp, find(None, None, Some(3)), 2),
        (App::Whatsapp, find(Some("a status"), None, None), 0),
    ] {
        let got = app.messages(app_, w.clone()).await.unwrap();
        assert_eq!(got.len(), hit, "{app_:?} {w:?}");
    }
    let unread = Rooms {
        unread_only: true,
        kind: Some("direct".into()),
        limit: 10,
    };
    let got = app.rooms(App::Whatsapp, unread).await.unwrap();
    assert_eq!(got.len(), 1);
}

#[tokio::test]
async fn a_room_that_is_not_there_is_said_so() {
    let app = Fake::default();
    for a in [App::AppleMessages, App::Whatsapp] {
        let e = app.messages(a, want(Some("없는 방"))).await.unwrap_err();
        assert_eq!(e.code(), "not_found");
    }
}

#[tokio::test]
async fn says_what_is_missing_and_leaves_no_file_behind() {
    let home = tempfile::tempdir().unwrap();
    let live = Live::at(home.path().to_path_buf());
    assert_eq!(live.state(App::AppleMessages).await, State::LoggedOut);
    assert_eq!(live.state(App::Whatsapp).await, State::LoggedOut);
    let e = live.rooms(App::Whatsapp, rooms(1)).await.unwrap_err();
    assert_eq!(e.key(), Some("server.error.chats_logged_out"));

    write_messages(home.path());
    write_whatsapp(home.path());
    let files = || {
        let mut out: Vec<_> = walk(home.path());
        out.sort();
        out
    };
    let had = files();
    for a in [App::AppleMessages, App::Whatsapp] {
        assert_eq!(live.state(a).await, State::Ready);
        live.rooms(a, rooms(10)).await.unwrap();
        live.messages(a, want(None)).await.unwrap();
    }
    assert_eq!(files(), had);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        match e.path() {
            p if p.is_dir() => out.extend(walk(&p)),
            p => out.push(p),
        }
    }
    out
}
