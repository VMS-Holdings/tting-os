//! 나에게 배정된 Linear 이슈와 다른 이슈에서 나를 부른 댓글. MCP 로그인이면 Linear MCP, API 키면 GraphQL.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Session;

use super::{Comment, Known, Reader, Work, called_since, closed_or_todo, gone, is_open, issue_of};
use crate::common::{parse_time, ptr_str};
use crate::env::Body;
use crate::linear::{
    GRAPHQL, Issue, MCP_FIELDS, authorization, from_graphql, from_mcp, normalize_state,
    review_names,
};

const OPEN_STATES: [&str; 4] = ["triage", "backlog", "unstarted", "started"];
const PAGES_MAX: usize = 10;
const NOTICES: usize = 100;
const NOTICE: &str = "id category createdAt ... on IssueNotification { actor { name } issue { title url } comment { body url } }";
const ISSUE: &str = "id identifier title description url createdAt updatedAt completedAt canceledAt dueDate priority state { name type } assignee { id email } creator { email } project { id name url } team { key }";

fn work(i: Issue, review: &[String]) -> Work {
    Work {
        status: normalize_state(&i.state_type, &i.state_name, review).into(),
        source_status: i.state_name,
        title: i.title.unwrap_or_else(|| i.key.clone()),
        body: Some(i.description).filter(|b| !b.is_empty()),
        url: i.url,
        due: i.due,
        priority: match i.priority {
            Some(1) => Some("urgent".into()),
            Some(2) => Some("high".into()),
            Some(3) => Some("medium".into()),
            Some(4) => Some("low".into()),
            _ => None,
        },
        created_at: i.created,
        updated_at: i.updated,
        id: i.key,
        ..Default::default()
    }
}

/// 댓글 · 멘션 알림 하나 → 판정할 글. 내게 배정된 이슈의 것은 그 할 일의 댓글로 온다.
fn call(v: &Value, mine: &[Work], r: &Reader<'_>) -> Option<Work> {
    if !matches!(ptr_str(v, "/category")?, "mentions" | "commentsAndReplies") {
        return None;
    }
    let at = parse_time(ptr_str(v, "/createdAt"))?;
    let url = ptr_str(v, "/comment/url").or(ptr_str(v, "/url"));
    let url = url.or(ptr_str(v, "/issue/url"))?;
    let issue = url.split_once("/issue/")?.1.split(['/', '#']).next()?;
    let anchor = url.split_once('#').map(|(_, a)| a);
    let id = format!("{issue}#{}", anchor.or(ptr_str(v, "/id"))?);
    let taken = r.known.iter().any(|k| k.id == id) || mine.iter().any(|w| w.id == issue);
    if at < called_since() || taken {
        return None;
    }
    Some(Work {
        title: ptr_str(v, "/title").or(ptr_str(v, "/issue/title"))?.into(),
        body: ptr_str(v, "/comment/body")
            .or(ptr_str(v, "/subtitle"))
            .map(str::to_string),
        url: Some(url.into()),
        status: "todo".into(),
        source_status: "open".into(),
        judge: true,
        from: ptr_str(v, "/actor/name").map(str::to_string),
        thread: Some(issue.into()),
        created_at: Some(at),
        updated_at: Some(at),
        id,
        ..Default::default()
    })
}

/// 알림을 읽을 권한이 없는 로그인도 있다. 그래도 배정된 이슈는 들어와야 한다.
fn calls(notices: AppResult<Value>, at: &str, mine: &[Work], r: &Reader<'_>) -> Vec<Work> {
    let v = notices.unwrap_or_else(|e| {
        tracing::warn!(account = %r.acc.name, error = %e, "linear notifications not read");
        Value::Null
    });
    let list = v.pointer(at).and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|v| call(v, mine, r))
        .collect()
}

fn key(k: &Known) -> &str {
    if k.judge { issue_of(&k.id) } else { &k.id }
}

pub(super) async fn read(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    if r.acc.extra_str("mcp_url").is_some() {
        read_mcp(r).await
    } else {
        read_graphql(r).await
    }
}

async fn read_mcp(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let review = review_names(r.acc);
    let people = HashMap::new();
    let mut s = r.acc.mcp(r.http, r.tokens).await?;
    let mut out = Vec::new();
    for state in OPEN_STATES {
        let mut cursor: Option<String> = None;
        for _ in 0..PAGES_MAX {
            let mut args =
                json!({"assignee": "me", "state": state, "limit": 250, "fields": MCP_FIELDS});
            if let Some(c) = &cursor {
                args["cursor"] = json!(c);
            }
            let v = s.call("list_issues", args).await?;
            let issues = v.get("issues").and_then(Value::as_array);
            let issues = issues.ok_or_else(|| AppError::unavailable("Linear: no issue list"))?;
            out.extend(issues.iter().map(|n| work(from_mcp(n, &people), &review)));
            cursor = ptr_str(&v, "/cursor").map(str::to_string);
            if v.get("hasNextPage").and_then(Value::as_bool) != Some(true) {
                break;
            }
        }
    }
    let args = json!({"limit": NOTICES});
    let notices = s.call("get_notifications", args).await;
    let found = calls(notices, "/notifications", &out, r);
    out.extend(found);
    let me = r.my_id();
    for k in r.missing(&out) {
        let Some(v) = gone(s.call("get_issue", json!({"id": key(k)})).await)? else {
            continue;
        };
        let w = work(from_mcp(&v, &people), &review);
        if k.judge {
            out.push(Work::still(k, closed_or_todo(&w), &w.source_status));
            continue;
        }
        let mine = me.is_none() || ptr_str(&v, "/assigneeId") == me.as_deref();
        if mine || !is_open(&w.status) {
            out.push(w);
        }
    }
    for w in &mut out {
        if let Some(since) = r.comments_since(w) {
            w.comments = comments(&mut s, &w.id, since).await?;
        }
    }
    Ok(out)
}

async fn comments(s: &mut Session<'_>, key: &str, since: DateTime<Utc>) -> AppResult<Vec<Comment>> {
    let v = s
        .call("list_comments", json!({"issueId": key, "limit": 100}))
        .await?;
    let list = v.get("comments").and_then(Value::as_array);
    Ok(list
        .into_iter()
        .flatten()
        .filter_map(comment)
        .filter(|c| c.at > since)
        .collect())
}

fn comment(v: &Value) -> Option<Comment> {
    let who = ["/author/name", "/user/name", "/author"];
    Some(Comment {
        id: ptr_str(v, "/id")?.into(),
        author: who.iter().find_map(|p| ptr_str(v, p)).map(str::to_string),
        body: ptr_str(v, "/body")?.into(),
        at: parse_time(ptr_str(v, "/createdAt"))?,
    })
}

async fn read_graphql(r: &Reader<'_>) -> AppResult<Vec<Work>> {
    let review = review_names(r.acc);
    let auth = authorization(r.acc, r.tokens.access_token(&r.acc.name, None).await?);
    let ask = |query: String, vars: Value| {
        let headers = [("Authorization".to_string(), auth.clone())];
        async move {
            let body = Body::Json(json!({"query": query, "variables": vars}));
            let v = r
                .http
                .request("POST", GRAPHQL, &headers, Some(body))
                .await?;
            match v.get("errors") {
                Some(e) => Err(AppError::unavailable(format!(
                    "linear: {}",
                    tting_task_manager_scrub::scrubbed_line(&e.to_string(), 200)
                ))),
                None => Ok(v),
            }
        }
    };
    let mut out = Vec::new();
    let mut me = None;
    let mut cursor: Option<String> = None;
    for _ in 0..PAGES_MAX {
        let q = format!(
            "query($after: String) {{ viewer {{ id assignedIssues(first: 100, after: $after, filter: {{state: {{type: {{nin: [\"completed\", \"canceled\"]}}}}}}) {{ nodes {{ {ISSUE} }} pageInfo {{ hasNextPage endCursor }} }} }} }}"
        );
        let v = ask(q, json!({"after": cursor})).await?;
        let list = v.pointer("/data/viewer/assignedIssues/nodes");
        let nodes = list.and_then(Value::as_array);
        let nodes = nodes.ok_or_else(|| AppError::unavailable("Linear: no issue list"))?;
        out.extend(nodes.iter().map(|n| work(from_graphql(n), &review)));
        me = ptr_str(&v, "/data/viewer/id").map(str::to_string);
        let page = "/data/viewer/assignedIssues/pageInfo";
        cursor = ptr_str(&v, &format!("{page}/endCursor")).map(str::to_string);
        let more = v.pointer(&format!("{page}/hasNextPage"));
        if more.and_then(Value::as_bool) != Some(true) {
            break;
        }
    }
    let q = format!("query {{ notifications(first: {NOTICES}) {{ nodes {{ {NOTICE} }} }} }}");
    let notices = ask(q, json!({})).await;
    let found = calls(notices, "/data/notifications/nodes", &out, r);
    out.extend(found);
    for k in r.missing(&out) {
        let q = format!("query($id: String!) {{ issue(id: $id) {{ {ISSUE} }} }}");
        let found = gone(ask(q, json!({"id": key(k)})).await)?;
        let Some(n) = found.as_ref().and_then(|v| v.pointer("/data/issue")) else {
            continue;
        };
        let w = work(from_graphql(n), &review);
        if k.judge {
            out.push(Work::still(k, closed_or_todo(&w), &w.source_status));
            continue;
        }
        if ptr_str(n, "/assignee/id") == me.as_deref() || !is_open(&w.status) {
            out.push(w);
        }
    }
    for w in &mut out {
        let Some(since) = r.comments_since(w) else {
            continue;
        };
        let q = "query($id: String!) { issue(id: $id) { comments(first: 100) { nodes { id body createdAt user { name } } } } }";
        let v = ask(q.into(), json!({"id": w.id})).await?;
        let list = v.pointer("/data/issue/comments/nodes");
        w.comments = list
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(comment)
            .filter(|c| c.at > since)
            .collect();
    }
    Ok(out)
}
