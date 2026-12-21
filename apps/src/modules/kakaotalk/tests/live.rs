//! 이 컴퓨터의 실제 카카오톡을 읽는다. 대화 내용은 찍지 않고 개수만 낸다.
//! `cargo test -p tting-task-manager-kakaotalk --test live -- --ignored --nocapture`
//! 방을 열거나 보내는 시험은 「나와의 채팅」에서만 한다.

use std::time::Instant;

use tting_task_manager_kakaotalk::{KakaoTalk, Live, Reach, RoomKind, Sent, State};

#[tokio::test]
#[ignore = "needs a logged-in KakaoTalk and Accessibility permission"]
async fn reads_the_room_list() {
    let s = Live.status().await;
    println!("state {:?}, notices {}", s.state, s.notices);
    assert_eq!(s.state, State::Ready);
    for reach in [Reach::Today, Reach::Latest(200), Reach::Latest(888)] {
        let t = Instant::now();
        let rooms = Live.rooms(reach, false).await.unwrap();
        let n = |f: &dyn Fn(&tting_task_manager_kakaotalk::Room) -> bool| {
            rooms.iter().filter(|r| f(r)).count()
        };
        println!(
            "{reach:?}: {} rooms in {:?}; direct {} group {} open {} me {}; unread {} ({} more), mentioned {}, no time {}, no text {}",
            rooms.len(),
            t.elapsed(),
            n(&|r| r.kind == RoomKind::Direct),
            n(&|r| r.kind == RoomKind::Group),
            n(&|r| r.kind == RoomKind::Open),
            n(&|r| r.kind == RoomKind::Me),
            n(&|r| r.unread > 0),
            n(&|r| r.unread_more),
            n(&|r| r.mentioned),
            n(&|r| r.at.is_none()),
            n(&|r| r.last.is_none()),
        );
        assert!(!rooms.is_empty());
    }
}

#[tokio::test]
#[ignore = "opens the chat with yourself"]
async fn reads_the_chat_with_myself() {
    let me = Live.me().await.unwrap().expect("no chat with yourself");
    let t = Instant::now();
    let got = Live.read_room(&me, 30).await.unwrap();
    let mine = got.iter().filter(|m| m.mine).count();
    let timed = got.iter().filter(|m| m.at.is_some()).count();
    println!(
        "{} messages in {:?}, mine {mine}, timed {timed}",
        got.len(),
        t.elapsed()
    );
    assert!(!got.is_empty());
    assert_eq!(mine, got.len());
}

#[tokio::test]
#[ignore = "sends a message to yourself"]
async fn sends_to_myself() {
    let me = Live.me().await.unwrap().expect("no chat with yourself");
    let text = "tting-task-manager 카카오톡 보내기 시험\n두 번째 줄";
    assert_eq!(Live.send(&me, text).await.unwrap(), Sent::Delivered);
    let last = Live.read_room(&me, 1).await.unwrap();
    assert_eq!(last[0].text, text);
}
