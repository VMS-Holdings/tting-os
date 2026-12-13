//! 외부 API 토큰 — 앱 서버의 단일 갱신자에게 받는다 (05 §4). 값은 로그 · 응답에 싣지 않는다.

use tting_os_base::AppResult;
use tting_os_runtime::Ctx;

/// `source`(`slack` · `linear`) 쪽 토큰. 출력 행에 계정이 있으면 그 계정, 없으면 그 소스의 첫 계정.
pub async fn token(ctx: &Ctx, source: &str, account: Option<&str>) -> AppResult<Option<String>> {
    let account = match account.filter(|a| !a.is_empty()) {
        Some(a) => a.to_string(),
        None => match ctx.account_for_source(source) {
            Some(a) => a,
            None => return Ok(None),
        },
    };
    match tting_os_accounts::access_token(ctx, &account, None).await {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.key() == Some(tting_os_accounts::client::NOT_CONNECTED) => Ok(None),
        Err(e) => Err(e),
    }
}
