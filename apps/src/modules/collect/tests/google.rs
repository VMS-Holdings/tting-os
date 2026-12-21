//! Google 캘린더 · Gmail 수집기 vs 녹화 MCP 응답: 일정 → `event` · 참석자 `attendee`, 받은편지함 → `mail` · 보낸 사람 `from`.

use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::{CollectEnv, collect_all};
use tting_task_manager_store::items;

const CONFIG: &str = r#"
people:
  - {handle: me, name: 나, me: true, email: me@acme.com}
  - {handle: bob, name: Bob, email: bob@acme.com}
vaults:
  work: {default: true}
accounts:
  work_gcal: {source: gcal, provider: google, method: my_app, vault: work, login: work_gcal, mcp_url: "https://calendarmcp.googleapis.com/mcp/v1"}
  work_gmail: {source: gmail, provider: google, method: my_app, vault: work, login: work_gcal, mcp_url: "https://gmailmcp.googleapis.com/mcp/v1"}
"#;

fn tool(v: &Value) -> Value {
    let rpc = json!({"jsonrpc": "2.0", "id": 1, "result": {"structuredContent": v, "content": []}});
    json!({"__status": 200, "__body": rpc})
}

fn http() -> FakeHttp {
    let start = (Utc::now() + Duration::days(2)).to_rfc3339();
    let end = (Utc::now() + Duration::days(2) + Duration::hours(1)).to_rfc3339();
    let at = (Utc::now() - Duration::hours(1)).to_rfc3339();
    let msg = |id: &str, labels: &[&str], sender: &str, subject: &str| {
        json!({"id": id, "labelIds": labels, "sender": sender, "toRecipients": ["me@acme.com"], "subject": subject, "snippet": format!("{subject} 요약"), "date": at,
               "addressDisplayNames": [{"emailAddress": sender, "displayName": "보낸 사람"}]})
    };
    FakeHttp::default()
        .route(
            "POST",
            "\"method\":\"initialize\"",
            json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 0, "result": {}}}),
        )
        .route("POST", "notifications/initialized", json!({"__status": 202}))
        .route(
            "POST",
            "\"name\":\"list_calendars\"",
            tool(&json!({"calendars": [
                {"id": "me@acme.com", "summary": "나"},
                {"id": "ko.south_korea#holiday@group.v.calendar.google.com", "summary": "휴일"}
            ]})),
        )
        .route(
            "POST",
            "\"name\":\"list_events\"",
            tool(&json!({"events": [
                {"id": "e1", "summary": "견적 회의", "status": "confirmed", "start": {"dateTime": start}, "end": {"dateTime": end},
                 "updated": at, "organizer": {"email": "me@acme.com"}, "attendees": [{"email": "Bob@Acme.com"}, {"email": "x@y.com"}]},
                {"id": "e2", "summary": "취소", "status": "cancelled", "start": {"dateTime": start}}
            ]})),
        )
        .route(
            "POST",
            "\"name\":\"search_threads\"",
            tool(&json!({"threads": [
                {"id": "t1", "messages": [msg("m1", &["INBOX", "UNREAD"], "bob@acme.com", "견적"), msg("m2", &["SENT"], "me@acme.com", "답장")]},
                {"id": "t2", "messages": [msg("m3", &["INBOX", "CATEGORY_PROMOTIONS"], "news@x.com", "할인")]}
            ]})),
        )
}

#[tokio::test]
async fn google_calendar_and_gmail() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let fake = Arc::new(http());
    let env = CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: fake.clone(),
        tokens: Arc::new(
            FakeTokens::default()
                .with("work_gcal", "g-token")
                .with("work_gmail", "g-token"),
        ),
        mailbox: Arc::new(FakeMailbox::new("")),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    };

    let reps = collect_all(&env, Some("gcal")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(reps[0].counts["drop:system_calendar"], 1);
    assert_eq!(reps[0].counts["drop:cancelled"], 1);
    let ev = items::find_by_source(&db.store, "gcal", "e1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ev.kind, "event");
    assert_eq!(ev.meta_str("href"), Some("me@acme.com/e1"));
    let links = items::links_of(&db.store, &ev.id).await.unwrap();
    assert_eq!(links.iter().filter(|l| l.rel == "attendee").count(), 1);

    let reps = collect_all(&env, Some("gmail")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(reps[0].counts["inserted"], 2, "보낸 답장은 빼고");
    assert_eq!(reps[0].counts["automated"], 1);
    let m1 = items::find_by_source(&db.store, "gmail", "m1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(m1.kind, "mail");
    assert_eq!(m1.meta_str("thread_id"), Some("t1"));
    let from = items::links_of(&db.store, &m1.id).await.unwrap();
    assert_eq!(from.iter().filter(|l| l.rel == "from").count(), 1);
    assert!(
        items::find_by_source(&db.store, "gmail", "m2")
            .await
            .unwrap()
            .is_none()
    );

    let calls = fake.calls.lock().unwrap().join("\n");
    assert!(calls.contains("in:inbox after:"), "{calls}");
    assert!(calls.contains("\"timeZone\":\"Asia/Seoul\""));
    assert!(!calls.contains("g-token"), "토큰은 머리에만");

    let today = tting_task_manager_base::time::today_kst();
    let conns = tting_task_manager_store::query::connections(
        &db.store,
        today - Duration::days(1),
        today + Duration::days(5),
        50,
    )
    .await
    .unwrap();
    for kind in ["event", "mail"] {
        assert!(
            conns
                .iter()
                .any(|c| c.item_kind == kind && c.handles.contains(&"bob".to_string())),
            "{kind}: {conns:?}"
        );
    }
}
