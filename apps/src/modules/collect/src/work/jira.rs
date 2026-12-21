//! 나에게 배정된 Jira 이슈 (Atlassian 원격 MCP).

use std::collections::HashMap;

use chrono::NaiveDate;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use super::{Comment, Reader, Work, gone, is_open, priority_by_name};
use crate::jira::{
    GET_ISSUE, Site, body_text, comments, id_of, issue_ref, list, sites, status, text, time,
    tool_args,
};

const FIELDS: [&str; 8] = [
    "summary",
    "description",
    "status",
    "assignee",
    "created",
    "updated",
    "duedate",
    "priority",
];
const PAGES_MAX: usize = 10;

fn work(site: &Site, i: &Value) -> Option<Work> {
    let key = text(i, "/key")?;
    let f = i.get("fields")?;
    Some(Work {
        id: format!("{}:{key}", site.cloud_id),
        title: format!("{key} {}", text(f, "/summary").unwrap_or_default()),
        body: Some(body_text(f.get("description"))).filter(|b| !b.is_empty()),
        url: Some(format!("{}/browse/{key}", site.url)),
        status: status(text(f, "/status/statusCategory/key").as_deref()).into(),
        source_status: text(f, "/status/name").unwrap_or_default(),
        due: text(f, "/duedate").and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
        priority: text(f, "/priority/name").and_then(|p| priority_by_name(&p)),
        created_at: time(text(f, "/created")),
        updated_at: time(text(f, "/updated")),
        ..Default::default()
    })
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let mut s = r.acc.mcp(r.http, r.tokens).await?;
    let found = sites(&s.call("getAccessibleAtlassianResources", json!({})).await?);
    if found.is_empty() {
        return Err(AppError::unavailable(format!(
            "{}: no Jira site",
            r.acc.name
        )));
    }
    let mut out = Vec::new();
    for site in &found {
        let mut page: Option<String> = None;
        for _ in 0..PAGES_MAX {
            let mut args = json!({
                "cloudId": site.cloud_id,
                "jql": "assignee = currentUser() AND statusCategory != Done ORDER BY updated DESC",
                "fields": FIELDS,
                "maxResults": 100,
            });
            if let Some(p) = &page {
                args["nextPageToken"] = json!(p);
            }
            let v = s.call("searchJiraIssuesUsingJql", args).await?;
            if v.get("issues").is_none() && !v.is_array() {
                return Err(AppError::unavailable("Jira: no issue list"));
            }
            out.extend(list(&v, "issues").into_iter().filter_map(|i| work(site, i)));
            page = text(&v, "/nextPageToken");
            if page.is_none() || v.get("isLast").and_then(Value::as_bool) == Some(true) {
                break;
            }
        }
    }
    let by_id: HashMap<&str, &Site> = found.iter().map(|s| (s.cloud_id.as_str(), s)).collect();
    let at = |id: &str| {
        let (cloud, key) = id.split_once(':')?;
        Some((*by_id.get(cloud)?, key.to_string()))
    };
    let lost = r.missing(&out);
    let changed = |w: &Work| r.comments_since(w).is_some();
    let defs = if lost.is_empty() && !out.iter().any(changed) {
        vec![]
    } else {
        s.tool_defs().await?
    };
    for k in lost {
        let Some((site, key)) = at(&k.id) else {
            continue;
        };
        let opt = [("fields", json!(FIELDS))];
        let args = tool_args(&defs, GET_ISSUE, &issue_ref(&site.cloud_id, &key), &opt);
        let Some(v) = gone(s.call(GET_ISSUE, args).await)? else {
            continue;
        };
        let mine = text(&v, "/fields/assignee/accountId") == r.identity("id");
        out.extend(work(site, &v).filter(|w| mine || !is_open(&w.status)));
    }
    for w in &mut out {
        let (Some(since), Some((site, key))) = (r.comments_since(w), at(&w.id)) else {
            continue;
        };
        w.comments = comments(&mut s, &defs, &site.cloud_id, &key)
            .await?
            .iter()
            .filter_map(|c| {
                Some(Comment {
                    id: id_of(c)?,
                    author: text(c, "/author/displayName"),
                    body: Some(body_text(c.get("body"))).filter(|b| !b.is_empty())?,
                    at: time(text(c, "/created"))?,
                })
            })
            .filter(|c| c.at > since)
            .collect();
    }
    Ok(out)
}
