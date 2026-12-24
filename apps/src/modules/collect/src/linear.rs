//! Linear: 계정에 `mcp_url` 이 있으면 Linear MCP(계정 연결의 OAuth 로그인, 부르는 곳은 `linear_mcp`), 없으면 GraphQL(API 키 · OAuth 토큰).
//! `review_state_names` 의 started 상태 → 내부 `review`.

use async_trait::async_trait;
use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_store::items::{self, NewItem};
use tting_task_manager_store::ops;

use crate::Collector;
use crate::common::{parse_time, ptr_str, record_link_refs, save, seen_person, target_activity};
use crate::env::{Account, Body, CollectEnv, Report};
use crate::linear_mcp::LinearMcp;

pub const GRAPHQL: &str = "https://api.linear.app/graphql";

const QUERY: &str = "query($after: DateTimeOrDuration!, $cursor: String) { issues(first: 100, after: $cursor, filter: {updatedAt: {gt: $after}}, orderBy: updatedAt) { nodes { id identifier title description url createdAt updatedAt completedAt canceledAt dueDate state { name type } assignee { email name } creator { email name } project { id name url } team { key } } pageInfo { hasNextPage endCursor } } }";

pub struct Linear;

/// Linear 상태 → 내부 상태.
pub fn normalize_state(state_type: &str, name: &str, review_names: &[String]) -> &'static str {
    match state_type {
        "triage" | "backlog" => "backlog",
        "unstarted" => "todo",
        "started" if review_names.iter().any(|r| r.eq_ignore_ascii_case(name)) => "in_review",
        "started" => "in_progress",
        "completed" => "done",
        "canceled" => "canceled",
        _ => "todo",
    }
}

/// 설정 `review_state_names`. 비우면 `In Review`.
pub(crate) fn review_names(acc: &Account) -> Vec<String> {
    let l = acc.extra_list("review_state_names");
    if l.is_empty() {
        vec!["In Review".to_string()]
    } else {
        l
    }
}

/// Linear 개인 API 키는 `Bearer` 없이 보낸다. https://linear.app/developers/graphql#personal-api-keys
pub(crate) fn authorization(acc: &Account, token: String) -> String {
    match acc.extra_str("method").as_deref() {
        Some("api_key") => token,
        _ => format!("Bearer {token}"),
    }
}

/// 세 경로(GraphQL · MCP 의 새 도구 · 옛 도구)가 같이 쓰는 이슈 모양.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Issue {
    pub key: String,
    pub id: Option<String>,
    pub title: Option<String>,
    pub description: String,
    pub url: Option<String>,
    pub created: Option<DateTime<Utc>>,
    pub updated: Option<DateTime<Utc>>,
    pub completed: Option<DateTime<Utc>>,
    pub canceled: Option<DateTime<Utc>>,
    pub due: Option<NaiveDate>,
    /// 1 긴급 · 2 높음 · 3 보통 · 4 낮음
    pub priority: Option<i64>,
    pub state_type: String,
    pub state_name: String,
    /// 명부와 맞출 값 (이메일, 없으면 Linear 사용자 id).
    pub assignee: Option<String>,
    /// 담당자의 Linear 사용자 id. 내 것인지 가를 때 쓴다.
    pub assignee_id: Option<String>,
    pub assignee_name: Option<String>,
    pub creator: Option<String>,
    pub creator_name: Option<String>,
    pub project: Option<(String, Option<String>, Option<String>)>,
    pub team: Option<String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
}

fn date(v: &Value, k: &str) -> Option<NaiveDate> {
    v.get(k)
        .and_then(Value::as_str)
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
}

/// GraphQL `issues.nodes[]` 하나.
pub fn from_graphql(n: &Value) -> Issue {
    Issue {
        key: s(n, "identifier").unwrap_or_default(),
        id: s(n, "id"),
        title: s(n, "title"),
        description: s(n, "description").unwrap_or_default(),
        url: s(n, "url"),
        created: parse_time(n.get("createdAt").and_then(Value::as_str)),
        updated: parse_time(n.get("updatedAt").and_then(Value::as_str)),
        completed: parse_time(n.get("completedAt").and_then(Value::as_str)),
        canceled: parse_time(n.get("canceledAt").and_then(Value::as_str)),
        due: date(n, "dueDate"),
        priority: n.get("priority").and_then(Value::as_f64).map(|p| p as i64),
        state_type: ptr_str(n, "/state/type").unwrap_or("").to_string(),
        state_name: ptr_str(n, "/state/name").unwrap_or("").to_string(),
        assignee: ptr_str(n, "/assignee/email").map(str::to_string),
        assignee_id: ptr_str(n, "/assignee/id").map(str::to_string),
        assignee_name: ptr_str(n, "/assignee/name").map(str::to_string),
        creator: ptr_str(n, "/creator/email").map(str::to_string),
        creator_name: ptr_str(n, "/creator/name").map(str::to_string),
        project: ptr_str(n, "/project/id").map(|id| {
            (
                id.to_string(),
                ptr_str(n, "/project/name").map(str::to_string),
                ptr_str(n, "/project/url").map(str::to_string),
            )
        }),
        team: ptr_str(n, "/team/key").map(str::to_string),
    }
}

/// MCP 의 새 도구(`ListIssues` · `RetrieveEntities`)가 주는 이슈 하나. 사람 · 팀 · 프로젝트가 안에 들어 온다.
pub fn from_new(n: &Value) -> Issue {
    let person = |k: &str| {
        let email = ptr_str(n, &format!("/{k}/email"));
        email
            .or(ptr_str(n, &format!("/{k}/id")))
            .map(str::to_string)
    };
    Issue {
        key: s(n, "identifier").unwrap_or_default(),
        id: s(n, "id"),
        title: s(n, "title"),
        description: s(n, "description").unwrap_or_default(),
        url: s(n, "url"),
        created: parse_time(n.get("createdAt").and_then(Value::as_str)),
        updated: parse_time(n.get("updatedAt").and_then(Value::as_str)),
        completed: parse_time(n.get("completedAt").and_then(Value::as_str)),
        canceled: parse_time(n.get("canceledAt").and_then(Value::as_str)),
        due: date(n, "dueDate"),
        // 새 도구는 우선순위를 이름으로 준다
        priority: match ptr_str(n, "/priority") {
            Some("Urgent") => Some(1),
            Some("High") => Some(2),
            Some("Medium") => Some(3),
            Some("Low") => Some(4),
            Some(_) => Some(0),
            None => None,
        },
        state_type: s(n, "statusType").unwrap_or_default(),
        state_name: s(n, "status").unwrap_or_default(),
        assignee: person("assignee"),
        assignee_id: ptr_str(n, "/assignee/id").map(str::to_string),
        assignee_name: ptr_str(n, "/assignee/name").map(str::to_string),
        creator: person("creator"),
        creator_name: ptr_str(n, "/creator/name").map(str::to_string),
        project: ptr_str(n, "/project/id").map(|id| {
            (
                id.to_string(),
                ptr_str(n, "/project/name").map(str::to_string),
                ptr_str(n, "/project/url").map(str::to_string),
            )
        }),
        team: ptr_str(n, "/team/key").map(str::to_string),
    }
}

/// MCP 의 옛 도구(`list_issues` · `get_issue`)가 주는 이슈 하나. 사람은 id 로 오므로 `emails`(id → 이메일)로 바꾼다.
pub fn from_mcp(n: &Value, emails: &HashMap<String, String>) -> Issue {
    let person = |k: &str| s(n, k).map(|id| emails.get(&id).cloned().unwrap_or(id));
    Issue {
        key: s(n, "id").unwrap_or_default(),
        id: s(n, "uuid"),
        title: s(n, "title"),
        description: s(n, "description").unwrap_or_default(),
        url: s(n, "url"),
        created: parse_time(n.get("createdAt").and_then(Value::as_str)),
        updated: parse_time(n.get("updatedAt").and_then(Value::as_str)),
        completed: parse_time(n.get("completedAt").and_then(Value::as_str)),
        canceled: parse_time(n.get("canceledAt").and_then(Value::as_str)),
        due: date(n, "dueDate"),
        priority: n.pointer("/priority/value").and_then(Value::as_i64),
        state_type: s(n, "statusType").unwrap_or_default(),
        state_name: s(n, "status").unwrap_or_default(),
        assignee: person("assigneeId"),
        assignee_id: s(n, "assigneeId"),
        assignee_name: s(n, "assignee"),
        creator: person("createdById"),
        creator_name: s(n, "createdBy"),
        project: s(n, "projectId").map(|id| (id, s(n, "project"), None)),
        team: s(n, "team"),
    }
}

pub(crate) const MCP_FIELDS: [&str; 18] = [
    "id",
    "uuid",
    "title",
    "description",
    "url",
    "createdAt",
    "updatedAt",
    "completedAt",
    "canceledAt",
    "dueDate",
    "status",
    "statusType",
    "assigneeId",
    "createdById",
    "project",
    "projectId",
    "team",
    "priority",
];

#[async_trait]
impl Collector for Linear {
    fn source(&self) -> &'static str {
        "linear"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let store = &env.store;
        let review_names = review_names(acc);
        let sub = ops::ensure_subscription(store, &acc.name, "linear", "account", &acc.name, None)
            .await?;
        let now = Utc::now();
        let after = ops::get_cursor(store, &sub.id)
            .await?
            .and_then(|c| parse_time(Some(&c)))
            .or(acc.collect_from)
            .unwrap_or_else(|| now - Duration::days(14));
        let issues = if acc.extra_str("mcp_url").is_some() {
            fetch_mcp(env, acc, after).await?
        } else {
            fetch_graphql(env, acc, after).await?
        };
        let mut latest = after;
        for i in issues {
            let updated = i.updated.unwrap_or(now);
            latest = latest.max(updated);
            save_issue(env, acc, rep, &i, &review_names, updated).await?;
        }
        ops::set_sync(store, &sub.id, Some(&latest.to_rfc3339()), "ok", None).await?;
        Ok(())
    }
}

async fn fetch_graphql(
    env: &CollectEnv,
    acc: &Account,
    after: DateTime<Utc>,
) -> AppResult<Vec<Issue>> {
    let token = env.tokens.access_token(&acc.name, None).await?;
    let auth = authorization(acc, token);
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _page in 0..20 {
        let body =
            json!({"query": QUERY, "variables": {"after": after.to_rfc3339(), "cursor": cursor}});
        let v = env
            .http
            .request(
                "POST",
                GRAPHQL,
                &[("Authorization".into(), auth.clone())],
                Some(Body::Json(body)),
            )
            .await?;
        if let Some(e) = v.get("errors") {
            return Err(AppError::unavailable(format!(
                "linear: {}",
                tting_task_manager_scrub::scrubbed_line(&e.to_string(), 200)
            )));
        }
        let conn = v.pointer("/data/issues").cloned().unwrap_or(Value::Null);
        out.extend(
            conn.get("nodes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(from_graphql),
        );
        if conn
            .pointer("/pageInfo/hasNextPage")
            .and_then(Value::as_bool)
            != Some(true)
        {
            break;
        }
        cursor = ptr_str(&conn, "/pageInfo/endCursor").map(str::to_string);
    }
    Ok(out)
}

async fn fetch_mcp(env: &CollectEnv, acc: &Account, after: DateTime<Utc>) -> AppResult<Vec<Issue>> {
    let mut linear = LinearMcp::open(acc, env.http.as_ref(), env.tokens.as_ref()).await?;
    linear.changed_since(after).await
}

async fn save_issue(
    env: &CollectEnv,
    acc: &Account,
    rep: &mut Report,
    n: &Issue,
    review_names: &[String],
    updated: DateTime<Utc>,
) -> AppResult<()> {
    let store = &env.store;
    let ass_p = match &n.assignee {
        Some(e) => items::person_for(store, "linear", e).await?,
        None => None,
    };
    let cre_p = match &n.creator {
        Some(e) => items::person_for(store, "linear", e).await?,
        None => None,
    };
    // 명부 사람과 닿은 것만
    if ass_p.is_none() && cre_p.is_none() {
        rep.bump("not_roster");
        return Ok(());
    }
    // 걸러진 뒤에 남은 이슈의 상대(담당자 · 만든 사람)는 명부에 없어도 사람 노드를 둔다
    let seen =
        async |known: Option<String>, id: &Option<String>, name: &Option<String>| match (known, id)
        {
            (None, Some(id)) => {
                let mail = id.contains('@').then_some(id.as_str());
                seen_person(store, acc, "linear", id, None, name.as_deref(), mail).await
            }
            (known, _) => Ok(known),
        };
    let ass_p = seen(ass_p, &n.assignee, &n.assignee_name).await?;
    let cre_p = seen(cre_p, &n.creator, &n.creator_name).await?;
    let key = n.key.clone();
    let status = normalize_state(&n.state_type, &n.state_name, review_names);
    let item = save(
        store,
        acc,
        rep,
        NewItem {
            kind: "issue".into(),
            title: n.title.clone(),
            body: Some(n.description.clone()),
            source: "linear".into(),
            source_id: key.clone(),
            account: Some(acc.name.clone()),
            url: n.url.clone(),
            status: Some(status.into()),
            due: n.due,
            meta: json!({"linear_id": n.id, "state": n.state_name, "team": n.team, "thread_key": format!("linear:{key}")}),
            created_at: n.created,
            updated_at: Some(updated),
            done_at: n.completed.or(n.canceled),
            ..Default::default()
        },
        cre_p.as_deref(),
        if n.created.is_some_and(|c| c >= updated - Duration::minutes(1)) {
            "open"
        } else {
            "update"
        },
        updated,
    )
    .await?;
    if let Some(p) = &ass_p
        && items::add_link(store, &item.id, p, "assigned_to", "collect", None).await?
    {
        target_activity(store, acc, rep, &item, p, "assigned", updated).await?;
    }
    if let Some((pid, name, url)) = &n.project {
        let proj = items::upsert_item(
            store,
            NewItem {
                kind: "project".into(),
                title: name.clone(),
                source: "linear".into(),
                source_id: format!("project:{pid}"),
                account: Some(acc.name.clone()),
                url: url.clone(),
                ..Default::default()
            },
        )
        .await?;
        items::add_link(store, &item.id, &proj.item.id, "part_of", "collect", None).await?;
    }
    record_link_refs(store, &item, &n.description, rep).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_issue_shape() {
        let emails = HashMap::from([("u1".to_string(), "bob@acme.com".to_string())]);
        let i = from_mcp(
            &json!({"id": "AX-1", "uuid": "x", "title": "t", "status": "In Review", "statusType": "started", "assigneeId": "u1", "createdById": "u9", "projectId": "p1", "project": "IHMS", "dueDate": "2026-12-16", "updatedAt": "2026-12-12T18:16:43.892Z", "team": "AX"}),
            &emails,
        );
        assert_eq!(i.key, "AX-1");
        assert_eq!(i.assignee.as_deref(), Some("bob@acme.com"));
        assert_eq!(i.creator.as_deref(), Some("u9"), "명부에 없는 id 는 그대로");
        assert_eq!(i.project, Some(("p1".into(), Some("IHMS".into()), None)));
        assert_eq!(i.due, NaiveDate::from_ymd_opt(2026, 12, 16));
        assert_eq!(
            normalize_state(&i.state_type, &i.state_name, &["In Review".into()]),
            "in_review"
        );
    }
}
