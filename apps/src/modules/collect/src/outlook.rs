//! Outlook(Microsoft Graph, 내 앱 OAuth) 캘린더 · 받은편지함. 캘린더는 CalDAV 와 같은 일정 저장, 메일은 머리 · 미리보기만.
//! 메일 이어 읽을 자리는 마지막으로 받은 시각(`receivedDateTime ge`, 같은 메일은 다시 받아 덮는다).

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_calendar::graph::{self, API, Graph};
use tting_task_manager_mail::{Addr, Mail};
use tting_task_manager_store::ops;

use crate::Collector;
use crate::caldav::{Place, save_event};
use crate::env::{Account, CollectEnv, Report};
use crate::imap::save_mail;

pub(crate) const CALENDAR: &str = graph::SOURCE;
pub(crate) const MAIL: &str = "outlook";
const BACK: Duration = Duration::days(14);
const AHEAD: Duration = Duration::days(93);
const MAIL_SELECT: &str = "id,internetMessageId,subject,from,toRecipients,ccRecipients,receivedDateTime,bodyPreview,conversationId,webLink";
const MAIL_PAGE: u32 = 50;

pub struct OutlookCalendar;
pub struct OutlookMail;

#[async_trait]
impl Collector for OutlookCalendar {
    fn source(&self) -> &'static str {
        CALENDAR
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let token = env.tokens.access_token(&acc.name, None).await?;
        let g = Graph::new(env.http.as_ref(), &token);
        let now = Utc::now();
        for cal in g.calendars().await? {
            rep.bump("calendars");
            for e in g.events(&cal.href, now - BACK, now + AHEAD).await? {
                let etag = e.updated.map(|t| t.to_rfc3339());
                let place = Place {
                    source: CALENDAR,
                    calendar: cal.name.as_deref(),
                    href: &e.uid,
                    etag: etag.as_deref(),
                    key: None,
                };
                save_event(env, acc, &place, &e, rep).await?;
            }
        }
        Ok(())
    }
}

fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn addr(v: &Value) -> Option<Addr> {
    Some(Addr {
        email: text(v, "/emailAddress/address")
            .filter(|e| e.contains('@'))?
            .to_ascii_lowercase(),
        name: text(v, "/emailAddress/name"),
    })
}

fn addrs(v: &Value, key: &str) -> Vec<Addr> {
    v.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(addr)
        .collect()
}

pub(crate) fn mail(v: &Value) -> Mail {
    Mail {
        message_id: text(v, "/internetMessageId")
            .as_deref()
            .and_then(tting_task_manager_mail::compose::message_id),
        subject: text(v, "/subject"),
        from: v.get("from").and_then(addr),
        to: addrs(v, "toRecipients"),
        cc: addrs(v, "ccRecipients"),
        date: text(v, "/receivedDateTime")
            .and_then(|d| DateTime::parse_from_rfc3339(&d).ok())
            .map(|d| d.to_utc()),
        text: text(v, "/bodyPreview"),
        ..Default::default()
    }
}

#[async_trait]
impl Collector for OutlookMail {
    fn source(&self) -> &'static str {
        MAIL
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let token = env.tokens.access_token(&acc.name, None).await?;
        let g = Graph::new(env.http.as_ref(), &token);
        let sub = ops::ensure_subscription(&env.store, &acc.name, MAIL, "account", &acc.name, None)
            .await?;
        let since = ops::get_cursor(&env.store, &sub.id)
            .await?
            .and_then(|c| DateTime::parse_from_rfc3339(&c).ok())
            .map(|d| d.to_utc())
            .unwrap_or_else(|| Utc::now() - BACK);
        let filter: String = url::form_urlencoded::byte_serialize(
            format!("receivedDateTime ge {}", since.format("%Y-%m-%dT%H:%M:%SZ")).as_bytes(),
        )
        .collect();
        let url = format!(
            "{API}/me/mailFolders/inbox/messages?$select={MAIL_SELECT}&$filter={filter}&$orderby=receivedDateTime%20asc&$top={MAIL_PAGE}"
        );
        let mut latest = since;
        for v in g.pages(url).await? {
            let Some(id) = text(&v, "/id") else { continue };
            let m = mail(&v);
            latest = latest.max(m.date.unwrap_or(latest));
            let extra =
                json!({"thread_id": text(&v, "/conversationId"), "url": text(&v, "/webLink")});
            save_mail(env, acc, MAIL, id, &m, extra, rep).await?;
        }
        let next = latest.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        ops::set_sync(&env.store, &sub.id, Some(&next), "ok", None).await
    }
}
