//! Jira(Atlassian 원격 MCP `mcp.atlassian.com/v2/mcp`, OAuth). 접근할 수 있는 사이트마다 내가 맡거나 올리거나 지켜보는
//! 최근 이슈와, 지난 수집 뒤 바뀐 이슈의 댓글을 모은다. 담당자 · 보고자 · 댓글 작성자는 명부 사람(연결한 계정이면 나,
//! 아니면 Atlassian 계정 id · 이메일)으로 잇는다. 도구 응답 모양은 실계정으로 확인하지 못해 빠진 값은 건너뛴다.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Session;
use tting_task_manager_store::items::{self, Item, NewItem};
use tting_task_manager_store::ops;

use crate::Collector;
use crate::common::{parse_time, record_link_refs, save, seen_person, target_activity};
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
/// 한 번 수집에 댓글을 읽는 이슈 수. 남은 이슈는 커서가 다음 수집으로 넘긴다.
const COMMENT_ISSUES_MAX: usize = 25;
const COMMENT_FAILS_MAX: u32 = 3;
const COMMENTS_PAGE: u32 = 50;
const READ_COMMENTS: usize = 20;
const LIST_COMMENTS: &str = "listJiraIssueComments";
pub(crate) const GET_ISSUE: &str = "getJiraIssue";

pub struct Jira;

pub(crate) fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn id_of(v: &Value) -> Option<String> {
    match v.get("id")? {
        Value::Number(n) => Some(n.to_string()),
        _ => text(v, "/id"),
    }
}

/// Jira 시각은 `2026-12-12T18:16:43.892+0900` 처럼 오프셋에 `:` 가 없다.
pub(crate) fn time(s: Option<String>) -> Option<DateTime<Utc>> {
    let s = s?;
    DateTime::parse_from_rfc3339(&s)
        .or_else(|_| DateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .ok()
        .map(|t| t.to_utc())
}

pub(crate) fn status(category: Option<&str>) -> &'static str {
    match category {
        Some("done") => "done",
        Some("indeterminate") => "in_progress",
        _ => "todo",
    }
}

/// 도구 결과에서 배열 하나: 그대로 배열이거나 `key` 아래.
pub(crate) fn list<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    v.as_array()
        .or_else(|| v.get(key).and_then(Value::as_array))
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

pub(crate) struct Site {
    pub(crate) cloud_id: String,
    pub(crate) url: String,
}

pub(crate) fn sites(v: &Value) -> Vec<Site> {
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

/// 도구 인자. 입력 스키마를 알면 그 속성 이름을 따른다: `need` 는 후보 중 스키마에 있는 이름(모르면 첫 이름),
/// `opt` 는 스키마에 있을 때만.
pub(crate) fn tool_args(
    defs: &[Value],
    tool: &str,
    need: &[(&[&str], Value)],
    opt: &[(&str, Value)],
) -> Value {
    let props = defs
        .iter()
        .find(|d| d.get("name").and_then(Value::as_str) == Some(tool))
        .and_then(|d| d.pointer("/inputSchema/properties"))
        .and_then(Value::as_object);
    let mut out = Map::new();
    for (names, v) in need {
        let name = props
            .and_then(|p| names.iter().find(|n| p.contains_key(**n)))
            .or(names.first());
        if let Some(n) = name {
            out.insert((*n).to_string(), v.clone());
        }
    }
    for (name, v) in opt {
        if props.is_some_and(|p| p.contains_key(*name)) {
            out.insert((*name).to_string(), v.clone());
        }
    }
    Value::Object(out)
}

pub(crate) fn issue_ref(cloud: &str, key: &str) -> [(&'static [&'static str], Value); 2] {
    [
        (&["cloudId"], json!(cloud)),
        (&["issueIdOrKey", "issueKey", "issueId"], json!(key)),
    ]
}

/// 이슈 댓글 한 쪽: `listJiraIssueComments`(최근 것부터), 없으면 `getJiraIssue` 의 `comment` 필드.
pub(crate) async fn comments(
    s: &mut Session<'_>,
    defs: &[Value],
    cloud: &str,
    key: &str,
) -> AppResult<Vec<Value>> {
    let has_list = defs
        .iter()
        .any(|d| d.get("name").and_then(Value::as_str) == Some(LIST_COMMENTS));
    let v = if has_list {
        let opt = [
            ("maxResults", json!(COMMENTS_PAGE)),
            ("orderBy", json!("-created")),
        ];
        let args = tool_args(defs, LIST_COMMENTS, &issue_ref(cloud, key), &opt);
        s.call(LIST_COMMENTS, args).await?
    } else {
        let opt = [("fields", json!(["comment"]))];
        let args = tool_args(defs, GET_ISSUE, &issue_ref(cloud, key), &opt);
        let v = s.call(GET_ISSUE, args).await?;
        v.pointer("/fields/comment").cloned().unwrap_or(Value::Null)
    };
    Ok(list(&v, "comments").into_iter().cloned().collect())
}

/// 본문: 글이면 그대로, ADF(Atlassian Document Format)면 글 마디를 잇는다.
pub(crate) fn body_text(v: Option<&Value>) -> String {
    fn walk(v: &Value, out: &mut String) {
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        let attr = |p: &str| text(v, p).unwrap_or_default();
        match kind {
            "text" => out.push_str(v.get("text").and_then(Value::as_str).unwrap_or("")),
            "hardBreak" => out.push('\n'),
            "mention" | "emoji" => out.push_str(&attr("/attrs/text")),
            "inlineCard" | "blockCard" => out.push_str(&attr("/attrs/url")),
            _ => {}
        }
        for c in v
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            walk(c, out);
        }
        if matches!(kind, "paragraph" | "heading" | "codeBlock" | "blockCard") {
            out.push('\n');
        }
    }
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(v @ Value::Object(_)) => {
            let mut out = String::new();
            walk(v, &mut out);
            out.trim().to_string()
        }
        _ => String::new(),
    }
}

pub(crate) async fn issue_text(s: &mut Session<'_>, site: &Site, key: &str) -> AppResult<String> {
    let defs = s.tool_defs().await?;
    let opt = [(
        "fields",
        json!(["summary", "status", "assignee", "description"]),
    )];
    let args = tool_args(&defs, GET_ISSUE, &issue_ref(&site.cloud_id, key), &opt);
    let i = s.call(GET_ISSUE, args).await?;
    let f = i.get("fields").unwrap_or(&Value::Null);
    let field = |p: &str| text(f, p).unwrap_or_default();
    let mut lines = vec![
        format!("{key} {}", field("/summary")),
        format!("status: {}", field("/status/name")),
        format!("assignee: {}", field("/assignee/displayName")),
        body_text(f.get("description")),
    ];
    let mut cs: Vec<(Option<DateTime<Utc>>, String)> = comments(s, &defs, &site.cloud_id, key)
        .await?
        .iter()
        .filter_map(|c| {
            let body = body_text(c.get("body"));
            let who = text(c, "/author/displayName").unwrap_or_else(|| "?".into());
            (!body.is_empty()).then(|| (time(text(c, "/created")), format!("{who}: {body}")))
        })
        .collect();
    cs.sort_by_key(|c| c.0);
    let skip = cs.len().saturating_sub(READ_COMMENTS);
    lines.extend(cs.drain(skip..).map(|c| c.1));
    Ok(lines.join("\n"))
}

struct Changed {
    site: usize,
    key: String,
    updated: DateTime<Utc>,
    issue: Item,
}

impl Jira {
    async fn person(
        env: &CollectEnv,
        acc: &Account,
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
        let mail = text(u, "/emailAddress");
        if let Some(e) = &mail
            && let Some(p) = items::person_for(&env.store, "email", e).await?
        {
            return Ok(Some(p));
        }
        let Some(id) = text(u, "/accountId").or_else(|| mail.clone()) else {
            return Ok(None);
        };
        let name = text(u, "/displayName");
        seen_person(
            &env.store,
            acc,
            "atlassian",
            &id,
            None,
            name.as_deref(),
            mail.as_deref(),
        )
        .await
    }

    async fn save_issue(
        env: &CollectEnv,
        acc: &Account,
        site: &Site,
        me: Option<&(String, String)>,
        i: &Value,
        rep: &mut Report,
    ) -> AppResult<Option<(String, DateTime<Utc>, Item)>> {
        let Some(key) = text(i, "/key") else {
            return Ok(None);
        };
        let f = i.get("fields").unwrap_or(&Value::Null);
        let updated = time(text(f, "/updated")).unwrap_or_else(Utc::now);
        let created = time(text(f, "/created"));
        let assignee = Self::person(env, acc, me, f.get("assignee")).await?;
        let reporter = Self::person(env, acc, me, f.get("reporter")).await?;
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
        Ok(Some((key, updated, saved)))
    }

    #[allow(clippy::too_many_arguments)]
    async fn save_comment(
        env: &CollectEnv,
        acc: &Account,
        site: &Site,
        me: Option<&(String, String)>,
        issue: &Item,
        key: &str,
        c: &Value,
        rep: &mut Report,
    ) -> AppResult<()> {
        let updated = time(text(c, "/updated"));
        let (Some(id), Some(at)) = (id_of(c), time(text(c, "/created")).or(updated)) else {
            rep.bump("comments_skipped");
            return Ok(());
        };
        if !acc.allows(at) {
            rep.bump("before_collect_from");
            return Ok(());
        }
        let author = Self::person(env, acc, me, c.get("author")).await?;
        let body = body_text(c.get("body"));
        let item = save(
            &env.store,
            acc,
            rep,
            NewItem {
                kind: "message".into(),
                title: body
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(|l| clip(l, 80)),
                body: Some(body.clone()),
                source: SOURCE.into(),
                source_id: format!("{}:{key}/comment/{id}", site.cloud_id),
                account: Some(acc.name.clone()),
                url: issue
                    .url
                    .as_ref()
                    .map(|u| format!("{u}?focusedCommentId={id}")),
                meta: json!({
                    "key": key,
                    "comment_id": id,
                    "site": site.url,
                    "thread_key": format!("jira:{}:{key}", site.cloud_id),
                }),
                created_at: Some(at),
                updated_at: updated,
                ..Default::default()
            },
            author.as_deref(),
            "post",
            at,
        )
        .await?;
        items::add_link(&env.store, &item.id, &issue.id, "part_of", "collect", None).await?;
        record_link_refs(&env.store, &item, &body, rep).await?;
        rep.bump("comments");
        Ok(())
    }

    /// 바뀐 이슈를 오래된 것부터 `COMMENT_ISSUES_MAX` 개까지 댓글을 읽는다. 읽은 마지막 이슈의 수정 시각을 돌려준다.
    async fn read_comments(
        env: &CollectEnv,
        acc: &Account,
        s: &mut Session<'_>,
        me: Option<&(String, String)>,
        sites: &[Site],
        mut changed: Vec<Changed>,
        rep: &mut Report,
    ) -> AppResult<Option<DateTime<Utc>>> {
        if changed.is_empty() {
            return Ok(None);
        }
        changed.sort_by_key(|c| c.updated);
        let defs = match s.tool_defs().await {
            Ok(d) => d,
            Err(e) => {
                rep.note = Some(format!("comments: {e}"));
                return Ok(None);
            }
        };
        let (mut last, mut fails, mut read) = (None, 0, 0);
        for c in &changed {
            if read >= COMMENT_ISSUES_MAX || fails >= COMMENT_FAILS_MAX {
                break;
            }
            let site = &sites[c.site];
            match comments(s, &defs, &site.cloud_id, &c.key).await {
                Ok(list) => {
                    for v in &list {
                        Self::save_comment(env, acc, site, me, &c.issue, &c.key, v, rep).await?;
                    }
                }
                Err(e) => {
                    fails += 1;
                    rep.bump("comments_failed");
                    rep.note.get_or_insert_with(|| format!("comments: {e}"));
                }
            }
            read += 1;
            last = Some(c.updated);
        }
        if read < changed.len() {
            rep.add("comments_deferred", (changed.len() - read) as i64);
        }
        Ok(last)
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
        let sub =
            ops::ensure_subscription(&env.store, &acc.name, SOURCE, "account", &acc.name, None)
                .await?;
        let since = ops::get_cursor(&env.store, &sub.id)
            .await?
            .and_then(|c| parse_time(Some(&c)))
            .or(acc.collect_from);
        let jql = format!(
            "(assignee = currentUser() OR reporter = currentUser() OR watcher = currentUser()) AND updated >= -{SINCE_DAYS}d ORDER BY updated DESC"
        );
        let mut changed = Vec::new();
        for (n, site) in found.iter().enumerate() {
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
                    if let Some((key, updated, issue)) =
                        Self::save_issue(env, acc, site, me.as_ref(), i, rep).await?
                        && since.is_none_or(|t| updated > t)
                    {
                        changed.push(Changed {
                            site: n,
                            key,
                            updated,
                            issue,
                        });
                    }
                }
                page = text(&v, "/nextPageToken");
                if page.is_none() || v.get("isLast").and_then(Value::as_bool) == Some(true) {
                    break;
                }
            }
        }
        let last = Self::read_comments(env, acc, &mut s, me.as_ref(), &found, changed, rep).await?;
        if let Some(t) = last {
            ops::set_sync(&env.store, &sub.id, Some(&t.to_rfc3339()), "ok", None).await?;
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

    #[test]
    fn adf_bodies_and_tool_args() {
        let adf = json!({"type": "doc", "version": 1, "content": [
            {"type": "paragraph", "content": [
                {"type": "mention", "attrs": {"id": "acc-me", "text": "@나"}},
                {"type": "text", "text": " 확인 부탁"},
                {"type": "hardBreak"},
                {"type": "inlineCard", "attrs": {"url": "https://acme.atlassian.net/browse/OPS-8"}}
            ]},
            {"type": "bulletList", "content": [{"type": "listItem", "content": [
                {"type": "paragraph", "content": [{"type": "text", "text": "로그"}]}
            ]}]},
            {"type": "unknownNode"}
        ]});
        assert_eq!(
            body_text(Some(&adf)),
            "@나 확인 부탁\nhttps://acme.atlassian.net/browse/OPS-8\n로그"
        );
        assert_eq!(body_text(Some(&json!(" 그냥 글 "))), "그냥 글");
        assert_eq!(body_text(None), "");
        assert_eq!(id_of(&json!({"id": 10001})).as_deref(), Some("10001"));

        let defs = [
            json!({"name": "getJiraIssue", "inputSchema": {"properties": {"cloudId": {}, "issueKey": {}, "fields": {}}}}),
        ];
        let opt = [("fields", json!(["comment"])), ("orderBy", json!("x"))];
        assert_eq!(
            tool_args(&defs, "getJiraIssue", &issue_ref("c1", "OPS-7"), &opt),
            json!({"cloudId": "c1", "issueKey": "OPS-7", "fields": ["comment"]})
        );
        assert_eq!(
            tool_args(&[], "getJiraIssue", &issue_ref("c1", "OPS-7"), &opt),
            json!({"cloudId": "c1", "issueIdOrKey": "OPS-7"}),
            "스키마를 모르면 선택 인자는 보내지 않는다"
        );
    }
}
