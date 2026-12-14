//! 링크 하나의 원문 읽기 (Watch 가 쓴다). 수집과 같은 계정 설정 · 토큰(accounts 단일 갱신자) ·
//! MCP 세션으로 읽는다. 쓰기는 하지 않는다.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Config;

use crate::env::{Account, Body, Http, Tokens};
use crate::{linear, mcp, notion, slack};

#[derive(Debug, Clone, PartialEq)]
pub enum Read {
    Content(String),
    /// 읽지 않음 (사유)
    Skip(String),
}

/// `source`(slack · notion · linear · github) 계정으로 `url` 원문을 읽는다. 그 소스 계정이 없거나
/// 연결되지 않았으면 `Skip`.
pub async fn read(
    http: &dyn Http,
    tokens: &dyn Tokens,
    config: &Config,
    source: &str,
    url: &str,
) -> AppResult<Read> {
    let Some((name, a)) = config.accounts.iter().find(|(_, a)| a.source == source) else {
        return Ok(Read::Skip(format!("no {source} account")));
    };
    let acc = Account::from_config(name, a);
    let r = match source {
        "slack" => read_slack(http, tokens, &acc, url).await,
        "notion" => read_notion(http, tokens, &acc, url).await,
        "linear" => read_linear(http, tokens, &acc, url).await,
        "github" => read_github(http, tokens, &acc, url).await,
        s => return Err(AppError::invalid(format!("unknown source: {s}"))),
    };
    match r {
        Err(e)
            if e.key()
                .is_some_and(tting_os_accounts::client::is_account_key) =>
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
    let api = slack::Api {
        http,
        token: tokens.access_token(&acc.name, None).await?,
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
        let mut s = mcp::connect(http, tokens, acc).await?;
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
        let mut m = mcp::connect(http, tokens, acc).await?;
        let i = m.call("get_issue", json!({"id": key})).await?;
        let mut lines = vec![
            format!("{} {}", s(&i["identifier"]), s(&i["title"])),
            format!("status: {}", s(&i["status"])),
            format!("assignee: {}", s(&i["assignee"])),
            s(&i["description"]),
        ];
        if m.tools().await?.iter().any(|t| t == "list_comments") {
            let cs = m.call("list_comments", json!({"issueId": key})).await?;
            for n in cs["comments"].as_array().into_iter().flatten() {
                lines.push(format!("{}: {}", s(&n["author"]), s(&n["body"])));
            }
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
}
