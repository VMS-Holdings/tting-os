//! Microsoft Graph 캘린더 백엔드: 읽기 · 만들기 · 옛 판 거절 · 고치기 · 지우기 (녹화 응답).

use std::sync::Arc;

use chrono::{TimeZone, Utc};
use serde_json::json;
use tting_os_accounts::client::Tokens;
use tting_os_accounts::oauth::TokenBundle;
use tting_os_base::AppResult;
use tting_os_calendar::ics::{Fields, When};
use tting_os_calendar::{CreateArgs, DeleteArgs, Env, RangeArgs, UpdateArgs};
use tting_os_mcp::fake::FakeHttp;
use tting_os_secrets::MemoryStore;

struct Fixed;

#[async_trait::async_trait]
impl Tokens for Fixed {
    async fn access_token(&self, _: &str, _: Option<&str>) -> AppResult<String> {
        Ok("ms-token".into())
    }
}

fn ev(subject: &str, modified: &str) -> serde_json::Value {
    json!({"id": "AAMk/E1=", "subject": subject, "isAllDay": false,
           "start": {"dateTime": "2026-12-16T01:00:00.0000000", "timeZone": "UTC"},
           "end": {"dateTime": "2026-12-16T02:00:00.0000000", "timeZone": "UTC"},
           "lastModifiedDateTime": modified,
           "attendees": [{"type": "required", "emailAddress": {"address": "bob@contoso.com"}}]})
}

#[tokio::test]
async fn graph_calendar() {
    let fake = Arc::new(
        FakeHttp::default()
            .route(
                "GET",
                "/calendarView?",
                json!({"value": [ev("주간 회의", "2026-12-15T01:00:00Z")]}),
            )
            .route(
                "GET",
                "/me/calendars?",
                json!({"value": [{"id": "cal-1", "name": "Calendar"}]}),
            )
            .route(
                "GET",
                "/me/events/AAMk%2FE1%3D?",
                ev("주간 회의", "2026-12-15T01:00:00Z"),
            )
            .route("POST", "/me/events", ev("점심", "2026-12-15T02:00:00Z"))
            .route(
                "PATCH",
                "/me/events/AAMk%2FE1%3D",
                ev("옮김", "2026-12-15T03:00:00Z"),
            )
            .route(
                "DELETE",
                "/me/events/AAMk%2FE1%3D",
                json!({"__status": 204}),
            ),
    );
    let secrets = Arc::new(MemoryStore::default());
    let b = TokenBundle {
        access_token: "unused".into(),
        write: true,
        ..Default::default()
    };
    tting_os_accounts::store::save_bundle(secrets.as_ref(), "w_cal", &b)
        .await
        .unwrap();
    let env = Env {
        cfg: serde_yaml::from_str("accounts:\n  w_cal: {source: outlook_calendar, provider: microsoft, method: my_app, mcp_url: ''}\n").unwrap(),
        secrets,
        http: fake.clone(),
        tokens: Arc::new(Fixed),
    };
    let from = Utc.with_ymd_and_hms(2026, 12, 15, 0, 0, 0).unwrap();
    let got = tting_os_calendar::events(
        &env,
        &RangeArgs {
            account: None,
            from,
            to: from + chrono::Duration::days(7),
        },
    )
    .await
    .unwrap();
    assert_eq!(got[0].href, "AAMk/E1=");
    let made = tting_os_calendar::create(
        &env,
        CreateArgs {
            account: None,
            calendar: None,
            fields: Fields {
                title: Some("점심".into()),
                start: Some(When::At(
                    Utc.with_ymd_and_hms(2026, 12, 16, 3, 0, 0).unwrap(),
                )),
                ..Default::default()
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(made.event.summary.as_deref(), Some("점심"));
    let stale = tting_os_calendar::update(
        &env,
        UpdateArgs {
            account: None,
            href: "AAMk/E1=".into(),
            etag: Some("2026-01-01T00:00:00+00:00".into()),
            fields: Fields::default(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(stale.key(), Some("server.error.calendar_event_changed"));
    let moved = tting_os_calendar::update(
        &env,
        UpdateArgs {
            account: None,
            href: "AAMk/E1=".into(),
            etag: got[0].etag.clone(),
            fields: Fields {
                title: Some("옮김".into()),
                ..Default::default()
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(moved.event.summary.as_deref(), Some("옮김"));
    tting_os_calendar::delete(
        &env,
        DeleteArgs {
            account: None,
            href: "AAMk/E1=".into(),
            etag: None,
        },
    )
    .await
    .unwrap();
    let calls = fake.calls.lock().unwrap().join("\n");
    assert!(
        calls.contains("POST https://graph.microsoft.com/v1.0/me/events {"),
        "{calls}"
    );
    assert!(calls.contains("\"timeZone\":\"Asia/Seoul\""));
    assert!(calls.contains(
        "PATCH https://graph.microsoft.com/v1.0/me/events/AAMk%2FE1%3D {\"subject\":\"옮김\"}"
    ));
}
