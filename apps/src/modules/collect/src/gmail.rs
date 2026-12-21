//! Gmail 받은편지함(Gmail MCP, 내 앱 OAuth). 스레드 검색의 메일 머리 · 요약만 받는다(본문은 받지 않는다).
//! 이어 읽을 자리는 받은 날짜(`after:YYYY/MM/DD`, 그 날 0시부터라 같은 날은 다시 받아 덮는다).

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_mail::{Addr, Mail};
use tting_task_manager_store::ops;

use crate::Collector;
use crate::env::{Account, CollectEnv, Report};
use crate::imap::save_mail;

pub(crate) const SOURCE: &str = "gmail";
const FIRST_DAYS: i64 = 14;
const PAGE: u32 = 50;
const PAGES_MAX: usize = 4;
const AUTOMATED_LABELS: [&str; 4] = [
    "CATEGORY_PROMOTIONS",
    "CATEGORY_SOCIAL",
    "CATEGORY_UPDATES",
    "CATEGORY_FORUMS",
];

pub struct Gmail;

fn text(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn addrs(m: &Value, key: &str) -> Vec<Addr> {
    let names: Vec<(String, String)> = m
        .get("addressDisplayNames")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| {
            Some((
                text(n, "emailAddress")?.to_ascii_lowercase(),
                text(n, "displayName")?,
            ))
        })
        .collect();
    let list = match m.get(key) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    };
    list.into_iter()
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| e.contains('@'))
        .map(|email| Addr {
            name: names
                .iter()
                .find(|(e, _)| *e == email)
                .map(|(_, n)| n.clone()),
            email,
        })
        .collect()
}

/// 받은편지함에 있는 메일만. 내가 보낸 답장은 같은 스레드여도 뺀다.
pub(crate) fn mail(m: &Value) -> Option<Mail> {
    let labels: Vec<&str> = m
        .get("labelIds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !labels.contains(&"INBOX") {
        return None;
    }
    Some(Mail {
        message_id: text(m, "id"),
        subject: text(m, "subject"),
        from: addrs(m, "sender").into_iter().next(),
        to: addrs(m, "toRecipients"),
        cc: addrs(m, "ccRecipients"),
        date: text(m, "date")
            .and_then(|d| DateTime::parse_from_rfc3339(&d).ok())
            .map(|d| d.to_utc()),
        text: text(m, "snippet").map(|t| tting_task_manager_mail::without_filler(&t)),
        automated: labels.iter().any(|l| AUTOMATED_LABELS.contains(l)),
        ..Default::default()
    })
}

#[async_trait]
impl Collector for Gmail {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let mut s = acc.mcp(env.http.as_ref(), env.tokens.as_ref()).await?;
        let sub =
            ops::ensure_subscription(&env.store, &acc.name, SOURCE, "account", &acc.name, None)
                .await?;
        let since = ops::get_cursor(&env.store, &sub.id)
            .await?
            .and_then(|c| NaiveDate::parse_from_str(&c, "%Y-%m-%d").ok())
            .unwrap_or_else(|| {
                tting_task_manager_base::time::today_kst() - Duration::days(FIRST_DAYS)
            });
        let mut latest: Option<DateTime<Utc>> = None;
        let mut page: Option<String> = None;
        for _ in 0..PAGES_MAX {
            let mut args = json!({
                "query": format!("in:inbox after:{}", since.format("%Y/%m/%d")),
                "view": "THREAD_VIEW_MINIMAL",
                "pageSize": PAGE,
            });
            if let Some(p) = &page {
                args["pageToken"] = json!(p);
            }
            let v = s.call("search_threads", args).await?;
            for t in v
                .get("threads")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let thread = text(t, "id");
                for m in t
                    .get("messages")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(mail) = mail(m) else { continue };
                    let Some(id) = mail.message_id.clone() else {
                        continue;
                    };
                    latest = latest.max(mail.date);
                    let extra = json!({"thread_id": thread, "url": text(m, "viewUrl")});
                    save_mail(env, acc, SOURCE, id, &mail, extra, rep).await?;
                }
            }
            page = text(&v, "nextPageToken");
            if page.is_none() {
                break;
            }
        }
        let next = latest
            .map(tting_task_manager_base::time::kst_date)
            .map_or(since, |d| d.max(since));
        ops::set_sync(&env.store, &sub.id, Some(&next.to_string()), "ok", None).await
    }
}
