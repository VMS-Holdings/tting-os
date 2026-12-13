//! Google Calendar · Gmail (REST, 계정 `token_file` 의 OAuth 토큰). 메일은 서비스 알림만 남긴다.

use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_store::items::NewItem;
use tting_os_store::{items, ops};

use crate::Collector;
use crate::common::{parse_time, ptr_str, save};
use crate::env::{Account, CollectEnv, Report};

pub const CAL_API: &str = "https://www.googleapis.com/calendar/v3/";
pub const GMAIL_API: &str = "https://gmail.googleapis.com/gmail/v1/users/me/";
/// 메일 조회 창 최대 길이.
pub const MAIL_WINDOW_MAX: Duration = Duration::days(3);

/// 버린 이유 (collect_runs.counts 에 `drop:<이유>` 로 남는다).
pub const DROP_REASONS: [&str; 7] = [
    "no_sender",
    "github_own",
    "github_not_pr_comment",
    "calendar_invite",
    "newsletter",
    "not_service",
    "personal",
];

const SERVICES: [(&str, &str); 7] = [
    ("linear.app", "linear"),
    ("notion.so", "notion"),
    ("figma.com", "figma"),
    ("sentry.io", "sentry"),
    ("atlassian.net", "jira"),
    ("vercel.com", "vercel"),
    ("slack.com", "slack"),
];

/// 메일 머리 몇 개.
#[derive(Debug, Clone, Default)]
pub struct MailMeta {
    pub from: String,
    pub subject: String,
    pub headers: BTreeMap<String, String>,
}

impl MailMeta {
    pub fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .get(&k.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// 서비스 알림이면 Ok(서비스), 아니면 Err(DROP_REASONS 중 하나).
pub fn classify_mail(m: &MailMeta, me_github: Option<&str>) -> Result<&'static str, &'static str> {
    let from = m.from.to_ascii_lowercase();
    if from.trim().is_empty() {
        return Err("no_sender");
    }
    if from.contains("notifications@github.com") || from.contains("noreply@github.com") {
        let sender = m.header("x-github-sender").unwrap_or("");
        if me_github.is_some_and(|me| me.eq_ignore_ascii_case(sender)) {
            return Err("github_own");
        }
        let reason = m.header("x-github-reason").unwrap_or("");
        let is_pr = m.subject.contains("(PR #") || m.subject.contains("Pull Request");
        // 타인의 PR 코멘트만 통과
        return if is_pr
            && matches!(
                reason,
                "comment" | "mention" | "author" | "review_requested" | "team_mention"
            )
            && !sender.is_empty()
        {
            Ok("github")
        } else {
            Err("github_not_pr_comment")
        };
    }
    if from.contains("calendar-notification@google.com")
        || m.subject.starts_with("Invitation:")
        || m.subject.starts_with("초대:")
    {
        return Err("calendar_invite");
    }
    if let Some((_, s)) = SERVICES.iter().find(|(d, _)| from.contains(d)) {
        return Ok(s);
    }
    if m.header("list-unsubscribe").is_some() || m.header("list-id").is_some() {
        return Err("newsletter");
    }
    if from.contains("@gmail.com") || from.contains("@naver.com") {
        return Err("personal");
    }
    Err("not_service")
}

async fn token(acc: &Account) -> AppResult<String> {
    let path = acc
        .extra_str("token_file")
        .ok_or_else(|| AppError::unavailable(format!("{}: token_file is not set", acc.name)))?;
    let path = shellexpand_home(&path);
    let text = tokio::fs::read_to_string(&path).await.map_err(|_| {
        AppError::unavailable(format!("{}: token file not found ({path})", acc.name))
    })?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| AppError::invalid(format!("token file JSON: {e}")))?;
    v.get("access_token")
        .or_else(|| v.get("token"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| AppError::invalid("token file has no access_token"))
}

fn shellexpand_home(p: &str) -> String {
    match p.strip_prefix("~/") {
        Some(rest) => std::env::var("HOME")
            .map(|h| format!("{h}/{rest}"))
            .unwrap_or_else(|_| p.to_string()),
        None => p.to_string(),
    }
}

pub struct Calendar;

fn ev_time(v: &Value, key: &str) -> Option<DateTime<Utc>> {
    parse_time(ptr_str(v, &format!("/{key}/dateTime"))).or_else(|| {
        ptr_str(v, &format!("/{key}/date"))
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .map(|d| tting_os_store::query::kst_day_range(d).0)
    })
}

#[async_trait]
impl Collector for Calendar {
    fn source(&self) -> &'static str {
        "calendar"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let pool = &env.pool;
        let tok = token(acc).await?;
        let sub = ops::ensure_subscription(pool, &acc.name, "calendar", "account", &acc.name, None)
            .await?;
        let now = Utc::now();
        let from = acc
            .collect_from
            .unwrap_or(now - Duration::days(7))
            .max(now - Duration::days(30));
        let mut url = format!(
            "{CAL_API}calendars/primary/events?singleEvents=true&maxResults=250&timeMin={}&timeMax={}",
            crate::slack::urlenc(&from.to_rfc3339()),
            crate::slack::urlenc(&(now + Duration::days(14)).to_rfc3339())
        );
        if let Some(c) = ops::get_cursor(pool, &sub.id).await? {
            url.push_str(&format!("&updatedMin={}", crate::slack::urlenc(&c)));
        }
        let v = env
            .http
            .request(
                "GET",
                &url,
                &[("Authorization".into(), format!("Bearer {tok}"))],
                None,
            )
            .await?;
        for e in v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let id = e
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let Some(start) = ev_time(&e, "start") else {
                continue;
            };
            let emails: Vec<String> = e
                .get("attendees")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|a| a.get("email").and_then(Value::as_str).map(str::to_string))
                .collect();
            let org = match ptr_str(&e, "/organizer/email") {
                Some(o) => items::person_for(pool, "calendar", o).await?,
                None => None,
            };
            let item = save(
                pool,
                acc,
                rep,
                NewItem {
                    kind: "event".into(),
                    title: e.get("summary").and_then(Value::as_str).map(str::to_string),
                    body: e.get("description").and_then(Value::as_str).map(str::to_string),
                    source: "calendar".into(),
                    source_id: id.clone(),
                    account: Some(acc.name.clone()),
                    url: e.get("htmlLink").and_then(Value::as_str).map(str::to_string),
                    status: e.get("status").and_then(Value::as_str).map(str::to_string),
                    meta: json!({"start": start, "end": ev_time(&e, "end"), "attendees": emails, "thread_key": format!("calendar:{id}")}),
                    created_at: Some(start),
                    updated_at: parse_time(e.get("updated").and_then(Value::as_str)),
                    ..Default::default()
                },
                org.as_deref(),
                "meeting",
                start,
            )
            .await?;
            for em in &emails {
                if let Some(pid) = items::person_for(pool, "calendar", em).await? {
                    items::add_link(pool, &item.id, &pid, "attendee", "collect", None).await?;
                }
            }
        }
        ops::set_sync(pool, &sub.id, Some(&now.to_rfc3339()), "ok", None).await?;
        Ok(())
    }
}

pub struct Gmail;

fn headers_of(msg: &Value) -> MailMeta {
    let mut m = MailMeta::default();
    for h in msg
        .pointer("/payload/headers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(k), Some(v)) = (
            h.get("name").and_then(Value::as_str),
            h.get("value").and_then(Value::as_str),
        ) else {
            continue;
        };
        m.headers.insert(k.to_ascii_lowercase(), v.to_string());
    }
    m.from = m.header("from").unwrap_or("").to_string();
    m.subject = m.header("subject").unwrap_or("").to_string();
    m
}

#[async_trait]
impl Collector for Gmail {
    fn source(&self) -> &'static str {
        "mail"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let pool = &env.pool;
        let tok = token(acc).await?;
        let auth = vec![("Authorization".to_string(), format!("Bearer {tok}"))];
        let me_gh = env.config.me().and_then(|p| p.github.clone());
        let sub =
            ops::ensure_subscription(pool, &acc.name, "mail", "account", &acc.name, None).await?;
        let now = Utc::now();
        let mut since = ops::get_cursor(pool, &sub.id)
            .await?
            .and_then(|c| parse_time(Some(&c)))
            .or(acc.collect_from)
            .unwrap_or_else(|| now - Duration::days(2));
        let mut seen = std::collections::HashSet::new();
        // 창 나누기
        while since < now {
            let until = (since + MAIL_WINDOW_MAX).min(now);
            let q = format!(
                "after:{} before:{}",
                since.timestamp(),
                until.timestamp() + 1
            );
            let list = env
                .http
                .request(
                    "GET",
                    &format!(
                        "{GMAIL_API}messages?maxResults=100&q={}",
                        crate::slack::urlenc(&q)
                    ),
                    &auth,
                    None,
                )
                .await?;
            for m in list
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
            {
                let Some(id) = m.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if !seen.insert(id.to_string())
                    || items::find_by_source(pool, "mail", id).await?.is_some()
                {
                    continue;
                }
                let url = format!(
                    "{GMAIL_API}messages/{id}?format=metadata&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=List-Id&metadataHeaders=List-Unsubscribe&metadataHeaders=X-GitHub-Reason&metadataHeaders=X-GitHub-Sender"
                );
                let msg = env.http.request("GET", &url, &auth, None).await?;
                let meta = headers_of(&msg);
                let service = match classify_mail(&meta, me_gh.as_deref()) {
                    Ok(s) => s,
                    Err(reason) => {
                        rep.bump(&format!("drop:{reason}"));
                        continue;
                    }
                };
                let at = msg
                    .get("internalDate")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<i64>().ok())
                    .and_then(DateTime::from_timestamp_millis)
                    .unwrap_or(now);
                let thread = msg
                    .get("threadId")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_string();
                save(
                    pool,
                    acc,
                    rep,
                    NewItem {
                        kind: "mail".into(),
                        title: Some(meta.subject.clone()),
                        body: msg.get("snippet").and_then(Value::as_str).map(str::to_string),
                        source: "mail".into(),
                        source_id: id.to_string(),
                        account: Some(acc.name.clone()),
                        url: Some(format!("https://mail.google.com/mail/u/0/#all/{thread}")),
                        tags: vec!["notice".into(), service.into()],
                        meta: json!({"from": meta.from, "service": service, "thread_id": thread, "thread_key": format!("mail:{thread}"), "github_reason": meta.header("x-github-reason")}),
                        created_at: Some(at),
                        ..Default::default()
                    },
                    None,
                    "notice",
                    at,
                )
                .await?;
            }
            since = until;
        }
        ops::set_sync(pool, &sub.id, Some(&now.to_rfc3339()), "ok", None).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(from: &str, subject: &str, hs: &[(&str, &str)]) -> MailMeta {
        MailMeta {
            from: from.into(),
            subject: subject.into(),
            headers: hs
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn classify() {
        let gh = |sender: &str, reason: &str, subj: &str| {
            classify_mail(
                &mail(
                    "GitHub <notifications@github.com>",
                    subj,
                    &[("X-GitHub-Sender", sender), ("X-GitHub-Reason", reason)],
                ),
                Some("me"),
            )
        };
        assert_eq!(gh("bob", "comment", "Re: [o/r] Fix (PR #3)"), Ok("github"));
        assert_eq!(
            gh("me", "comment", "Re: [o/r] Fix (PR #3)"),
            Err("github_own")
        );
        assert_eq!(
            gh("bob", "comment", "Re: [o/r] Bug (Issue #4)"),
            Err("github_not_pr_comment")
        );
        assert_eq!(
            gh("bob", "push", "Re: [o/r] Fix (PR #3)"),
            Err("github_not_pr_comment")
        );
        assert_eq!(
            classify_mail(&mail("Linear <notifications@linear.app>", "x", &[]), None),
            Ok("linear")
        );
        assert_eq!(
            classify_mail(
                &mail("news@shop.com", "sale", &[("List-Unsubscribe", "<x>")]),
                None
            ),
            Err("newsletter")
        );
        assert_eq!(
            classify_mail(&mail("friend@gmail.com", "hi", &[]), None),
            Err("personal")
        );
        assert_eq!(classify_mail(&mail("", "x", &[]), None), Err("no_sender"));
        for r in [
            "no_sender",
            "github_own",
            "github_not_pr_comment",
            "calendar_invite",
            "newsletter",
            "not_service",
            "personal",
        ] {
            assert!(DROP_REASONS.contains(&r));
        }
    }
}
