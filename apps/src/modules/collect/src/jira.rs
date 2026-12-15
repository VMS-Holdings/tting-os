//! Jira(Atlassian 원격 MCP `mcp.atlassian.com/v2/mcp`, OAuth). 접근할 수 있는 사이트마다 내가 맡거나 올리거나 지켜보는
//! 최근 이슈를 모은다. 담당자 · 보고자는 명부 사람(연결한 계정이면 나, 아니면 Atlassian 계정 id · 이메일)으로 잇는다.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_store::items::{self, NewItem};

use crate::Collector;
use crate::common::{save, target_activity};
use crate::env::{Account, CollectEnv, Report};

pub(crate) const SOURCE: &str = "jira";
const SINCE_DAYS: u32 = 14;
const PAGE: u32 = 50;
const PAGES_MAX: usize = 4;
const FIELDS: [&str; 9] = [
    "summary",
    "status",
    "assignee",
    "reporter",
    "created",
    "updated",
    "duedate",
    "project",
    "issuetype",
];

pub struct Jira;

fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Jira 시각은 `2026-12-12T18:16:43.892+0900` 처럼 오프셋에 `:` 가 없다.
fn time(s: Option<String>) -> Option<DateTime<Utc>> {
    let s = s?;
    DateTime::parse_from_rfc3339(&s)
        .or_else(|_| DateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .ok()
        .map(|t| t.to_utc())
}

fn status(category: Option<&str>) -> &'static str {
    match category {
        Some("done") => "done",
        Some("indeterminate") => "in_progress",
        _ => "todo",
    }
}

/// 도구 결과에서 배열 하나: 그대로 배열이거나 `key` 아래.
fn list<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    v.as_array()
        .or_else(|| v.get(key).and_then(Value::as_array))
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

struct Site {
    cloud_id: String,
    url: String,
}

fn sites(v: &Value) -> Vec<Site> {
    list(v, "resources")
        .into_iter()
        .filter(|s| {
            s.get("scopes").and_then(Value::as_array).is_none_or(|sc| {
                sc.iter()
                    .filter_map(Value::as_str)
                    .any(|x| x.contains("jira"))
            })
        })
        .filter_map(|s| {
            Some(Site {
                cloud_id: text(s, "/id")?,
                url: text(s, "/url").unwrap_or_default(),
            })
        })
        .collect()
}

impl Jira {
    async fn person(
        env: &CollectEnv,
        me: Option<&(String, String)>,
        user: Option<&Value>,
    ) -> AppResult<Option<String>> {
        let Some(u) = user.filter(|u| !u.is_null()) else {
            return Ok(None);
        };
        if let Some(id) = text(u, "/accountId") {
            if let Some((my_account, my_person)) = me
                && *my_account == id
            {
                return Ok(Some(my_person.clone()));
            }
            if let Some(p) = items::person_for(&env.store, "atlassian", &id).await? {
                return Ok(Some(p));
            }
        }
        match text(u, "/emailAddress") {
            Some(e) => items::person_for(&env.store, "email", &e).await,
            None => Ok(None),
        }
    }

    async fn save_issue(
        env: &CollectEnv,
        acc: &Account,
        site: &Site,
        me: Option<&(String, String)>,
        i: &Value,
        rep: &mut Report,
    ) -> AppResult<()> {
        let Some(key) = text(i, "/key") else {
            return Ok(());
        };
        let f = i.get("fields").unwrap_or(&Value::Null);
        let updated = time(text(f, "/updated")).unwrap_or_else(Utc::now);
        let created = time(text(f, "/created"));
        let assignee = Self::person(env, me, f.get("assignee")).await?;
        let reporter = Self::person(env, me, f.get("reporter")).await?;
        let state = status(
            f.pointer("/status/statusCategory/key")
                .and_then(Value::as_str),
        );
        let item = NewItem {
            kind: "issue".into(),
            title: text(f, "/summary").map(|s| format!("{key} {s}")),
            source: SOURCE.into(),
            source_id: format!("{}:{key}", site.cloud_id),
            account: Some(acc.name.clone()),
            url: (!site.url.is_empty())
                .then(|| format!("{}/browse/{key}", site.url.trim_end_matches('/'))),
            status: Some(state.into()),
            due: text(f, "/duedate").and_then(|d| d.parse().ok()),
            meta: json!({
                "key": key,
                "state": text(f, "/status/name"),
                "project": text(f, "/project/name"),
                "type": text(f, "/issuetype/name"),
                "site": site.url,
                "thread_key": format!("jira:{}:{key}", site.cloud_id),
            }),
            created_at: created,
            updated_at: Some(updated),
            ..Default::default()
        };
        let verb = if created.is_some_and(|c| c >= updated - chrono::Duration::minutes(1)) {
            "open"
        } else {
            "update"
        };
        let saved = save(
            &env.store,
            acc,
            rep,
            item,
            reporter.as_deref(),
            verb,
            updated,
        )
        .await?;
        if let Some(p) = &assignee
            && items::add_link(&env.store, &saved.id, p, "assigned_to", "collect", None).await?
        {
            target_activity(&env.store, acc, rep, &saved, p, "assigned", updated).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl Collector for Jira {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let mut s = acc.mcp(env.http.as_ref(), env.tokens.as_ref()).await?;
        let me = match (
            acc.extra
                .get("identity")
                .and_then(|i| i.get("id"))
                .and_then(serde_yaml::Value::as_str),
            items::me_person(&env.store).await?,
        ) {
            (Some(id), Some(p)) => Some((id.to_string(), p.id)),
            _ => None,
        };
        let found = sites(&s.call("getAccessibleAtlassianResources", json!({})).await?);
        if found.is_empty() {
            return Err(AppError::unavailable(format!("{}: no Jira site", acc.name)));
        }
        let jql = format!(
            "(assignee = currentUser() OR reporter = currentUser() OR watcher = currentUser()) AND updated >= -{SINCE_DAYS}d ORDER BY updated DESC"
        );
        for site in &found {
            rep.bump("sites");
            let mut page: Option<String> = None;
            for _ in 0..PAGES_MAX {
                let mut args = json!({
                    "cloudId": site.cloud_id,
                    "jql": jql,
                    "fields": FIELDS,
                    "maxResults": PAGE,
                });
                if let Some(p) = &page {
                    args["nextPageToken"] = json!(p);
                }
                let v = s.call("searchJiraIssuesUsingJql", args).await?;
                for i in list(&v, "issues") {
                    Self::save_issue(env, acc, site, me.as_ref(), i, rep).await?;
                }
                page = text(&v, "/nextPageToken");
                if page.is_none() || v.get("isLast").and_then(Value::as_bool) == Some(true) {
                    break;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jira_times_and_sites() {
        assert_eq!(
            time(Some("2026-12-12T18:16:43.892+0900".into()))
                .unwrap()
                .to_rfc3339(),
            "2026-12-12T09:16:43.892+00:00"
        );
        let s = sites(&json!([
            {"id": "c1", "url": "https://acme.atlassian.net", "scopes": ["read:jira-work"]},
            {"id": "c2", "url": "https://acme.atlassian.net/wiki", "scopes": ["read:confluence-content.all"]}
        ]));
        assert_eq!(s.len(), 1);
        assert_eq!(status(Some("indeterminate")), "in_progress");
    }
}
