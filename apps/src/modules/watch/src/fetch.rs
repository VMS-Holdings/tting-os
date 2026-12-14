//! 감시 대상 읽기 (읽기만). 토큰이 없으면 건너뛴다.

use std::sync::LazyLock;
use std::time::Duration;

use tting_os_base::{AppError, AppResult};
use tting_os_collect::env::{LiveHttp, Tokens};
pub use tting_os_collect::read::Read;
use tting_os_collect::read::read;
use tting_os_runtime::Ctx;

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

static WEB: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_os_server_kit::http_client(Duration::from_secs(20)));
static HTTP: LazyLock<LiveHttp> = LazyLock::new(LiveHttp::default);

/// 앱 서버 안에서 accounts 단일 갱신자에게 바로 토큰을 받는다.
struct CtxTokens<'a>(&'a Ctx);

#[async_trait::async_trait]
impl Tokens for CtxTokens<'_> {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        tting_os_accounts::access_token(self.0, account, resource).await
    }
}

/// 감시 대상 원문. web 이 아니면 수집기와 같은 계정 · 토큰 · MCP 경로로 읽는다.
pub async fn fetch(ctx: &Ctx, kind: &str, url: &str) -> AppResult<Read> {
    if kind == "web" {
        return web(url).await;
    }
    read(&*HTTP, &CtxTokens(ctx), &ctx.config(), kind, url).await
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
    AppError::unavailable(tting_os_scrub::scrubbed_line(&format!("{what}: {e}"), 300))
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
        let t = tting_os_testkit::TestCtx::new("{}", tting_os_testkit::Pools::default());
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
    }
}
