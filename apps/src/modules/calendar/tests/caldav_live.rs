//! 실제 CalDAV 서버로 읽기 · 만들기 · 고치기 · 지우기. 로컬 Radicale 등으로 돌린다:
//! `TTING_TASK_MANAGER_CALDAV_TEST_URL=http://127.0.0.1:5232 TTING_TASK_MANAGER_CALDAV_TEST_USER=.. TTING_TASK_MANAGER_CALDAV_TEST_PASSWORD=.. cargo test -p tting-task-manager-calendar --test caldav_live -- --ignored`

use std::sync::Arc;

use chrono::{Duration, Utc};
use tting_task_manager_calendar::ics::{Fields, When};
use tting_task_manager_calendar::{CreateArgs, DeleteArgs, Env, RangeArgs, UpdateArgs};
use tting_task_manager_mcp::{Body, Http, LiveHttp};
use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretStore, SecretString};

fn var(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k}"))
}

async fn env(write: bool) -> Env {
    let (url, user, pass) = (
        var("TTING_TASK_MANAGER_CALDAV_TEST_URL"),
        var("TTING_TASK_MANAGER_CALDAV_TEST_USER"),
        var("TTING_TASK_MANAGER_CALDAV_TEST_PASSWORD"),
    );
    let cfg: tting_task_manager_config::Config = tting_task_manager_config::parse(&format!(
        "connections:\n  c1: {{name: 개인, provider: caldav, setup: app_password, username: {user}}}\naccounts:\n  w_caldav: {{source: caldav, connection: c1, server: '{url}', write: {write}}}\n"
    ))
    .unwrap();
    let secrets = Arc::new(MemoryStore::default());
    secrets
        .set(
            &SecretKey::parse("connections/c1/password").unwrap(),
            SecretString::new(pass),
        )
        .await
        .unwrap();
    Env {
        cfg,
        secrets,
        http: Arc::new(LiveHttp::default()),
        tokens: Arc::new(NoTokens),
        feeds: Arc::new(tting_task_manager_feed::LiveFeeds::default()),
    }
}

struct NoTokens;

#[async_trait::async_trait]
impl tting_task_manager_accounts::client::Tokens for NoTokens {
    async fn access_token(
        &self,
        account: &str,
        _: Option<&str>,
    ) -> tting_task_manager_base::AppResult<String> {
        Err(tting_task_manager_accounts::client::not_connected(account))
    }
}

#[tokio::test]
#[ignore]
async fn read_create_update_delete() {
    let (url, user, pass) = (
        var("TTING_TASK_MANAGER_CALDAV_TEST_URL"),
        var("TTING_TASK_MANAGER_CALDAV_TEST_USER"),
        var("TTING_TASK_MANAGER_CALDAV_TEST_PASSWORD"),
    );
    let auth = format!(
        "Basic {}",
        tting_task_manager_accounts::oauth::basic_auth(&user, &pass)
    );
    let cal = format!(
        "{}/{user}/t-{}/",
        url.trim_end_matches('/'),
        tting_task_manager_base::ids::new_id().to_lowercase()
    );
    let made = LiveHttp::default()
        .exchange(
            "MKCALENDAR",
            &cal,
            &[("Authorization".into(), auth)],
            None::<Body>,
        )
        .await
        .unwrap();
    assert!(made.ok(), "MKCALENDAR {}", made.status);

    let off = env(false).await;
    let cals = tting_task_manager_calendar::list(&off, None).await.unwrap();
    assert!(
        cals[0].calendars.iter().any(|c| cal.ends_with(&c.href)),
        "{cals:?}"
    );
    let start = Utc::now() + Duration::days(2);
    let fields = Fields {
        title: Some("통합 시험".into()),
        start: Some(When::At(start)),
        attendees: Some(vec!["bob@acme.com".into()]),
        ..Default::default()
    };
    let href_cal = cals[0]
        .calendars
        .iter()
        .find(|c| cal.ends_with(&c.href))
        .unwrap()
        .href
        .clone();
    let denied = tting_task_manager_calendar::create(
        &off,
        CreateArgs {
            account: None,
            calendar: Some(href_cal.clone()),
            fields: fields.clone(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(denied.key(), Some("server.error.calendar_write_off"));

    let on = env(true).await;
    let made = tting_task_manager_calendar::create(
        &on,
        CreateArgs {
            account: None,
            calendar: Some(href_cal),
            fields,
        },
    )
    .await
    .unwrap();
    assert_eq!(made.event.summary.as_deref(), Some("통합 시험"));
    let range = RangeArgs {
        account: None,
        from: Utc::now(),
        to: Utc::now() + Duration::days(7),
    };
    let found = tting_task_manager_calendar::events(&on, &range)
        .await
        .unwrap();
    let ev = found
        .iter()
        .find(|e| e.href == made.href)
        .expect("created event is listed");
    assert_eq!(ev.event.attendees, vec!["bob@acme.com"]);

    let changed = tting_task_manager_calendar::update(
        &on,
        UpdateArgs {
            account: None,
            href: made.href.clone(),
            etag: ev.etag.clone(),
            fields: Fields {
                title: Some("바뀐 제목".into()),
                ..Default::default()
            },
        },
    )
    .await
    .unwrap();
    assert_eq!(changed.event.summary.as_deref(), Some("바뀐 제목"));
    let stale = tting_task_manager_calendar::update(
        &on,
        UpdateArgs {
            account: None,
            href: made.href.clone(),
            etag: ev.etag.clone(),
            fields: Fields {
                title: Some("옛 판".into()),
                ..Default::default()
            },
        },
    )
    .await
    .unwrap_err();
    assert_eq!(stale.key(), Some("server.error.calendar_event_changed"));

    tting_task_manager_calendar::delete(
        &on,
        DeleteArgs {
            account: None,
            href: made.href.clone(),
            etag: None,
        },
    )
    .await
    .unwrap();
    let after = tting_task_manager_calendar::events(&on, &range)
        .await
        .unwrap();
    assert!(after.iter().all(|e| e.href != made.href));
}
