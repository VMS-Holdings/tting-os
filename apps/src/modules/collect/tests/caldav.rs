//! CalDAV 수집기 vs 녹화 응답: 일정 → `event` · 참석자 이메일 → 명부 사람 `attendee`, 주최자 → `from`.

use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::json;
use tting_task_manager_collect::fake::{FakeHttp, FakeTokens};
use tting_task_manager_collect::{CollectEnv, collect_all};
use tting_task_manager_store::items;

const CONFIG: &str = r#"
people:
  - {handle: me, name: 나, me: true, email: me@acme.com}
  - {handle: bob, name: Bob, email: Bob@Acme.com}
vaults:
  work: {default: true}
accounts:
  work_caldav: {source: caldav, provider: naver, method: password, vault: work, username: me, server: "https://caldav.calendar.naver.com"}
"#;

fn ics(start: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:ev-1\r\nDTSTART:{start}\r\nSUMMARY:주간 회의\r\nORGANIZER:mailto:me@acme.com\r\nATTENDEE:mailto:bob@acme.com\r\nATTENDEE:mailto:stranger@x.com\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:ev-2\r\nDTSTART:{start}\r\nSUMMARY:취소된 일정\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

fn http(start: &str) -> FakeHttp {
    let multi = |inner: &str| json!({"__status": 207, "__body": format!(r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">{inner}</d:multistatus>"#)});
    FakeHttp::default()
        .route("PROPFIND", "calendar-home-set", multi(r#"<d:response><d:href>/principals/me/</d:href><d:propstat><d:prop><c:calendar-home-set><d:href>/calendars/me/</d:href></c:calendar-home-set></d:prop></d:propstat></d:response>"#))
        .route("PROPFIND", "resourcetype", multi(r#"<d:response><d:href>/calendars/me/work/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>업무</d:displayname></d:prop></d:propstat></d:response>"#))
        .route("PROPFIND", "current-user-principal", multi(r#"<d:response><d:href>/</d:href><d:propstat><d:prop><d:current-user-principal><d:href>/principals/me/</d:href></d:current-user-principal></d:prop></d:propstat></d:response>"#))
        .route("REPORT", "/calendars/me/work/", multi(&format!(
            r#"<d:response><d:href>/calendars/me/work/ev-1.ics</d:href><d:propstat><d:prop><d:getetag>"e1"</d:getetag><c:calendar-data><![CDATA[{}]]></c:calendar-data></d:prop></d:propstat></d:response>"#,
            ics(start)
        )))
}

#[tokio::test]
async fn events_link_roster_people() {
    let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::Memory).await;
    let start = (Utc::now() + Duration::days(3))
        .format("%Y%m%dT010000Z")
        .to_string();
    let fake = Arc::new(http(&start));
    let env = CollectEnv {
        store: db.store.clone(),
        config: serde_yaml::from_str(CONFIG).unwrap(),
        http: fake.clone(),
        tokens: Arc::new(FakeTokens::default().with("work_caldav", "app-password")),
        mailbox: Arc::new(tting_task_manager_mail::LiveMailbox),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::loopback()),
        kakaotalk: Arc::new(tting_task_manager_kakaotalk::fake::Fake::default()),
        teams: Arc::new(tting_task_manager_teams::fake::Fake::default()),
        chats: Arc::new(tting_task_manager_chats::fake::Fake::default()),
    };
    let reps = collect_all(&env, Some("caldav")).await.unwrap();
    assert_eq!(reps[0].status, "ok", "{:?}", reps[0].note);
    assert_eq!(reps[0].counts["drop:cancelled"], 1);
    let ev = items::find_by_source(&db.store, "caldav", "ev-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ev.kind, "event");
    assert_eq!(ev.meta_str("href"), Some("/calendars/me/work/ev-1.ics"));
    assert_eq!(ev.meta_str("etag"), Some("\"e1\""));
    assert_eq!(ev.meta_str("calendar"), Some("업무"));
    let links = items::links_of(&db.store, &ev.id).await.unwrap();
    let to = |rel: &str| {
        links
            .iter()
            .filter(|l| l.rel == rel && l.dir == "out")
            .count()
    };
    assert_eq!(to("attendee"), 1, "명부에 있는 bob 만");
    assert_eq!(to("from"), 1, "주최자 me");
    let calls = fake.calls.lock().unwrap().join("\n");
    assert!(calls.contains("PROPFIND https://caldav.calendar.naver.com/ "));
    assert!(
        !calls.contains("app-password"),
        "비밀번호는 본문 · 주소에 없다"
    );

    let today = tting_task_manager_base::time::today_kst();
    let conns = tting_task_manager_store::query::connections(
        &db.store,
        today,
        today + Duration::days(10),
        50,
    )
    .await
    .unwrap();
    assert!(
        conns
            .iter()
            .any(|c| c.kind == "event" && c.handles.contains(&"bob".to_string())),
        "{conns:?}"
    );
}
