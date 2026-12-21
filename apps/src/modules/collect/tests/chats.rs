//! LINE · WhatsApp · 메시지 읽기: 앱에 남은 대화는 그때 읽고, LINE 은 알림을 쌓아 읽는다.

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_chats::fake::Fake;
use tting_task_manager_chats::{App, Notice, State};
use tting_task_manager_collect::{Account, chats, line};
use tting_task_manager_config::Config;
use tting_task_manager_db::DbFile;

async fn read(app: App, a: Value) -> Value {
    chats::answer(&Fake::default(), app, &a)
        .await
        .unwrap()
        .result
}

fn list<'a>(v: &'a Value, all: &str, key: &str) -> Vec<&'a str> {
    let rows = v[all].as_array().unwrap().iter();
    rows.map(|r| r[key].as_str().unwrap()).collect()
}

#[tokio::test]
async fn lists_rooms_and_reads_one_oldest_first() {
    let v = read(App::Whatsapp, json!({})).await;
    assert_eq!(
        list(&v, "rooms", "room"),
        ["Launch crew", "Mina Park", "Sam"]
    );
    assert_eq!(v["rooms"][1]["last"], "[file] plan.pdf");
    let v = read(App::Whatsapp, json!({"room": "Mina Park"})).await;
    assert_eq!(
        list(&v, "messages", "text"),
        ["Can you send the quote?", "[file] plan.pdf"]
    );
    // 이름이 같은 방이 있어도 고를 수 있게 id 를 준다
    let id = v["messages"][0]["room_id"].clone();
    assert_eq!(
        read(App::Whatsapp, json!({"room": id})).await["messages"],
        v["messages"]
    );
    let v = read(App::AppleMessages, json!({"q": "점심"})).await;
    assert_eq!(v["messages"][0]["service"], "SMS");
}

#[tokio::test]
async fn codes_sent_by_text_message_are_hidden() {
    for a in [
        json!({}),
        json!({"room": "15881234"}),
        json!({"q": "인증번호"}),
    ] {
        let v = read(App::AppleMessages, a.clone()).await.to_string();
        assert!(v.contains("인증번호 [hidden code]"), "{a}");
        assert!(!v.contains("482913"), "{a}");
    }
}

fn notice(id: &str, title: &str, subtitle: Option<&str>, body: &str, at: DateTime<Utc>) -> Notice {
    Notice {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.map(str::to_string),
        body: body.into(),
        at: Some(at),
    }
}

#[tokio::test]
async fn line_notifications_stay_after_they_are_cleared() {
    let db = tting_task_manager_testkit::sqlite(DbFile::Memory).await;
    let cfg: Config =
        serde_yaml::from_str("accounts: {line: {source: line, connection: line}}").unwrap();
    let acc = Account::from_config("line", &cfg.accounts["line"]);
    let app = Fake::default();
    let start = Utc::now() - Duration::hours(1);
    let at = |m| start + Duration::minutes(m);
    *app.notices.lock().unwrap() = vec![
        notice("1", "민지", None, "점심 먹자", at(0)),
        notice("2", "하준", Some("동아리"), "공지 봐 줘", at(1)),
        notice("3", "민지", None, "점심 먹자", at(2)),
        notice("4", "LINE", None, "인증번호 482913 을 입력해 주세요", at(3)),
    ];
    let ask = async |a: Value| {
        line::answer(&db.store, &app, &acc, &a)
            .await
            .unwrap()
            .result
    };
    assert_eq!(
        list(&ask(json!({})).await, "rooms", "room"),
        ["LINE", "민지", "동아리"]
    );
    // 같은 알림은 한 번만 쌓고, 같은 말을 두 번 했으면 둘 다 남는다
    app.notices.lock().unwrap().clear();
    let v = ask(json!({"room": "민지"})).await;
    assert_eq!(list(&v, "messages", "text"), ["점심 먹자", "점심 먹자"]);
    let v = ask(json!({"kind": "group"})).await;
    assert_eq!(
        (
            v["rooms"][0]["room"].as_str(),
            v["rooms"][0]["last_from"].as_str()
        ),
        (Some("동아리"), Some("하준"))
    );
    let v = ask(json!({"q": "인증번호"})).await;
    assert_eq!(
        list(&v, "messages", "text"),
        ["인증번호 [hidden code] 을 입력해 주세요"]
    );

    app.set(App::Line, State::NoPermission);
    let e = line::answer(&db.store, &app, &acc, &json!({}))
        .await
        .unwrap_err();
    assert_eq!(e.key(), Some("server.error.chats_permission"));
}
