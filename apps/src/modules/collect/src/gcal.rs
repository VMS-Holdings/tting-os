//! Google 캘린더(Google 캘린더 MCP, 내 앱 OAuth). 일정 · 참석자 연결은 CalDAV 와 같다.

use async_trait::async_trait;
use chrono::{Duration, Utc};
use tting_task_manager_base::AppResult;
use tting_task_manager_calendar::google::{self, Google};

use crate::Collector;
use crate::caldav::{Place, save_event};
use crate::env::{Account, CollectEnv, Report};

pub(crate) const SOURCE: &str = google::SOURCE;
const BACK: Duration = Duration::days(14);
const AHEAD: Duration = Duration::days(93);
/// 휴일 · 생일 같은 Google 이 만든 구독 캘린더. 사람이 없는 일정뿐이다.
const SYSTEM_CALENDAR: &str = "@group.v.calendar.google.com";

pub struct GoogleCalendar;

#[async_trait]
impl Collector for GoogleCalendar {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let url = acc
            .extra_str("mcp_url")
            .ok_or_else(|| tting_task_manager_accounts::client::not_connected(&acc.name))?;
        let token = env.tokens.access_token(&acc.name, Some(&url)).await?;
        let mut g = Google::open(env.http.as_ref(), &url, &token).await?;
        let now = Utc::now();
        for cal in g.calendars().await? {
            if cal.href.ends_with(SYSTEM_CALENDAR) {
                rep.bump("drop:system_calendar");
                continue;
            }
            rep.bump("calendars");
            for e in g.events(&cal.href, now - BACK, now + AHEAD).await? {
                let href = google::href(&cal.href, &e.uid);
                let etag = e.updated.map(|t| t.to_rfc3339());
                let place = Place {
                    source: SOURCE,
                    calendar: cal.name.as_deref(),
                    href: &href,
                    etag: etag.as_deref(),
                    key: Some(google::ical_key(&e.uid)),
                };
                save_event(env, acc, &place, &e, rep).await?;
            }
        }
        Ok(())
    }
}
