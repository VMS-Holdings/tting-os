//! 계정의 원격 MCP 세션. 토큰은 앱 서버의 단일 갱신자에게 받는다.

use tting_os_base::{AppError, AppResult};

use crate::env::{Account, Http, Tokens};
pub use tting_os_accounts::mcp::Session;

pub async fn connect<'a>(
    http: &'a dyn Http,
    tokens: &dyn Tokens,
    acc: &Account,
) -> AppResult<Session<'a>> {
    let url = acc
        .extra_str("mcp_url")
        .ok_or_else(|| AppError::invalid(format!("{}: no mcp_url", acc.name)))?;
    let token = tokens.access_token(&acc.name, Some(&url)).await?;
    Session::open(http, &url, &token).await
}
