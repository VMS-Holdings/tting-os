//! 대상 읽기 (읽기 API 만). 토큰이 없으면 건너뛴다.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_outputs::tokens::token;
use tting_os_runtime::Ctx;

#[derive(Debug, Clone, PartialEq)]
pub enum Fetched {
    /// 읽은 원문 (web 은 HTML, 나머지는 텍스트)
    Content(String),
    /// 읽지 않음 (사유)
    Skip(String),
}

/// URL → 종류.
pub fn kind_of(url: &str) -> &'static str {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    if host.ends_with("slack.com") {
        "slack"
    } else if host.ends_with("notion.so") || host.ends_with("notion.site") {
        "notion"
    } else if host.ends_with("linear.app") {
        "linear"
    } else if host == "github.com" || host.ends_with(".github.com") {
        "github"
    } else {
        "web"
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("tting-os-watch/1")
        .build()
        .expect("http client")
}

fn unavailable(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(tting_os_scrub::scrubbed_line(&format!("{what}: {e}"), 300))
}

/// 감시 대상 원문을 읽는다. 토큰은 키 저장소의 그 소스 계정 것 (05 §1).
pub async fn fetch(ctx: &Ctx, kind: &str, url: &str) -> AppResult<Fetched> {
    match kind {
        "web" => web(url).await,
        "slack" => slack(token(ctx, "slack", None).await?, url).await,
        "notion" => notion(token(ctx, "notion", None).await?, url).await,
        "linear" => linear(token(ctx, "linear", None).await?, url).await,
        "github" => github(token(ctx, "github", None).await?, url).await,
        k => Err(AppError::invalid(format!("unknown watch kind: {k}"))),
    }
}

pub async fn web(url: &str) -> AppResult<Fetched> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Ok(Fetched::Skip("http(s) 가 아님".into()));
    }
    let r = client()
        .get(url)
        .send()
        .await
        .map_err(|e| unavailable("web", e))?;
    if !r.status().is_success() {
        return Err(AppError::unavailable(format!("web HTTP {}", r.status())));
    }
    let text = r.text().await.map_err(|e| unavailable("web", e))?;
    Ok(Fetched::Content(text))
}

static SLACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/archives/([A-Z0-9]+)(?:/p(\d{10})(\d{6}))?").unwrap());

fn slack_api() -> String {
    std::env::var("TTING_OS_SLACK_API_URL").unwrap_or_else(|_| "https://slack.com/api".into())
}

async fn slack(tok: Option<String>, url: &str) -> AppResult<Fetched> {
    let Some(tok) = tok else {
        return Ok(Fetched::Skip("Slack 토큰 없음".into()));
    };
    let Some(c) = SLACK.captures(url) else {
        return Ok(Fetched::Skip("Slack 링크 모양이 아님".into()));
    };
    let channel = &c[1];
    let thread = url
        .split("thread_ts=")
        .nth(1)
        .map(|t| t.split('&').next().unwrap_or(t).to_string());
    let ts = thread.or_else(|| c.get(2).map(|a| format!("{}.{}", a.as_str(), &c[3])));
    let (method, q) = match &ts {
        Some(ts) => (
            "conversations.replies",
            vec![
                ("channel", channel.to_string()),
                ("ts", ts.clone()),
                ("limit", "200".into()),
            ],
        ),
        None => (
            "conversations.history",
            vec![("channel", channel.to_string()), ("limit", "50".into())],
        ),
    };
    let v: Value = client()
        .get(format!("{}/{method}", slack_api()))
        .bearer_auth(tok)
        .query(&q)
        .send()
        .await
        .map_err(|e| unavailable("Slack", e))?
        .json()
        .await
        .map_err(|e| unavailable("Slack", e))?;
    if v["ok"] != true {
        return Err(AppError::unavailable(format!(
            "Slack error: {}",
            v["error"].as_str().unwrap_or("?")
        )));
    }
    // 반응·시각은 버리고 작성자·본문만
    let lines: Vec<String> = v["messages"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|m| {
                    format!(
                        "{}: {}",
                        m["user"].as_str().unwrap_or("?"),
                        m["text"].as_str().unwrap_or("")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Fetched::Content(lines.join("\n")))
}

static NOTION_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([0-9a-f]{32})(?:[?#].*)?$").unwrap());

fn notion_api() -> String {
    std::env::var("TTING_OS_NOTION_API_URL").unwrap_or_else(|_| "https://api.notion.com/v1".into())
}

async fn notion(tok: Option<String>, url: &str) -> AppResult<Fetched> {
    let Some(tok) = tok else {
        return Ok(Fetched::Skip("Notion 토큰 없음".into()));
    };
    let clean = url.replace('-', "");
    let Some(c) = NOTION_ID.captures(&clean) else {
        return Ok(Fetched::Skip("Notion 링크에 페이지 id 없음".into()));
    };
    let id = &c[1];
    let v: Value = client()
        .get(format!(
            "{}/blocks/{id}/children?page_size=100",
            notion_api()
        ))
        .bearer_auth(tok)
        .header("Notion-Version", "2022-06-28")
        .send()
        .await
        .map_err(|e| unavailable("Notion", e))?
        .json()
        .await
        .map_err(|e| unavailable("Notion", e))?;
    if v["object"] == "error" {
        return Err(AppError::unavailable(format!(
            "Notion error: {}",
            v["message"].as_str().unwrap_or("?")
        )));
    }
    let mut lines = Vec::new();
    for b in v["results"].as_array().into_iter().flatten() {
        let t = b["type"].as_str().unwrap_or("");
        let text: String = b[t]["rich_text"]
            .as_array()
            .map(|a| a.iter().filter_map(|r| r["plain_text"].as_str()).collect())
            .unwrap_or_default();
        if !text.is_empty() {
            lines.push(text);
        }
    }
    Ok(Fetched::Content(lines.join("\n")))
}

static LINEAR_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/issue/([A-Za-z0-9]+-\d+)").unwrap());

async fn linear(tok: Option<String>, url: &str) -> AppResult<Fetched> {
    let Some(tok) = tok else {
        return Ok(Fetched::Skip("Linear 토큰 없음".into()));
    };
    let Some(c) = LINEAR_ID.captures(url) else {
        return Ok(Fetched::Skip("Linear 이슈 링크가 아님".into()));
    };
    // 읽기 질의만 (쓰기는 outputs 만 한다)
    let q = "query($id:String!){ issue(id:$id){ identifier title description state{ name } assignee{ name } comments(first:50){ nodes{ body user{ name } } } } }";
    let auth = if tok.starts_with("lin_api_") {
        tok
    } else {
        format!("Bearer {tok}")
    };
    let url_api = std::env::var("TTING_OS_LINEAR_API_URL")
        .unwrap_or_else(|_| "https://api.linear.app/graphql".into());
    let v: Value = client()
        .post(url_api)
        .header("authorization", auth)
        .json(&json!({"query": q, "variables": {"id": &c[1]}}))
        .send()
        .await
        .map_err(|e| unavailable("Linear", e))?
        .json()
        .await
        .map_err(|e| unavailable("Linear", e))?;
    let i = &v["data"]["issue"];
    if i.is_null() {
        return Err(AppError::unavailable(format!(
            "could not read Linear issue {}",
            &c[1]
        )));
    }
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    let mut lines = vec![
        format!("{} {}", s(&i["identifier"]), s(&i["title"])),
        format!("상태: {}", s(&i["state"]["name"])),
        format!("담당: {}", s(&i["assignee"]["name"])),
        s(&i["description"]),
    ];
    for n in i["comments"]["nodes"].as_array().into_iter().flatten() {
        lines.push(format!("{}: {}", s(&n["user"]["name"]), s(&n["body"])));
    }
    Ok(Fetched::Content(lines.join("\n")))
}

static GH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"github\.com/([^/]+)/([^/]+)/(issues|pull)/(\d+)").unwrap());

async fn github(tok: Option<String>, url: &str) -> AppResult<Fetched> {
    let Some(tok) = tok else {
        return Ok(Fetched::Skip("GitHub 토큰 없음".into()));
    };
    let Some(c) = GH.captures(url) else {
        return web(url).await;
    };
    let api = std::env::var("TTING_OS_GITHUB_API_URL")
        .unwrap_or_else(|_| "https://api.github.com".into());
    let base = format!("{api}/repos/{}/{}/issues/{}", &c[1], &c[2], &c[4]);
    let get = |u: String| {
        let tok = tok.clone();
        async move {
            client()
                .get(u)
                .bearer_auth(tok)
                .header("accept", "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| unavailable("GitHub", e))?
                .json::<Value>()
                .await
                .map_err(|e| unavailable("GitHub", e))
        }
    };
    let issue = get(base.clone()).await?;
    if issue.get("message").is_some() && issue.get("title").is_none() {
        return Err(AppError::unavailable(format!(
            "GitHub error: {}",
            issue["message"].as_str().unwrap_or("?")
        )));
    }
    let notes = get(format!("{base}/comments?per_page=100")).await?;
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    let mut lines = vec![
        s(&issue["title"]),
        format!("상태: {}", s(&issue["state"])),
        s(&issue["body"]),
    ];
    for n in notes.as_array().into_iter().flatten() {
        lines.push(format!("{}: {}", s(&n["user"]["login"]), s(&n["body"])));
    }
    Ok(Fetched::Content(lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(
            kind_of("https://acme.slack.com/archives/C1/p1700000000123456"),
            "slack"
        );
        assert_eq!(
            kind_of("https://www.notion.so/x/Page-0123456789abcdef0123456789abcdef"),
            "notion"
        );
        assert_eq!(kind_of("https://linear.app/acme/issue/AD-1/x"), "linear");
        assert_eq!(kind_of("https://github.com/a/b/pull/3"), "github");
        assert_eq!(kind_of("https://example.com/a"), "web");
        assert_eq!(kind_of("https://evil.com/slack.com"), "web");
    }

    #[tokio::test]
    async fn skips_without_tokens() {
        let d = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_test(
            tting_os_config::Paths::at(d.path(), d.path()),
            tting_os_config::Config::default(),
            None,
            None,
            None,
        );
        for (k, u) in [
            ("slack", "https://a.slack.com/archives/C1"),
            (
                "notion",
                "https://notion.so/0123456789abcdef0123456789abcdef",
            ),
            ("linear", "https://linear.app/a/issue/AD-1"),
            ("github", "https://github.com/a/b/issues/1"),
        ] {
            assert!(
                matches!(fetch(&ctx, k, u).await.unwrap(), Fetched::Skip(_)),
                "{k}"
            );
        }
    }
}
