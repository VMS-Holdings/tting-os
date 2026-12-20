//! CalDAV 캘린더 일정(네이버 캘린더 등). 계정 `server` · `username` 과 앱 서버가 내주는 비밀번호로 읽기만 한다.
//! 참석자 · 주최자 이메일은 명부 사람으로 잇는다(`attendee` · `from`).

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::json;
use tting_task_manager_base::AppResult;
use tting_task_manager_calendar::dav::Dav;
use tting_task_manager_calendar::ics::{self, Event};
use tting_task_manager_store::items::{self, NewItem};

use crate::Collector;
use crate::common::{save, taken};
use crate::env::{Account, CollectEnv, Report};

pub(crate) const SOURCE: &str = "caldav";
const BACK: Duration = Duration::days(14);
const AHEAD: Duration = Duration::days(93);

pub struct CalDav;

#[async_trait]
impl Collector for CalDav {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let password = env.tokens.secret(&acc.name).await?;
        let (Some(user), Some(server)) = (acc.extra_str("username"), acc.extra_str("server"))
        else {
            return Err(tting_task_manager_accounts::client::not_connected(
                &acc.name,
            ));
        };
        let dav = Dav::new(env.http.as_ref(), &server, &user, password.expose())?;
        let now = Utc::now();
        for cal in dav.calendars().await? {
            rep.bump("calendars");
            for res in dav.events(&cal, now - BACK, now + AHEAD).await? {
                for e in ics::parse(&res.ics) {
                    let place = Place {
                        source: SOURCE,
                        calendar: cal.name.as_deref(),
                        href: &res.href,
                        etag: res.etag.as_deref(),
                        key: Some(e.key()),
                    };
                    save_event(env, acc, &place, &e, rep).await?;
                }
            }
        }
        Ok(())
    }
}

async fn person(env: &CollectEnv, email: &str) -> AppResult<Option<String>> {
    items::person_for(&env.store, "email", email).await
}

/// 일정이 있는 곳: 수집 소스 · 캘린더 이름 · 쓰기 RPC 가 받는 `href` · 판.
pub(crate) struct Place<'a> {
    pub source: &'a str,
    pub calendar: Option<&'a str>,
    pub href: &'a str,
    pub etag: Option<&'a str>,
    /// 다른 길로 온 같은 일정을 알아보는 값
    pub key: Option<String>,
}

pub(crate) async fn save_event(
    env: &CollectEnv,
    acc: &Account,
    place: &Place<'_>,
    e: &Event,
    rep: &mut Report,
) -> AppResult<()> {
    if e.status.as_deref() == Some("CANCELLED") {
        if let Some(old) = items::find_by_source(&env.store, place.source, &e.source_id()).await?
            && old.invalid_at.is_none()
        {
            items::retire(&env.store, &old.id, "cancelled").await?;
        }
        rep.bump("drop:cancelled");
        return Ok(());
    }
    let organizer = match &e.organizer {
        Some(m) => person(env, m).await?,
        None => None,
    };
    let item = NewItem {
        kind: "event".into(),
        title: e.summary.clone(),
        body: e.description.clone(),
        source: place.source.into(),
        source_id: e.source_id(),
        account: Some(acc.name.clone()),
        meta: json!({
            "start": e.start.to_rfc3339(),
            "end": e.end.map(|t| t.to_rfc3339()),
            "all_day": e.all_day,
            "location": e.location,
            "attendees": e.attendees,
            "organizer": e.organizer,
            "calendar": place.calendar,
            "href": place.href,
            "etag": place.etag,
            "account": acc.name,
            "ical_key": place.key,
            "thread_key": format!("calendar:{}", e.uid),
        }),
        created_at: Some(e.start),
        updated_at: e.updated.or(Some(e.start)),
        ..Default::default()
    };
    if let Some(k) = &place.key
        && taken(env, &item, "ical_key", "event", k).await?
    {
        rep.bump("drop:duplicate");
        return Ok(());
    }
    let at = e.updated.unwrap_or(e.start);
    let saved = save(
        &env.store,
        acc,
        rep,
        item,
        organizer.as_deref(),
        "scheduled",
        at,
    )
    .await?;
    for m in &e.attendees {
        if let Some(p) = person(env, m).await?
            && items::add_link(&env.store, &saved.id, &p, "attendee", "collect", None).await?
        {
            rep.bump("attendees");
        }
    }
    Ok(())
}
