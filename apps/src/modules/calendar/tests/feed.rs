//! 구독한 캘린더 주소: 정적 ICS 서버에서 읽고, 쓰기는 거절한다.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use tting_task_manager_accounts::client::Tokens;
use tting_task_manager_base::AppResult;
use tting_task_manager_calendar::{CreateArgs, Env, RangeArgs};
use tting_task_manager_feed::LiveFeeds;
use tting_task_manager_mcp::LiveHttp;
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};

struct NoTokens;

#[async_trait::async_trait]
impl Tokens for NoTokens {
    async fn access_token(&self, _: &str, _: Option<&str>) -> AppResult<String> {
        unreachable!()
    }
}

#[tokio::test]
async fn reads_a_subscribed_calendar() {
    let text = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:팀 일정\r\nBEGIN:VEVENT\r\nUID:daily\r\nSUMMARY:스탠드업\r\nDTSTART;TZID=Asia/Seoul:20260301T093000\r\nDTEND;TZID=Asia/Seoul:20260301T094500\r\nRRULE:FREQ=DAILY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let app =
        axum::Router::new().route("/s/a.ics", axum::routing::get(move || async move { text }));
    let base = tting_task_manager_testkit::serve(app).await;
    let secrets = Arc::new(MemoryStore::default());
    let key = SecretKey::parse("connections/team/url").unwrap();
    secrets
        .set(&key, SecretString::new(format!("{base}/s/a.ics")))
        .await
        .unwrap();
    let env = Env {
        cfg: tting_task_manager_config::parse(
            "connections:\n  team: {name: 팀, provider: ics, setup: secret_url}\naccounts:\n  w_ics: {source: ics, connection: team, write: true}\n",
        )
        .unwrap(),
        secrets,
        http: Arc::new(LiveHttp::default()),
        tokens: Arc::new(NoTokens),
        feeds: Arc::new(LiveFeeds::loopback()),
    };
    let cals = tting_task_manager_calendar::list(&env, None).await.unwrap();
    assert_eq!(cals[0].calendars[0].name.as_deref(), Some("팀 일정"));
    let week = |from: &str| {
        let from: DateTime<Utc> = from.parse().unwrap();
        RangeArgs {
            account: Some("팀".into()),
            from,
            to: from + Duration::days(7),
        }
    };
    let range = week("2026-04-01T00:00:00Z");
    let events = tting_task_manager_calendar::events(&env, &range)
        .await
        .unwrap();
    assert_eq!(events.len(), 7);
    // 09:40 KST: 09:30 에 시작해 아직 안 끝난 것도 들어간다
    let during = week("2026-04-01T00:40:00Z");
    let with_current = tting_task_manager_calendar::events(&env, &during)
        .await
        .unwrap();
    assert_eq!(with_current.len(), 8);
    assert!(!serde_json::to_string(&events).unwrap().contains("/s/a.ics"));
    let new = |account: serde_json::Value| -> CreateArgs {
        serde_json::from_value(
            json!({"account": account, "title": "x", "start": "2026-12-20T00:00:00Z"}),
        )
        .unwrap()
    };
    let e = tting_task_manager_calendar::create(&env, new(json!("팀"))).await;
    assert_eq!(e.unwrap_err().key(), Some("server.error.account_read_only"));
    let e = tting_task_manager_calendar::create(&env, new(json!(null))).await;
    assert_eq!(
        e.unwrap_err().key(),
        Some("server.error.calendar_no_account")
    );
}
