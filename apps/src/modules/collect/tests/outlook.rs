//! Outlook(Graph) 캘린더 · 받은편지함 수집기 vs 녹화 응답: 일정 → `event` · 참석자 `attendee`, 메일 → `mail` · 보낸 사람 `from`.

use std::sync::Arc;

use chrono::{Duration, SecondsFormat, Utc};
use serde_json::json;
use tting_task_manager_collect::fake::{FakeHttp, FakeMailbox, FakeTokens};
use tting_task_manager_collect::{CollectEnv, collect_all};
use tting_task_manager_store::items;

const CONFIG: &str = r#"
people:
  - {handle: me, name: 나, me: true, email: me@contoso.com}
  - {handle: bob, name: Bob, email: bob@contoso.com}
vaults:
  work: {default: true}
accounts:
  work_outlook_calendar: {source: outlook_calendar, provider: microsoft, method: my_app, vault: work, login: work_outlook_calendar, mcp_url: ""}
  work_outlook: {source: outlook, provider: microsoft, method: my_app, vault: work, login: work_outlook_calendar, mcp_url: ""}
"#;

fn http() -> FakeHttp {
    let utc = |d: Duration| {
        (Utc::now() + d)
            .format("%Y-%m-%dT%H:%M:%S.0000000")
            .to_string()
    };
    let received = (Utc::now() - Duration::hours(1)).to_rfc3339_opts(SecondsFormat::Secs, true);
    FakeHttp::default()
        .route(
            "GET",
            "/calendarView?",
            json!({"value": [{
                "id": "AAMkE1", "subject": "견적 회의", "isAllDay": false, "isCancelled": false,
                "start": {"dateTime": utc(Duration::days(2)), "timeZone": "UTC"},
                "end": {"dateTime": utc(Duration::days(2) + Duration::hours(1)), "timeZone": "UTC"},
                "lastModifiedDateTime": received,
                "organizer": {"emailAddress": {"address": "me@contoso.com"}},
                "attendees": [{"type": "required", "emailAddress": {"address": "Bob@Contoso.com"}}]
            }]}),
        )
        .route(
            "GET",
            "/me/calendars?",
            json!({"value": [{"id": "cal-1", "name": "Calendar"}]}),
        )
        .route(
            "GET",
            "/mailFolders/inbox/messages",
            json!({"value": [{
                "id": "AAMkM1", "internetMessageId": "<m1@contoso.com>", "subject": "견적",
                "from": {"emailAddress": {"address": "bob@contoso.com", "name": "Bob"}},
                "toRecipients": [{"emailAddress": {"address": "me@contoso.com"}}],
                "receivedDateTime": received, "bodyPreview": "안녕하세요", "conversationId": "c1"
            }]}),
        )
}

#[tokio::test]
async fn outlook_calendar_and_mail() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let fake = Arc::new(http());
    let env = CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: fake.clone(),
        tokens: Arc::new(
            FakeTokens::default()
                .with("work_outlook_calendar", "ms-token")
                .with("work_outlook", "ms-token"),
        ),
        mailbox: Arc::new(FakeMailbox::new("")),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    };
    let reps = collect_all(&env, Some("outlook_calendar")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    let ev = items::find_by_source(&db.store, "outlook_calendar", "AAMkE1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ev.kind, "event");
    assert_eq!(ev.meta_str("href"), Some("AAMkE1"));
    let links = items::links_of(&db.store, &ev.id).await.unwrap();
    assert_eq!(links.iter().filter(|l| l.rel == "attendee").count(), 1);

    let reps = collect_all(&env, Some("outlook")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(reps[0].counts["inserted"], 1);
    let m = items::find_by_source(&db.store, "outlook", "AAMkM1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(m.kind, "mail");
    assert_eq!(m.meta_str("thread_id"), Some("c1"));
    let from = items::links_of(&db.store, &m.id).await.unwrap();
    assert_eq!(from.iter().filter(|l| l.rel == "from").count(), 1);

    let calls = fake.calls.lock().unwrap().join("\n");
    assert!(calls.contains("receivedDateTime+ge+"), "{calls}");
    assert!(
        calls.contains("graph.microsoft.com/v1.0/me/calendars/cal-1/calendarView?startDateTime=")
    );

    let reps = collect_all(&env, Some("outlook")).await.unwrap();
    assert_eq!(reps[0].counts.get("inserted"), None, "같은 메일은 덮는다");
}
