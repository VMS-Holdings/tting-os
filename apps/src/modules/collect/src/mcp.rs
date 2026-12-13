//! 계정의 원격 MCP 세션. 토큰은 앱 서버의 단일 갱신자에게 받는다 (05 §4).

use tting_os_base::{AppError, AppResult};

use crate::env::{Account, CollectEnv};
pub use tting_os_accounts::mcp::{PROTOCOL, Session, parse_message, tool_value};

pub async fn connect<'a>(env: &'a CollectEnv, acc: &Account) -> AppResult<Session<'a>> {
    let url = acc
        .extra_str("mcp_url")
        .ok_or_else(|| AppError::invalid(format!("{}: no mcp_url", acc.name)))?;
    let token = env.tokens.access_token(&acc.name, Some(&url)).await?;
    Session::open(env.http.as_ref(), &url, &token).await
}
