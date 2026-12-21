//! 구독한 캘린더 주소 수집: 정적 ICS 서버. 취소 · 빠진 일정은 거두고, 다른 연결의 같은 일정에는 양보한다.

use std::sync::{Arc, Mutex};

use chrono::{Duration, Utc};
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::{CollectEnv, collect_all};
use tting_task_manager_feed::LiveFeeds;
use tting_task_manager_store::items::{self, Item, NewItem};

const CONFIG: &str = "accounts:\n  w_ics: {source: ics}\n  w_caldav: {source: caldav}\n";

fn event(uid: &str, more: &str) -> String {
    let start = (Utc::now() + Duration::days(3)).format("%Y%m%d");
    format!(
        "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{uid}\r\nDTSTART:{start}T010000Z\r\n{more}END:VEVENT\r\n"
    )
}

#[tokio::test]
async fn follows_the_feed() {
    let body = Arc::new(Mutex::new(String::new()));
    let b = body.clone();
    let app = axum::Router::new().route(
        "/private/a.ics",
        axum::routing::get(move || {
            let b = b.lock().unwrap().clone();
            async move { format!("BEGIN:VCALENDAR\r\n{b}END:VCALENDAR\r\n") }
        }),
    );
    let base = tting_task_manager_testkit::serve(app).await;
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let env = || CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: Arc::new(FakeHttp::default()),
        tokens: Arc::new(FakeTokens::default().with("w_ics", &format!("{base}/private/a.ics"))),
        mailbox: Arc::new(FakeMailbox::new("")),
        feeds: Arc::new(LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    };
    let round = async |text: String| -> Vec<String> {
        *body.lock().unwrap() = text;
        let reps = collect_all(&env(), Some("ics")).await.unwrap();
        assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
        let from = Utc::now();
        let live = items::upcoming(&db.store, "w_ics", "event", from).await;
        let mut live: Vec<String> = live.unwrap().into_iter().filter_map(|i| i.title).collect();
        live.sort();
        live
    };
    let all = [event("a", ""), event("b", ""), event("c", "")].concat();
    assert_eq!(round(all.clone()).await, ["a", "b", "c"]);
    let less = [event("a", ""), event("b", "STATUS:CANCELLED\r\n")].concat();
    assert_eq!(round(less).await, ["a"], "취소된 것과 빠진 것을 거둔다");
    assert_eq!(
        round(all.clone()).await,
        ["a", "b", "c"],
        "다시 나타나면 되살린다"
    );

    let same = NewItem {
        kind: "event".into(),
        source: "caldav".into(),
        source_id: "a".into(),
        account: Some("w_caldav".into()),
        meta: serde_json::json!({"ical_key": "a"}),
        ..Default::default()
    };
    items::upsert_item(&db.store, same).await.unwrap();
    assert_eq!(
        round(all).await,
        ["b", "c"],
        "쓸 수 있는 연결의 같은 일정이 남는다"
    );
    let gone: Option<Item> = items::find_by_source(&db.store, "ics", "w_ics/a")
        .await
        .unwrap();
    assert_eq!(gone.unwrap().meta_str("retired"), Some("duplicate"));
}
