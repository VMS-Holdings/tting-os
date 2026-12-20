//! 구독한 캘린더 주소(ICS)의 일정. 읽기만 한다. 원문에서 빠지거나 취소된 앞으로의 일정은 거둔다.

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{Duration, Utc};
use tting_task_manager_base::AppResult;
use tting_task_manager_calendar::feed;
use tting_task_manager_store::items;

use crate::Collector;
use crate::caldav::{Place, save_event};
use crate::env::{Account, CollectEnv, Report};

pub(crate) const SOURCE: &str = feed::SOURCE;
const BACK: Duration = Duration::days(14);
const AHEAD: Duration = Duration::days(93);

pub struct Ics;

#[async_trait]
impl Collector for Ics {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let address = env.tokens.secret(&acc.name).await?;
        let text = env.feeds.fetch(&address).await?;
        let name = tting_task_manager_feed::name(&text);
        let now = Utc::now();
        let mut seen = HashSet::new();
        for mut e in feed::expand(&text, now - BACK, now + AHEAD) {
            // 주소마다 UID 가 겹칠 수 있어 계정을 앞에 붙인다.
            let key = e.key();
            e.uid = format!("{}/{}", acc.name, e.uid);
            seen.insert(e.source_id());
            let place = Place {
                source: SOURCE,
                calendar: name.as_deref(),
                href: "",
                etag: None,
                key: Some(key),
            };
            save_event(env, acc, &place, &e, rep).await?;
        }
        for old in items::upcoming(&env.store, &acc.name, "event", now).await? {
            if !seen.contains(&old.source_id) {
                items::retire(&env.store, &old.id, "removed").await?;
                rep.bump("removed");
            }
        }
        Ok(())
    }
}
