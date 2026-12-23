//! Linear MCP 를 부르는 한 곳. 도구 이름은 accounts 의 `linear` 표에서 가져온다.
//!
//! Linear 는 도구를 새 이름(`ListIssues` · `RetrieveEntities` …)으로 바꾸고 옛 이름(`list_issues` · `get_issue` …)을
//! 목록에서 뺐다. 새 이름을 먼저 부르고, 서버에 그 도구가 없으면 그 세션은 옛 이름으로 부른다.
//! 목록(`tools/list`)으로 가르지 않는 것은 Linear 의 목록이 800KB 를 넘기 때문이다.
//! 새 도구의 인자(뷰 · 구조화된 필터 · `select`)와 응답(`page` · 안에 든 사람과 팀)은 여기서 [`Issue`] · [`Note`] 로 맞춘다.

use std::collections::HashMap;

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};
use tting_task_manager_accounts::linear::{COMMENTS, ISSUE, ISSUES, NOTIFICATIONS, Tool, USERS};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Session;

use crate::common::{parse_time, ptr_str};
use crate::env::{Account, Http, Tokens};
use crate::linear::{Issue, MCP_FIELDS, from_mcp, from_new};

/// 새 이슈 목록이 한 번에 주는 가장 많은 수.
const PAGE: usize = 50;
/// 새 알림 목록이 한 번에 주는 가장 많은 수.
const NOTICE_PAGE: usize = 50;
/// 바뀐 이슈를 읽는 쪽 수 (옛 길: 100개씩 20쪽).
const CHANGED_PAGES: usize = 40;
/// 배정된 이슈를 읽는 쪽 수 (옛 길: 상태마다 250개씩 10쪽).
const ASSIGNED_PAGES: usize = 50;
const OPEN_STATES: [&str; 4] = ["triage", "backlog", "unstarted", "started"];
/// 옛 알림 목록에서 읽던 수.
const NOTICES: usize = 100;
const COMMENTS_MAX: usize = 100;

/// 댓글 하나.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Note {
    pub id: String,
    pub author: Option<String>,
    pub body: String,
    pub at: Option<DateTime<Utc>>,
}

pub(crate) struct LinearMcp<'a> {
    s: Session<'a>,
    /// 이 서버에 새 이름이 없어 옛 이름으로 부른다.
    old: bool,
}

/// 서버가 그 도구를 모른다고 답했는가. 인자가 틀렸다는 답도, 찾는 이슈가 없다는 답도 아니다.
/// (오류 글은 `<도구>: <서버의 말>` 로 오므로 도구 이름이 들어 있는 것만으로는 가르지 않는다.)
fn no_such_tool(e: &AppError, tool: &str) -> bool {
    let t = e.text().to_lowercase();
    let tool = tool.to_lowercase();
    [
        format!("tool {tool} not found"),
        format!("tool '{tool}' not found"),
        format!("tool \"{tool}\" not found"),
        format!("tool \\\"{tool}\\\" not found"),
        "unknown tool".into(),
        "tool not found".into(),
        "no such tool".into(),
        "-32601".into(),
        "method not found".into(),
    ]
    .iter()
    .any(|m| t.contains(m.as_str()))
}

/// 없는 이슈라는 답인가 (옛 도구는 오류로, 새 도구는 빈 목록으로 답한다).
fn missing(e: &AppError) -> bool {
    let t = e.text().to_lowercase();
    ["not found", "404", "could not find", "does not exist"]
        .iter()
        .any(|m| t.contains(m))
}

fn no_list() -> AppError {
    AppError::unavailable("Linear: no issue list")
}

/// 이슈 하나에서 읽는 것.
fn issue_select() -> Value {
    let person = json!({"select": {"id": true, "name": true, "email": true}});
    json!({
        "id": true, "identifier": true, "title": true, "description": true, "url": true,
        "createdAt": true, "updatedAt": true, "completedAt": true, "canceledAt": true,
        "dueDate": true, "priority": true, "status": true, "statusType": true,
        "assignee": person, "creator": person,
        "project": {"select": {"id": true, "name": true, "url": true}},
        "team": {"select": {"id": true, "key": true}},
    })
}

/// 창을 준 목록은 `{page, items}`, 안 준 목록은 배열로 온다.
fn items(v: &Value) -> impl Iterator<Item = &Value> {
    let list = v.get("items").unwrap_or(v);
    list.as_array().into_iter().flatten()
}

fn note(v: &Value) -> Option<Note> {
    let who = ["/author/name", "/authorName", "/user/name", "/author"];
    Some(Note {
        id: ptr_str(v, "/id")?.into(),
        author: who.iter().find_map(|p| ptr_str(v, p)).map(str::to_string),
        body: ptr_str(v, "/body")?.into(),
        at: parse_time(ptr_str(v, "/createdAt")),
    })
}

impl<'a> LinearMcp<'a> {
    pub async fn open(acc: &Account, http: &'a dyn Http, tokens: &dyn Tokens) -> AppResult<Self> {
        Ok(Self {
            s: acc.mcp(http, tokens).await?,
            old: false,
        })
    }

    /// 새 이름으로 부른다. 서버에 그 도구가 없으면 이 세션을 옛 이름으로 돌리고 `None`.
    async fn new_call(&mut self, tool: &Tool, args: Value) -> AppResult<Option<Value>> {
        if self.old {
            return Ok(None);
        }
        match self.s.call(tool.new, args).await {
            Ok(v) => Ok(Some(v)),
            Err(e) if no_such_tool(&e, tool.new) => {
                tracing::info!(
                    tool = tool.new,
                    old = tool.old,
                    "linear: this server does not have the new tool; calling the old names"
                );
                self.old = true;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// 새 이슈 목록 한 쪽. 서버에 새 도구가 없으면 `None`.
    async fn page(
        &mut self,
        filter: &Value,
        skip: usize,
        all: bool,
        select: &Value,
    ) -> AppResult<Option<(Vec<Value>, bool)>> {
        let mut args = json!({
            "view": {"type": "All"},
            "filter": filter,
            "orderBy": "updatedAt",
            "orderDirection": "DESC",
            "limit": PAGE,
            "skip": skip,
            "select": select,
        });
        if all {
            args["archiveMode"] = json!("all");
        }
        let Some(v) = self.new_call(&ISSUES, args).await? else {
            return Ok(None);
        };
        let list = v
            .get("issues")
            .and_then(Value::as_array)
            .ok_or_else(no_list)?;
        let more = v.pointer("/page/hasMore").and_then(Value::as_bool) == Some(true);
        Ok(Some((list.clone(), more)))
    }

    /// `after` 뒤에 바뀐 이슈 (보관된 것 포함).
    pub async fn changed_since(&mut self, after: DateTime<Utc>) -> AppResult<Vec<Issue>> {
        // 새 필터는 날짜까지만 가른다. 그날 것부터 받아 시각은 여기서 가른다
        let filter = json!({"updatedAt": {"$after": after.format("%Y-%m-%d").to_string()}});
        let select = issue_select();
        let mut out = Vec::new();
        for n in 0..CHANGED_PAGES {
            let Some((list, more)) = self.page(&filter, n * PAGE, true, &select).await? else {
                return self.changed_since_old(after).await;
            };
            let got = list.len();
            out.extend(
                list.iter()
                    .map(from_new)
                    .filter(|i| i.updated.is_none_or(|u| u > after)),
            );
            // 새로 바뀐 것부터 온다
            let past = list
                .iter()
                .any(|i| parse_time(ptr_str(i, "/updatedAt")).is_some_and(|u| u <= after));
            if !more || past || got == 0 {
                break;
            }
        }
        Ok(out)
    }

    async fn changed_since_old(&mut self, after: DateTime<Utc>) -> AppResult<Vec<Issue>> {
        // 담당자 · 작성자는 id 로 온다 → 이메일로 바꿔 명부와 맞춘다.
        let mut emails = HashMap::new();
        let mut cursor: Option<String> = None;
        for _page in 0..10 {
            let mut args = json!({"limit": 250});
            if let Some(c) = &cursor {
                args["cursor"] = json!(c);
            }
            let v = self.s.call(USERS.old, args).await?;
            for u in v
                .get("users")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let (Some(id), Some(email)) = (ptr_str(u, "/id"), ptr_str(u, "/email")) {
                    emails.insert(id.to_string(), email.to_string());
                }
            }
            if v.get("hasNextPage").and_then(Value::as_bool) != Some(true) {
                break;
            }
            cursor = ptr_str(&v, "/cursor").map(str::to_string);
        }
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        for _page in 0..20 {
            let mut args = json!({
                "updatedAt": after.to_rfc3339(),
                "orderBy": "updatedAt",
                "limit": 100,
                "includeArchived": true,
                "fields": MCP_FIELDS,
            });
            if let Some(c) = &cursor {
                args["cursor"] = json!(c);
            }
            let v = self.s.call(ISSUES.old, args).await?;
            let list = v.get("issues").and_then(Value::as_array);
            out.extend(list.into_iter().flatten().map(|n| from_mcp(n, &emails)));
            if v.get("hasNextPage").and_then(Value::as_bool) != Some(true) {
                break;
            }
            cursor = ptr_str(&v, "/cursor").map(str::to_string);
        }
        Ok(out)
    }

    /// 나에게 배정된 열린 이슈.
    pub async fn assigned_open(&mut self) -> AppResult<Vec<Issue>> {
        let filter = json!({"assignee": {"$is": "current"}, "statusType": {"$is": OPEN_STATES}});
        let select = issue_select();
        let mut out = Vec::new();
        for n in 0..ASSIGNED_PAGES {
            let Some((list, more)) = self.page(&filter, n * PAGE, false, &select).await? else {
                return self.assigned_open_old().await;
            };
            out.extend(list.iter().map(from_new));
            if !more || list.is_empty() {
                break;
            }
        }
        Ok(out)
    }

    async fn assigned_open_old(&mut self) -> AppResult<Vec<Issue>> {
        let people = HashMap::new();
        let mut out = Vec::new();
        for state in OPEN_STATES {
            let mut cursor: Option<String> = None;
            for _ in 0..10 {
                let mut args =
                    json!({"assignee": "me", "state": state, "limit": 250, "fields": MCP_FIELDS});
                if let Some(c) = &cursor {
                    args["cursor"] = json!(c);
                }
                let v = self.s.call(ISSUES.old, args).await?;
                let list = v
                    .get("issues")
                    .and_then(Value::as_array)
                    .ok_or_else(no_list)?;
                out.extend(list.iter().map(|n| from_mcp(n, &people)));
                cursor = ptr_str(&v, "/cursor").map(str::to_string);
                if v.get("hasNextPage").and_then(Value::as_bool) != Some(true) {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// `since` 뒤의 내 알림. 두 길 모두 `{id, category, createdAt, url, title, subtitle}` 의 목록이다.
    pub async fn notifications(&mut self, since: DateTime<Utc>) -> AppResult<Vec<Value>> {
        let select = json!({"id": true, "category": true, "createdAt": true, "url": true, "title": true, "subtitle": true});
        let mut out = Vec::new();
        for n in 0..NOTICES.div_ceil(NOTICE_PAGE) {
            let args = json!({
                "categories": ["mentions", "commentsAndReplies"],
                "cutoffAt": since.to_rfc3339_opts(SecondsFormat::Secs, true),
                "limit": NOTICE_PAGE,
                "skip": n * NOTICE_PAGE,
                "select": select,
            });
            let Some(v) = self.new_call(&NOTIFICATIONS, args).await? else {
                let v = self
                    .s
                    .call(NOTIFICATIONS.old, json!({"limit": NOTICES}))
                    .await?;
                let list = v.get("notifications").and_then(Value::as_array);
                return Ok(list.cloned().unwrap_or_default());
            };
            let list = v.get("notifications").and_then(Value::as_array);
            out.extend(list.into_iter().flatten().cloned());
            if v.pointer("/page/hasMore").and_then(Value::as_bool) != Some(true) {
                break;
            }
        }
        Ok(out)
    }

    /// 새 도구로 이슈 하나를 `select` 대로. 없는 이슈면 안쪽이 `None`, 서버에 새 도구가 없으면 바깥이 `None`.
    async fn retrieve(
        &mut self,
        tool: &Tool,
        key: &str,
        select: Value,
    ) -> AppResult<Option<Option<Value>>> {
        let args = json!({
            "entities": [{"type": "Issue", "id": key}],
            "selectByType": {"Issue": select},
        });
        let v = match self.new_call(tool, args).await {
            Ok(Some(v)) => v,
            Ok(None) => return Ok(None),
            // 없는 이슈는 빈 목록으로 오지만, 오류로 답해도 없는 것으로 읽는다
            Err(e) if missing(&e) => return Ok(Some(None)),
            Err(e) => return Err(e),
        };
        let found = v.get("entities").and_then(Value::as_array);
        Ok(Some(found.and_then(|l| l.first()).cloned()))
    }

    /// 옛 도구로 이슈 하나. 없는 이슈면 `None`.
    async fn issue_old(&mut self, key: &str) -> AppResult<Option<Value>> {
        match self.s.call(ISSUE.old, json!({"id": key})).await {
            Ok(v) => Ok(Some(v)),
            Err(e) if missing(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 이슈 하나. 없으면 `None`.
    pub async fn issue(&mut self, key: &str) -> AppResult<Option<Issue>> {
        if let Some(found) = self.retrieve(&ISSUE, key, issue_select()).await? {
            return Ok(found.as_ref().map(from_new));
        }
        let found = self.issue_old(key).await?;
        Ok(found.map(|v| from_mcp(&v, &HashMap::new())))
    }

    /// 이슈 하나의 원문(본문 · 붙임 · 문서)과 마지막으로 바뀐 때. 링크를 찾는 쪽이 글자로 읽는다. 없으면 `None`.
    pub async fn issue_text(
        &mut self,
        key: &str,
    ) -> AppResult<Option<(String, Option<DateTime<Utc>>)>> {
        let select = json!({"identifier": true, "title": true, "description": true, "updatedAt": true, "attachments": true, "documents": true});
        let found = match self.retrieve(&ISSUE, key, select).await? {
            Some(found) => found,
            None => self.issue_old(key).await?,
        };
        Ok(found.map(|v| (v.to_string(), parse_time(ptr_str(&v, "/updatedAt")))))
    }

    /// 이슈의 댓글 (답글 포함), 가장 많이 100개.
    pub async fn comments(&mut self, key: &str) -> AppResult<Vec<Note>> {
        let one = json!({"id": true, "body": true, "createdAt": true, "authorName": true, "author": {"select": {"id": true, "name": true}}});
        let mut thread = one.clone();
        thread["replies"] = json!({"select": one});
        let select = json!({"comments": {"limit": COMMENTS_MAX, "select": thread}});
        if let Some(found) = self.retrieve(&COMMENTS, key, select).await? {
            let mut out = Vec::new();
            for c in found.iter().flat_map(|v| items(&v["comments"])) {
                out.extend(note(c));
                out.extend(items(&c["replies"]).filter_map(note));
            }
            return Ok(out);
        }
        let v = self
            .s
            .call(COMMENTS.old, json!({"issueId": key, "limit": COMMENTS_MAX}))
            .await?;
        let list = v.get("comments").and_then(Value::as_array);
        Ok(list.into_iter().flatten().filter_map(note).collect())
    }

    /// 제목이나 본문에 `text` 가 든 이슈의 키와 마지막으로 바뀐 때. 새로 바뀐 것부터 `limit` 개까지.
    pub async fn mentioning(
        &mut self,
        text: &str,
        limit: usize,
    ) -> AppResult<Vec<(String, Option<DateTime<Utc>>)>> {
        let filter =
            json!({"$or": [{"title": {"$contains": text}}, {"description": {"$contains": text}}]});
        let select = json!({"identifier": true, "updatedAt": true});
        let row = |v: &Value, key: &str| {
            Some((
                ptr_str(v, key)?.to_string(),
                parse_time(ptr_str(v, "/updatedAt")),
            ))
        };
        let mut out = Vec::new();
        for n in 0..limit.div_ceil(PAGE) {
            let Some((list, more)) = self.page(&filter, n * PAGE, false, &select).await? else {
                let ask = json!({"query": text, "limit": limit, "fields": ["updatedAt"]});
                let v = self.s.call(ISSUES.old, ask).await?;
                let list = v
                    .get("issues")
                    .and_then(Value::as_array)
                    .ok_or_else(no_list)?;
                return Ok(list.iter().filter_map(|i| row(i, "/id")).collect());
            };
            out.extend(list.iter().filter_map(|i| row(i, "/identifier")));
            if !more || list.is_empty() {
                break;
            }
        }
        Ok(out.into_iter().take(limit).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unknown_tool_sends_the_session_to_the_old_names() {
        let said = |text: &str| AppError::unavailable(text);
        // Linear · MCP SDK 들이 없는 도구에 하는 말
        for unknown in [
            r#"ListIssues: {"code":-32602,"message":"Tool ListIssues not found"}"#,
            r#"ListIssues: {"code":-32602,"message":"MCP error -32602: Tool 'ListIssues' not found"}"#,
            "ListIssues: Unknown tool: ListIssues",
            r#"ListIssues: {"code":-32601,"message":"Method not found"}"#,
        ] {
            assert!(no_such_tool(&said(unknown), "ListIssues"), "{unknown}");
        }
        // 인자가 틀렸다 · 권한이 없다 · 찾는 이슈가 없다는 답은 옛 이름으로 돌리지 않는다
        for other in [
            r#"ListIssues: {"code":-32602,"message":"Invalid filter: unknown field"}"#,
            "ListIssues: Forbidden",
            "RetrieveEntities: Entity not found: Issue",
            r#"RetrieveEntities: {"code":-32602,"message":"Issue TNG-1 not found"}"#,
        ] {
            let tool = other.split(':').next().unwrap();
            assert!(!no_such_tool(&said(other), tool), "{other}");
        }
        assert!(missing(&said("RetrieveEntities: Entity not found: Issue")));
    }

    #[test]
    fn comments_come_flat_from_both_shapes() {
        let new = json!({"comments": {"page": {"count": 1}, "items": [
            {"id": "c1", "body": "첫 글", "createdAt": "2026-12-10T00:00:00Z", "author": {"id": "u1", "name": "Ada"},
             "replies": [{"id": "c2", "body": "답글", "createdAt": "2026-12-11T00:00:00Z", "author": null, "authorName": "Bot"}]}]}});
        let mut out = Vec::new();
        for c in items(&new["comments"]) {
            out.extend(note(c));
            out.extend(items(&c["replies"]).filter_map(note));
        }
        let got: Vec<_> = out
            .iter()
            .map(|n| (n.id.as_str(), n.author.as_deref(), n.body.as_str()))
            .collect();
        assert_eq!(
            got,
            [("c1", Some("Ada"), "첫 글"), ("c2", Some("Bot"), "답글")]
        );
        let old = json!([{"id": "c3", "body": "옛 모양", "createdAt": "2026-12-10T00:00:00Z", "author": {"name": "Bo"}}]);
        assert_eq!(
            items(&old)
                .filter_map(note)
                .next()
                .unwrap()
                .author
                .as_deref(),
            Some("Bo")
        );
    }

    use crate::fake::{FakeHttp, FakeTokens, linear_knowing};

    fn rpc(result: Value) -> Value {
        json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": result}})
    }

    /// 옛 도구의 응답: 글로 온 JSON.
    fn text(v: Value) -> Value {
        rpc(json!({"content": [{"type": "text", "text": v.to_string()}]}))
    }

    /// 새 도구의 응답: 구조화된 내용.
    fn structured(v: Value) -> Value {
        rpc(json!({"content": [], "structuredContent": v, "isError": false}))
    }

    /// 한쪽 이름만 아는 Linear MCP.
    fn server(new: bool) -> FakeHttp {
        let base = FakeHttp::default()
            .route("POST", "\"method\":\"initialize\"", rpc(json!({})))
            .route(
                "POST",
                "notifications/initialized",
                json!({"__status": 202}),
            );
        linear_knowing(new, base)
    }

    fn account() -> Account {
        let cfg: tting_task_manager_config::Config = serde_yaml::from_str(
            "accounts:\n  l: {source: linear, mcp_url: \"https://mcp.linear.test/mcp\"}\n",
        )
        .unwrap();
        Account::from_config("l", &cfg.accounts["l"])
    }

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn calls(http: &FakeHttp) -> String {
        http.calls.lock().unwrap().join("\n")
    }

    fn new_issue(key: &str, updated: &str) -> Value {
        json!({"id": format!("uuid-{key}"), "identifier": key, "title": format!("{key} 제목"), "description": "본문",
            "url": format!("https://linear.app/x/issue/{key}"), "createdAt": "2026-12-01T00:00:00Z", "updatedAt": updated,
            "completedAt": null, "canceledAt": null, "dueDate": "2026-12-20", "priority": "High", "status": "In Review", "statusType": "started",
            "assignee": {"id": "me-1", "name": "Ada", "email": "ada@acme.test"}, "creator": {"id": "u-2", "name": "Bo", "email": null},
            "project": {"id": "p1", "name": "IHMS", "url": "https://linear.app/x/project/p1"}, "team": {"id": "t1", "key": "AX"}})
    }

    fn old_issue(key: &str, updated: &str) -> Value {
        json!({"id": key, "uuid": format!("uuid-{key}"), "title": format!("{key} 제목"), "description": "본문",
            "url": format!("https://linear.app/x/issue/{key}"), "createdAt": "2026-12-01T00:00:00Z", "updatedAt": updated,
            "dueDate": "2026-12-20", "priority": {"value": 2, "name": "High"}, "status": "In Review", "statusType": "started",
            "assignee": "Ada", "assigneeId": "me-1", "createdById": "u-2", "projectId": "p1", "project": "IHMS", "team": "AX"})
    }

    /// 두 길이 같은 이슈를 같은 모양으로 읽는다 (사람의 이메일은 새 길만 바로 안다).
    fn same(new: &Issue, old: &Issue) {
        assert_eq!(
            (&new.key, &new.id, &new.title, &new.description, &new.url),
            (&old.key, &old.id, &old.title, &old.description, &old.url)
        );
        assert_eq!(
            (new.created, new.updated, new.due, new.priority),
            (old.created, old.updated, old.due, old.priority)
        );
        assert_eq!(
            (
                &new.state_type,
                &new.state_name,
                &new.assignee_id,
                &new.assignee_name,
                &new.team
            ),
            (
                &old.state_type,
                &old.state_name,
                &old.assignee_id,
                &old.assignee_name,
                &old.team
            )
        );
        assert_eq!(
            new.project.as_ref().map(|p| (&p.0, &p.1)),
            old.project.as_ref().map(|p| (&p.0, &p.1))
        );
    }

    #[tokio::test]
    async fn assigned_issues_read_the_same_from_either_server() {
        let tokens = FakeTokens::default().with("l", "t");
        let acc = account();

        // 새 이름: 한 번에 50개씩, 더 없을 때까지
        let page1: Vec<Value> = (0..PAGE)
            .map(|n| new_issue(&format!("AX-{n}"), "2026-12-15T00:00:00Z"))
            .collect();
        let new = server(true)
            .route("POST", "\"skip\":50", structured(json!({"page": {"offset": 50, "count": 1, "hasMore": false}, "issues": [new_issue("AX-99", "2026-12-14T00:00:00Z")]})))
            .route("POST", "\"name\":\"ListIssues\"", structured(json!({"page": {"offset": 0, "count": PAGE, "hasMore": true}, "issues": page1})));
        let mut l = LinearMcp::open(&acc, &new, &tokens).await.unwrap();
        let got = l.assigned_open().await.unwrap();
        assert_eq!(got.len(), PAGE + 1);
        assert_eq!(got[PAGE].assignee.as_deref(), Some("ada@acme.test"));
        assert_eq!(
            got[PAGE].creator.as_deref(),
            Some("u-2"),
            "이메일이 없으면 id"
        );
        let asked = calls(&new);
        assert!(
            asked.contains("\"assignee\":{\"$is\":\"current\"}"),
            "{asked}"
        );
        assert!(
            asked.contains(
                "\"statusType\":{\"$is\":[\"triage\",\"backlog\",\"unstarted\",\"started\"]}"
            ),
            "{asked}"
        );
        assert!(
            !asked.contains("list_issues"),
            "새 이름이 있으면 옛 이름은 부르지 않는다"
        );

        // 옛 이름: 새 이름을 한 번 불러 보고 그 세션은 옛 이름으로 부른다
        let page = |v: Vec<Value>| text(json!({"issues": v, "hasNextPage": false}));
        let old = server(false)
            .route(
                "POST",
                "\"state\":\"started\"",
                page(vec![old_issue("AX-99", "2026-12-14T00:00:00Z")]),
            )
            .route("POST", "\"state\":", page(vec![]));
        let mut l = LinearMcp::open(&acc, &old, &tokens).await.unwrap();
        let from_old = l.assigned_open().await.unwrap();
        assert_eq!(from_old.len(), 1);
        same(&got[PAGE], &from_old[0]);
        let asked = calls(&old);
        assert_eq!(
            asked.matches("\"name\":\"ListIssues\"").count(),
            1,
            "새 이름은 한 번만 불러 본다"
        );
        assert_eq!(asked.matches("\"name\":\"list_issues\"").count(), 4);
        // 같은 세션의 다음 일은 새 이름을 다시 불러 보지 않는다
        let old_one = text(old_issue("AX-1", "2026-12-14T00:00:00Z"));
        let old = server(false)
            .route("POST", "\"state\":", page(vec![]))
            .route("POST", "\"name\":\"get_issue\"", old_one);
        let mut l = LinearMcp::open(&acc, &old, &tokens).await.unwrap();
        l.assigned_open().await.unwrap();
        assert_eq!(l.issue("AX-1").await.unwrap().unwrap().key, "AX-1");
        assert!(!calls(&old).contains("RetrieveEntities"));

        // 인자가 틀렸다는 답은 옛 이름으로 돌리지 않고 오류다
        let bad = json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "error": {"code": -32602, "message": "Invalid filter"}}});
        let wrong = server(true).route("POST", "\"name\":\"ListIssues\"", bad);
        let mut l = LinearMcp::open(&acc, &wrong, &tokens).await.unwrap();
        assert!(l.assigned_open().await.is_err());
    }

    #[tokio::test]
    async fn changed_issues_read_the_same_from_either_server() {
        let tokens = FakeTokens::default().with("l", "t");
        let acc = account();
        let after = at("2026-12-12T09:00:00Z");

        // 새 필터는 날짜까지만 가른다: 그날 것부터 받아 시각은 앱이 가른다
        let new = server(true).route("POST", "\"name\":\"ListIssues\"", structured(json!({"page": {"hasMore": true}, "issues": [
            new_issue("AX-2", "2026-12-13T00:00:00Z"), new_issue("AX-1", "2026-12-12T10:00:00Z"), new_issue("AX-0", "2026-12-12T08:00:00Z")]})));
        let mut l = LinearMcp::open(&acc, &new, &tokens).await.unwrap();
        let got = l.changed_since(after).await.unwrap();
        let keys: Vec<&str> = got.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["AX-2", "AX-1"], "그날 앞 시각에 바뀐 것은 뺀다");
        let asked = calls(&new);
        assert!(
            asked.contains("\"updatedAt\":{\"$after\":\"2026-12-12\"}"),
            "{asked}"
        );
        assert!(asked.contains("\"archiveMode\":\"all\""), "{asked}");
        assert_eq!(
            asked.matches("\"name\":\"ListIssues\"").count(),
            1,
            "지난 것이 나오면 다음 쪽을 읽지 않는다"
        );

        let old = server(false)
            .route("POST", "\"name\":\"list_users\"", text(json!({"users": [{"id": "me-1", "email": "ada@acme.test"}], "hasNextPage": false})))
            .route("POST", "\"name\":\"list_issues\"", text(json!({"issues": [old_issue("AX-2", "2026-12-13T00:00:00Z")], "hasNextPage": false})));
        let mut l = LinearMcp::open(&acc, &old, &tokens).await.unwrap();
        let from_old = l.changed_since(after).await.unwrap();
        assert_eq!(from_old.len(), 1);
        same(&got[0], &from_old[0]);
        assert_eq!(
            from_old[0].assignee.as_deref(),
            Some("ada@acme.test"),
            "옛 길은 사람 목록으로 이메일을 찾는다"
        );
        assert_eq!(got[0].assignee, from_old[0].assignee);
    }

    #[tokio::test]
    async fn one_issue_its_text_and_notifications_read_from_either_server() {
        let tokens = FakeTokens::default().with("l", "t");
        let acc = account();
        let notice = json!({"id": "n1", "category": "mentions", "createdAt": "2026-12-20T00:00:00Z", "title": "T-9 제목", "subtitle": "Bo mentioned you",
            "url": "https://linear.app/x/issue/T-9/slug#comment-a"});

        let new = server(true)
            .route("POST", "\"name\":\"ListInboxNotifications\"", structured(json!({"page": {"hasMore": false}, "notifications": [notice]})))
            .route("POST", "\"id\":\"AX-404\"", structured(json!({"entities": []})))
            .route("POST", "\"id\":\"AX-405\"", rpc(json!({"isError": true, "content": [{"type": "text", "text": "Entity not found: Issue"}]})))
            .route("POST", "\"attachments\":true", structured(json!({"entities": [{"id": "uuid-AX-1", "type": "Issue", "identifier": "AX-1", "updatedAt": "2026-12-14T00:00:00Z",
                "description": "본문", "attachments": [{"url": "https://www.figma.com/design/abc"}]}]})))
            .route("POST", "\"name\":\"RetrieveEntities\"", structured(json!({"entities": [new_issue("AX-1", "2026-12-14T00:00:00Z")]})))
            .route("POST", "\"name\":\"ListIssues\"", structured(json!({"page": {"hasMore": false}, "issues": [
                {"id": "uuid-AX-1", "identifier": "AX-1", "updatedAt": "2026-12-14T00:00:00Z"}]})));
        let mut l = LinearMcp::open(&acc, &new, &tokens).await.unwrap();
        let since = at("2026-12-09T00:00:00Z");
        assert_eq!(
            l.notifications(since).await.unwrap(),
            std::slice::from_ref(&notice)
        );
        let one = l.issue("AX-1").await.unwrap().unwrap();
        assert!(
            l.issue("AX-404").await.unwrap().is_none(),
            "없는 이슈는 빈 목록으로 온다"
        );
        assert!(
            l.issue("AX-405").await.unwrap().is_none(),
            "없다고 오류로 답해도 없는 이슈다"
        );
        let (raw, changed) = l.issue_text("AX-1").await.unwrap().unwrap();
        assert!(raw.contains("figma.com/design/abc"));
        assert_eq!(changed, Some(at("2026-12-14T00:00:00Z")));
        assert_eq!(
            l.mentioning("figma.com", 40).await.unwrap(),
            [("AX-1".to_string(), Some(at("2026-12-14T00:00:00Z")))]
        );
        let asked = calls(&new);
        assert!(
            !asked.contains("get_issue"),
            "없는 이슈라는 답에 옛 이름으로 돌아가지 않는다"
        );
        assert!(
            asked.contains("\"cutoffAt\":\"2026-12-09T00:00:00Z\""),
            "{asked}"
        );
        assert!(
            asked.contains("\"categories\":[\"mentions\",\"commentsAndReplies\"]"),
            "{asked}"
        );
        assert!(asked.contains("\"$or\":[{\"title\":{\"$contains\":\"figma.com\"}},{\"description\":{\"$contains\":\"figma.com\"}}]"), "{asked}");

        let gone = rpc(
            json!({"isError": true, "content": [{"type": "text", "text": "Entity not found: Issue"}]}),
        );
        let old = server(false)
            .route(
                "POST",
                "\"name\":\"get_notifications\"",
                text(json!({"notifications": [notice]})),
            )
            .route("POST", "\"id\":\"AX-404\"", gone)
            .route(
                "POST",
                "\"name\":\"get_issue\"",
                text(old_issue("AX-1", "2026-12-14T00:00:00Z")),
            )
            .route(
                "POST",
                "\"name\":\"list_issues\"",
                text(json!({"issues": [{"id": "AX-1", "updatedAt": "2026-12-14T00:00:00Z"}]})),
            );
        let mut l = LinearMcp::open(&acc, &old, &tokens).await.unwrap();
        assert_eq!(l.notifications(since).await.unwrap(), [notice]);
        same(&one, &l.issue("AX-1").await.unwrap().unwrap());
        assert!(
            l.issue("AX-404").await.unwrap().is_none(),
            "옛 도구는 오류로 답한다"
        );
        assert_eq!(
            l.issue_text("AX-1").await.unwrap().unwrap().1,
            Some(at("2026-12-14T00:00:00Z"))
        );
        assert_eq!(
            l.mentioning("figma.com", 40).await.unwrap(),
            [("AX-1".to_string(), Some(at("2026-12-14T00:00:00Z")))]
        );
    }
}
