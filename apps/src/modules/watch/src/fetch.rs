//! 감시 대상 읽기 (읽기만). 토큰이 없으면 건너뛴다.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_collect::env::LiveHttp;
pub use tting_task_manager_collect::read::Read;
use tting_task_manager_collect::read::read;
use tting_task_manager_runtime::Ctx;

use crate::normalize::html_text;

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
    } else if ["notion.so", "notion.site", "notion.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
    {
        "notion"
    } else if host.ends_with("linear.app") {
        "linear"
    } else if host == "github.com" || host.ends_with(".github.com") {
        "github"
    } else if host.ends_with(".atlassian.net") && url.contains("/browse/") {
        "jira"
    } else {
        "web"
    }
}

static WEB: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_task_manager_server_kit::http_client(Duration::from_secs(20)));
static HTTP: LazyLock<LiveHttp> = LazyLock::new(LiveHttp::default);

/// MCP 읽기는 요청 여러 번(세션 열기 · 도구 목록 · 댓글)이라 요청마다 걸린 시간 제한만으로는 길어진다.
const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// 감시 대상 원문. web 이 아니면 수집기와 같은 계정 · 토큰 · MCP 경로로 읽는다. Jira 는 닿는 Atlassian 연결이
/// 없으면 웹으로 읽는다.
pub async fn fetch(ctx: &Arc<Ctx>, kind: &str, url: &str) -> AppResult<Read> {
    let tokens = tting_task_manager_accounts::CtxTokens(ctx.clone());
    let config = ctx.config();
    let job = async {
        if kind == "web" {
            return web(url).await;
        }
        match read(&*HTTP, &tokens, &config, kind, url).await? {
            Read::Skip(_) if kind == "jira" => Ok(match web(url).await? {
                Read::Content(html) => Read::Content(html_text(&html)),
                r => r,
            }),
            r => Ok(r),
        }
    };
    tokio::time::timeout(READ_TIMEOUT, job)
        .await
        .unwrap_or_else(|_| {
            Err(AppError::unavailable(format!(
                "{kind} read timed out ({}s)",
                READ_TIMEOUT.as_secs()
            )))
        })
}

async fn web(url: &str) -> AppResult<Read> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Ok(Read::Skip("not an http(s) link".into()));
    }
    let r = WEB
        .get(url)
        .send()
        .await
        .map_err(|e| unavailable("web", e))?;
    if !r.status().is_success() {
        return Err(AppError::unavailable(format!("web HTTP {}", r.status())));
    }
    let text = r.text().await.map_err(|e| unavailable("web", e))?;
    Ok(Read::Content(text))
}

fn unavailable(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(tting_task_manager_scrub::scrubbed_line(
        &format!("{what}: {e}"),
        300,
    ))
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
        assert_eq!(
            kind_of("https://app.notion.com/p/0123456789abcdef0123456789abcdef"),
            "notion"
        );
        assert_eq!(kind_of("https://notnotion.so/a"), "web");
        assert_eq!(kind_of("https://linear.app/acme/issue/AD-1/x"), "linear");
        assert_eq!(kind_of("https://github.com/a/b/pull/3"), "github");
        assert_eq!(kind_of("https://acme.atlassian.net/browse/OPS-7"), "jira");
        assert_eq!(kind_of("https://acme.atlassian.net/wiki/x"), "web");
        assert_eq!(kind_of("https://example.com/a"), "web");
        assert_eq!(kind_of("https://evil.com/slack.com"), "web");
    }

    #[tokio::test]
    async fn skips_without_tokens() {
        let t = tting_task_manager_testkit::TestCtx::new("{}");
        let ctx = t.ctx.clone();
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
                matches!(fetch(&ctx, k, u).await.unwrap(), Read::Skip(_)),
                "{k}"
            );
        }
        assert_eq!(
            fetch(&ctx, "jira", "ftp://acme.atlassian.net/browse/OPS-7")
                .await
                .unwrap(),
            Read::Skip("not an http(s) link".into()),
            "연결이 없으면 웹으로 읽는다"
        );
    }
}
