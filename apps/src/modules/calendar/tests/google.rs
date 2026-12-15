//! Google 캘린더 MCP 도구로 읽기 · 만들기 · 고치기 · 지우기. 가짜 MCP 서버(testkit)에 붙는다.

use std::sync::{Arc, Mutex};

use chrono::{TimeZone, Utc};
use serde_json::{Value, json};
use tting_os_accounts::client::Tokens;
use tting_os_accounts::oauth::TokenBundle;
use tting_os_base::AppResult;
use tting_os_calendar::ics::{Fields, When};
use tting_os_calendar::{CreateArgs, DeleteArgs, Env, RangeArgs, UpdateArgs};
use tting_os_mcp::{Body, Http, LiveHttp};
use tting_os_secrets::MemoryStore;
use tting_os_testkit::oauth::{FakeAuth, Shape};

struct Fixed(String);

#[async_trait::async_trait]
impl Tokens for Fixed {
    async fn access_token(&self, _: &str, _: Option<&str>) -> AppResult<String> {
        Ok(self.0.clone())
    }
}

fn ev(id: &str, summary: &str, updated: &str) -> Value {
    json!({
        "id": id, "summary": summary, "status": "confirmed", "updated": updated,
        "start": {"dateTime": "2026-12-16T10:00:00+09:00"},
        "end": {"dateTime": "2026-12-16T11:00:00+09:00"},
        "attendees": [{"email": "bob@acme.com"}]
    })
}

async fn token(base: &str) -> String {
    let form = ["authorization_code", "c", "v", "r"];
    let r = LiveHttp::default()
        .exchange(
            "POST",
            &format!("{base}/token"),
            &[],
            Some(Body::Form(
                ["grant_type", "code", "code_verifier", "resource"]
                    .iter()
                    .zip(form)
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            )),
        )
        .await
        .unwrap();
    r.json()["access_token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn google_calendar_through_mcp_tools() {
    let calls: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let rec = |name: &'static str, out: Value| {
        let calls = calls.clone();
        move |a: &Value| {
            calls.lock().unwrap().push((name.to_string(), a.clone()));
            out.clone()
        }
    };
    let f = FakeAuth::new(Shape::default())
        .tool(
            "list_calendars",
            rec(
                "list_calendars",
                json!({"calendars": [{"id": "me@acme.com", "summary": "나"}]}),
            ),
        )
        .tool(
            "list_events",
            rec(
                "list_events",
                json!({"events": [ev("e1", "주간 회의", "2026-12-15T01:00:00Z")]}),
            ),
        )
        .tool(
            "get_event",
            rec("get_event", ev("e1", "주간 회의", "2026-12-15T01:00:00Z")),
        )
        .tool(
            "create_event",
            rec("create_event", ev("e2", "점심", "2026-12-15T02:00:00Z")),
        )
        .tool(
            "update_event",
            rec(
                "update_event",
                ev("e1", "회의 (옮김)", "2026-12-15T03:00:00Z"),
            ),
        )
        .tool("delete_event", rec("delete_event", json!({})))
        .serve_with(axum::Router::new())
        .await;
    let base = f.base();
    let secrets = Arc::new(MemoryStore::default());
    let mk = |write: bool| {
        let secrets = secrets.clone();
        let base = base.clone();
        async move {
            let b = TokenBundle {
                access_token: "unused".into(),
                write,
                ..Default::default()
            };
            tting_os_accounts::store::save_bundle(secrets.as_ref(), "w_gcal", &b)
                .await
                .unwrap();
            Env {
                cfg: serde_yaml::from_str(&format!(
                    "accounts:\n  w_gcal: {{source: gcal, provider: google, method: my_app, mcp_url: '{base}/mcp'}}\n"
                ))
                .unwrap(),
                secrets,
                http: Arc::new(LiveHttp::default()),
                tokens: Arc::new(Fixed(token(&base).await)),
            }
        }
    };

    let ro = mk(false).await;
    let from = Utc.with_ymd_and_hms(2026, 12, 15, 0, 0, 0).unwrap();
    let got = tting_os_calendar::events(
        &ro,
        &RangeArgs {
            account: None,
            from,
            to: from + chrono::Duration::days(7),
        },
    )
    .await
    .unwrap();
    assert_eq!(got[0].href, "me@acme.com/e1");
    assert_eq!(got[0].event.attendees, vec!["bob@acme.com"]);
    let fields = Fields {
        title: Some("점심".into()),
        start: Some(When::At(
            Utc.with_ymd_and_hms(2026, 12, 16, 3, 0, 0).unwrap(),
        )),
        attendees: Some(vec!["Kim@Acme.com".into()]),
        ..Default::default()
    };
    let e = tting_os_calendar::create(
        &ro,
        CreateArgs {
            account: None,
            calendar: None,
            fields: fields.clone(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(e.key(), Some("server.error.calendar_write_off"));

    let rw = mk(true).await;
    let made = tting_os_calendar::create(
        &rw,
        CreateArgs {
            account: None,
            calendar: None,
            fields,
        },
    )
    .await
    .unwrap();
    assert_eq!(made.href, "primary/e2");
    let stale = tting_os_calendar::update(
        &rw,
        UpdateArgs {
            account: None,
            href: "me@acme.com/e1".into(),
            etag: Some("2026-12-01T00:00:00+00:00".into()),
            fields: Fields::default(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(stale.key(), Some("server.error.calendar_event_changed"));
    let moved = tting_os_calendar::update(
        &rw,
        UpdateArgs {
            account: None,
            href: "me@acme.com/e1".into(),
            etag: got[0].etag.clone(),
            fields: Fields {
                title: Some("회의 (옮김)".into()),
                attendees: Some(vec!["kim@acme.com".into()]),
                ..Default::default()
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(moved.event.summary.as_deref(), Some("회의 (옮김)"));
    tting_os_calendar::delete(
        &rw,
        DeleteArgs {
            account: None,
            href: "me@acme.com/e1".into(),
            etag: None,
        },
    )
    .await
    .unwrap();

    let calls = calls.lock().unwrap();
    let args = |n: &str| {
        calls
            .iter()
            .filter(|(c, _)| c == n)
            .map(|(_, a)| a.clone())
            .collect::<Vec<_>>()
    };
    let list = &args("list_events")[0];
    assert_eq!(list["calendarId"], "me@acme.com");
    assert_eq!(list["startTime"], "2026-12-15T09:00:00");
    assert_eq!(list["timeZone"], "Asia/Seoul");
    let create = &args("create_event")[0];
    assert_eq!(create["calendarId"], "primary");
    assert_eq!(create["startTime"], "2026-12-16T12:00:00");
    assert_eq!(create["endTime"], "2026-12-16T13:00:00");
    assert_eq!(create["attendees"], json!([{"email": "kim@acme.com"}]));
    let update = &args("update_event")[0];
    assert_eq!(update["eventId"], "e1");
    assert_eq!(update["addedAttendees"], json!([{"email": "kim@acme.com"}]));
    assert_eq!(update["removedAttendeeEmails"], json!(["bob@acme.com"]));
    assert_eq!(args("delete_event")[0]["eventId"], "e1");
}
