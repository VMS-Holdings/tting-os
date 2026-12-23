//! 링크 하나의 원문 읽기 (Watch 가 쓴다). 수집과 같은 계정 설정 · 토큰(accounts 단일 갱신자) ·
//! MCP 세션으로 읽는다. 쓰기는 하지 않는다.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;

use crate::env::{Account, Body, Http, Tokens};
use crate::linear_mcp::LinearMcp;
use crate::{jira, linear, notion};

#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    Content(String),
    /// 읽지 않음 (사유)
    Skip(String),
}

/// `source`(slack · notion · linear · github · jira) 계정으로 `url` 원문을 읽는다. 그 소스 계정이 없거나
/// 연결되지 않았으면 `Skip`.
pub async fn read(
    http: &dyn Http,
    tokens: &dyn Tokens,
    config: &Config,
    source: &str,
    url: &str,
) -> AppResult<Read> {
    let accounts: Vec<Account> = config
        .accounts
        .iter()
        .filter(|(_, a)| a.source == source)
        .map(|(name, a)| Account::from_config(name, a))
        .collect();
    let Some(acc) = accounts.first() else {
        return Ok(Read::Skip(format!("no {source} account")));
    };
    let r = match source {
        "slack" => read_slack(http, tokens, acc, url).await,
        "notion" => read_notion(http, tokens, acc, url).await,
        "linear" => read_linear(http, tokens, acc, url).await,
        "github" => read_github(http, tokens, acc, url).await,
        jira::SOURCE => read_jira(http, tokens, &accounts, url).await,
        s => return Err(AppError::invalid(format!("unknown source: {s}"))),
    };
    match r {
        Err(e)
            if e.key()
                .is_some_and(tting_task_manager_accounts::client::is_account_key) =>
        {
            Ok(Read::Skip(e.text().to_string()))
        }
        r => r,
    }
}

static SLACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/archives/([A-Z0-9]+)(?:/p(\d{10})(\d{6}))?").unwrap());

async fn read_slack(
    http: &dyn Http,
    tokens: &dyn Tokens,
    acc: &Account,
    url: &str,
) -> AppResult<Read> {
    let Some(c) = SLACK.captures(url) else {
        return Ok(Read::Skip("not a Slack message link".into()));
    };
    let channel = c[1].to_string();
    let thread = url
        .split("thread_ts=")
        .nth(1)
        .map(|t| t.split('&').next().unwrap_or(t).to_string());
    let ts = thread.or_else(|| c.get(2).map(|a| format!("{}.{}", a.as_str(), &c[3])));
    let api = tting_task_manager_slack::Api {
        http,
        tokens,
        account: &acc.name,
    };
    let v = match ts {
        Some(ts) => {
            api.call(
                "conversations.replies",
                &[("channel", channel), ("ts", ts), ("limit", "200".into())],
            )
            .await?
        }
        None => {
            api.call(
                "conversations.history",
                &[("channel", channel), ("limit", "50".into())],
            )
            .await?
        }
    };
    // 반응 · 시각은 버리고 작성자 · 본문만
    let lines: Vec<String> = v["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            format!(
                "{}: {}",
                m["user"].as_str().unwrap_or("?"),
                m["text"].as_str().unwrap_or("")
            )
        })
        .collect();
    Ok(Read::Content(lines.join("\n")))
}

static NOTION_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([0-9a-f]{32})(?:[?#].*)?$").unwrap());

async fn read_notion(
    http: &dyn Http,
    tokens: &dyn Tokens,
    acc: &Account,
    url: &str,
) -> AppResult<Read> {
    let clean = url.replace('-', "");
    let Some(c) = NOTION_ID.captures(&clean) else {
        return Ok(Read::Skip("no page id in the Notion link".into()));
    };
    let id = &c[1];
    if acc.extra_str("mcp_url").is_some() {
        let mut s = acc.mcp(http, tokens).await?;
        let tools = s.tools().await?;
        let fetch = notion::pick(&tools, &["notion-fetch", "fetch"])
            .ok_or_else(|| AppError::unavailable("notion MCP has no fetch tool"))?;
        let v = s.call(fetch, json!({"id": id})).await?;
        return Ok(Read::Content(notion::fetched_text(&v)));
    }
    let token = tokens.access_token(&acc.name, None).await?;
    let v = http
        .request(
            "GET",
            &format!("{}blocks/{id}/children?page_size=100", notion::API),
            &notion::headers(&token),
            None,
        )
        .await?;
    Ok(Read::Content(notion::blocks_text(&v)))
}

static LINEAR_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/issue/([A-Za-z0-9]+-\d+)").unwrap());

async fn read_linear(
    http: &dyn Http,
    tokens: &dyn Tokens,
    acc: &Account,
    url: &str,
) -> AppResult<Read> {
    let Some(c) = LINEAR_ID.captures(url) else {
        return Ok(Read::Skip("not a Linear issue link".into()));
    };
    let key = &c[1];
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    if acc.extra_str("mcp_url").is_some() {
        let mut linear = LinearMcp::open(acc, http, tokens).await?;
        let Some(i) = linear.issue(key).await? else {
            return Ok(Read::Skip("no such Linear issue".into()));
        };
        let mut lines = vec![
            format!("{} {}", i.key, i.title.unwrap_or_default()),
            format!("status: {}", i.state_name),
            format!("assignee: {}", i.assignee_name.unwrap_or_default()),
            i.description,
        ];
        // 댓글을 못 읽는 서버면 댓글 없이 읽는다
        for n in linear.comments(key).await.unwrap_or_default() {
            lines.push(format!("{}: {}", n.author.unwrap_or_default(), n.body));
        }
        return Ok(Read::Content(lines.join("\n")));
    }
    let token = tokens.access_token(&acc.name, None).await?;
    let q = "query($id:String!){ issue(id:$id){ identifier title description state{ name } assignee{ name } comments(first:50){ nodes{ body user{ name } } } } }";
    let v = http
        .request(
            "POST",
            linear::GRAPHQL,
            &[("Authorization".into(), format!("Bearer {token}"))],
            Some(Body::Json(json!({"query": q, "variables": {"id": key}}))),
        )
        .await?;
    let i = &v["data"]["issue"];
    if i.is_null() {
        return Err(AppError::unavailable(format!(
            "could not read Linear issue {key}"
        )));
    }
    let mut lines = vec![
        format!("{} {}", s(&i["identifier"]), s(&i["title"])),
        format!("status: {}", s(&i["state"]["name"])),
        format!("assignee: {}", s(&i["assignee"]["name"])),
        s(&i["description"]),
    ];
    for n in i["comments"]["nodes"].as_array().into_iter().flatten() {
        lines.push(format!("{}: {}", s(&n["user"]["name"]), s(&n["body"])));
    }
    Ok(Read::Content(lines.join("\n")))
}

static GH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"github\.com/([^/]+)/([^/]+)/(issues|pull)/(\d+)").unwrap());

async fn read_github(
    http: &dyn Http,
    tokens: &dyn Tokens,
    acc: &Account,
    url: &str,
) -> AppResult<Read> {
    let Some(c) = GH.captures(url) else {
        return Ok(Read::Skip("not a GitHub issue or pull request link".into()));
    };
    let token = tokens.access_token(&acc.name, None).await?;
    let headers = crate::github::headers(&token);
    let base = format!(
        "{}/repos/{}/{}/issues/{}",
        crate::github::api_base(),
        &c[1],
        &c[2],
        &c[4]
    );
    let issue = http.request("GET", &base, &headers, None).await?;
    let notes = http
        .request(
            "GET",
            &format!("{base}/comments?per_page=100"),
            &headers,
            None,
        )
        .await?;
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    let mut lines = vec![
        s(&issue["title"]),
        format!("state: {}", s(&issue["state"])),
        s(&issue["body"]),
    ];
    for n in notes.as_array().into_iter().flatten() {
        lines.push(format!("{}: {}", s(&n["user"]["login"]), s(&n["body"])));
    }
    Ok(Read::Content(lines.join("\n")))
}

static JIRA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https?://([a-z0-9-]+\.atlassian\.net)/browse/([a-z][a-z0-9_]*-\d+)").unwrap()
});

fn host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("")
        .to_lowercase()
}

async fn read_jira(
    http: &dyn Http,
    tokens: &dyn Tokens,
    accounts: &[Account],
    url: &str,
) -> AppResult<Read> {
    let Some(c) = JIRA.captures(url) else {
        return Ok(Read::Skip("not a Jira issue link".into()));
    };
    let (site_host, key) = (c[1].to_lowercase(), c[2].to_uppercase());
    for acc in accounts {
        let mut s = acc.mcp(http, tokens).await?;
        let found = jira::sites(&s.call("getAccessibleAtlassianResources", json!({})).await?);
        if let Some(site) = found.iter().find(|x| host(&x.url) == site_host) {
            return Ok(Read::Content(jira::issue_text(&mut s, site, &key).await?));
        }
    }
    Ok(Read::Skip(format!("no Atlassian account for {site_host}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeHttp, FakeTokens};

    fn cfg(y: &str) -> Config {
        serde_yaml::from_str(y).unwrap()
    }

    #[tokio::test]
    async fn skips_without_account_or_token() {
        let http = FakeHttp::default();
        let tokens = FakeTokens::default();
        let none = cfg("{}");
        let r = read(
            &http,
            &tokens,
            &none,
            "slack",
            "https://a.slack.com/archives/C1",
        )
        .await
        .unwrap();
        assert!(matches!(r, Read::Skip(_)));
        let shape = cfg("accounts:\n  w_slack: {source: slack}\n");
        let r = read(&http, &tokens, &shape, "slack", "https://a.slack.com/x")
            .await
            .unwrap();
        assert_eq!(r, Read::Skip("not a Slack message link".into()));
    }

    /// Linear 이슈는 새 이름만 아는 서버에서도, 옛 이름만 아는 서버에서도 같은 글로 읽힌다. 댓글을 못 읽으면 댓글 없이 읽는다.
    #[tokio::test]
    async fn reads_a_linear_issue_from_the_new_tools_and_from_the_old_ones() {
        use crate::fake::linear_knowing;
        let rpc = |result: Value| json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": result}});
        let text = |v: Value| rpc(json!({"content": [{"type": "text", "text": v.to_string()}]}));
        let structured = |v: Value| rpc(json!({"content": [], "structuredContent": v}));
        let session = |new: bool| {
            let base = FakeHttp::default()
                .route("POST", "\"method\":\"initialize\"", rpc(json!({})))
                .route(
                    "POST",
                    "notifications/initialized",
                    json!({"__status": 202}),
                );
            linear_knowing(new, base)
        };
        let tokens = FakeTokens::default().with("w_linear", "t-1");
        let c = cfg(
            "accounts:\n  w_linear: {source: linear, mcp_url: \"https://mcp.linear.test/mcp\"}\n",
        );
        let url = "https://linear.app/acme/issue/TNG-1/title";
        let want = "TNG-1 제목\nstatus: Todo\nassignee: Ada\n본문\nBo: 확인했어요\nCy: 답글";

        let new = session(true)
            .route(
                "POST",
                "\"comments\":{",
                structured(json!({"entities": [{"id": "i1", "type": "Issue", "comments": {"page": {"count": 1}, "items": [
                    {"id": "c1", "body": "확인했어요", "createdAt": "2026-12-10T00:00:00Z", "author": {"id": "u2", "name": "Bo"},
                     "replies": [{"id": "c2", "body": "답글", "createdAt": "2026-12-11T00:00:00Z", "author": null, "authorName": "Cy"}]}]}}]})),
            )
            .route(
                "POST",
                "\"name\":\"RetrieveEntities\"",
                structured(json!({"entities": [{"id": "i1", "type": "Issue", "identifier": "TNG-1", "title": "제목", "status": "Todo", "statusType": "unstarted",
                    "priority": "High", "assignee": {"id": "u1", "name": "Ada", "email": "ada@acme.test"}, "description": "본문"}]})),
            );
        let r = read(&new, &tokens, &c, "linear", url).await.unwrap();
        assert_eq!(r, Read::Content(want.into()));
        assert!(
            !new.calls.lock().unwrap().join("\n").contains("get_issue"),
            "새 이름이 있으면 옛 이름은 부르지 않는다"
        );

        let old = session(false)
            .route(
                "POST",
                "\"name\":\"get_issue\"",
                text(json!({"id": "TNG-1", "uuid": "i1", "title": "제목", "status": "Todo", "statusType": "unstarted", "assignee": "Ada", "assigneeId": "u1", "description": "본문"})),
            )
            .route(
                "POST",
                "\"name\":\"list_comments\"",
                text(json!({"comments": [
                    {"id": "c1", "body": "확인했어요", "createdAt": "2026-12-10T00:00:00Z", "author": {"id": "u2", "name": "Bo"}},
                    {"id": "c2", "body": "답글", "createdAt": "2026-12-11T00:00:00Z", "author": {"name": "Cy"}, "parentId": "c1"}]})),
            );
        let r = read(&old, &tokens, &c, "linear", url).await.unwrap();
        assert_eq!(r, Read::Content(want.into()));

        // 댓글 도구가 없는 서버면 댓글 없이 읽는다
        let bare = session(false).route(
            "POST",
            "\"name\":\"get_issue\"",
            text(json!({"id": "TNG-1", "title": "제목", "status": "Todo", "assignee": "Ada", "description": "본문"})),
        );
        let r = read(&bare, &tokens, &c, "linear", url).await.unwrap();
        assert_eq!(
            r,
            Read::Content("TNG-1 제목\nstatus: Todo\nassignee: Ada\n본문".into())
        );

        // 없는 이슈
        let none = session(true).route(
            "POST",
            "\"name\":\"RetrieveEntities\"",
            structured(json!({"entities": []})),
        );
        let r = read(&none, &tokens, &c, "linear", url).await.unwrap();
        assert!(matches!(r, Read::Skip(_)), "{r:?}");
    }

    #[tokio::test]
    async fn reads_slack_thread_and_github_issue() {
        let http = FakeHttp::default()
            .route(
                "GET",
                "conversations.replies?channel=C1&ts=1700000000.123456",
                json!({"ok": true, "messages": [{"user": "U1", "text": "배포 금요일"}]}),
            )
            .route(
                "GET",
                "repos/a/b/issues/3/comments",
                json!([{"user": {"login": "bob"}, "body": "확인"}]),
            )
            .route(
                "GET",
                "repos/a/b/issues/3",
                json!({"title": "버그", "state": "open", "body": "본문"}),
            );
        let tokens = FakeTokens::default()
            .with("w_slack", "xoxb-1")
            .with("w_gh", "gh-1");
        let c = cfg("accounts:\n  w_slack: {source: slack}\n  w_gh: {source: github}\n");
        let r = read(
            &http,
            &tokens,
            &c,
            "slack",
            "https://a.slack.com/archives/C1/p1700000000123456",
        )
        .await
        .unwrap();
        assert_eq!(r, Read::Content("U1: 배포 금요일".into()));
        let r = read(
            &http,
            &tokens,
            &c,
            "github",
            "https://github.com/a/b/pull/3",
        )
        .await
        .unwrap();
        assert_eq!(
            r,
            Read::Content("버그\nstate: open\n본문\nbob: 확인".into())
        );
    }

    fn tool(v: &Value) -> Value {
        let rpc = json!({"jsonrpc": "2.0", "id": 1, "result": {"content": [{"type": "text", "text": v.to_string()}]}});
        json!({"__status": 200, "__body": rpc})
    }

    #[tokio::test]
    async fn reads_jira_issue_over_mcp() {
        let http = FakeHttp::default()
            .route(
                "POST",
                "\"method\":\"initialize\"",
                json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 0, "result": {}}}),
            )
            .route("POST", "notifications/initialized", json!({"__status": 202}))
            .route(
                "POST",
                "\"method\":\"tools/list\"",
                json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 1, "result": {"tools": [
                    {"name": "getJiraIssue", "inputSchema": {"properties": {"cloudId": {}, "issueIdOrKey": {}, "fields": {}}}},
                    {"name": "listJiraIssueComments", "inputSchema": {"properties": {"cloudId": {}, "issueIdOrKey": {}, "maxResults": {}}}}
                ]}}}),
            )
            .route(
                "POST",
                "getAccessibleAtlassianResources",
                tool(&json!([{"id": "cloud-1", "url": "https://acme.atlassian.net", "scopes": ["read:jira-work"]}])),
            )
            .route(
                "POST",
                "\"name\":\"getJiraIssue\"",
                tool(&json!({"key": "OPS-7", "fields": {
                    "summary": "배포 점검", "status": {"name": "진행 중"},
                    "assignee": {"displayName": "나"},
                    "description": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "금요일 배포"}]}]}
                }})),
            )
            .route(
                "POST",
                "\"name\":\"listJiraIssueComments\"",
                tool(&json!({"comments": [
                    {"id": "2", "created": "2026-12-14T11:00:00.000+0900", "author": {"displayName": "Kim"}, "body": "확인"},
                    {"id": "1", "created": "2026-12-14T10:00:00.000+0900", "author": {"displayName": "Bob"}},
                    {"weird": true}
                ]})),
            );
        let tokens = FakeTokens::default().with("w_jira", "atl-1");
        let c = cfg(
            "accounts:\n  w_jira: {source: jira, mcp_url: \"https://mcp.atlassian.com/v2/mcp\"}\n",
        );
        let r = read(
            &http,
            &tokens,
            &c,
            "jira",
            "https://ACME.atlassian.net/browse/ops-7?focusedCommentId=2",
        )
        .await
        .unwrap();
        assert_eq!(
            r,
            Read::Content(
                "OPS-7 배포 점검\nstatus: 진행 중\nassignee: 나\n금요일 배포\nKim: 확인".into()
            )
        );
        let calls = http.calls.lock().unwrap().join("\n");
        assert!(calls.contains("\"issueIdOrKey\":\"OPS-7\""), "{calls}");
        assert!(calls.contains("\"maxResults\":50"), "{calls}");

        let r = read(
            &http,
            &tokens,
            &c,
            "jira",
            "https://other.atlassian.net/browse/OPS-7",
        )
        .await
        .unwrap();
        assert_eq!(
            r,
            Read::Skip("no Atlassian account for other.atlassian.net".into())
        );
        let none = cfg("{}");
        let r = read(
            &http,
            &tokens,
            &none,
            "jira",
            "https://acme.atlassian.net/browse/OPS-7",
        )
        .await
        .unwrap();
        assert!(matches!(r, Read::Skip(_)));
    }
}
