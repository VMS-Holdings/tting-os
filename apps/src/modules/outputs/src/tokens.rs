//! 외부 API 토큰 읽기 — OS 키 저장소의 계정 항목만 (02 §3 · 05 §1). 값은 로그 · 응답에 싣지 않는다.

use tting_os_runtime::Ctx;

/// `source`(`slack` · `linear`) 쪽 토큰. 출력 행에 계정이 있으면 그 계정, 없으면 그 소스의 첫 계정.
pub async fn token(ctx: &Ctx, source: &str, account: Option<&str>) -> Option<String> {
    let account = match account.filter(|a| !a.is_empty()) {
        Some(a) => a.to_string(),
        None => ctx.account_for_source(source)?,
    };
    ctx.account_token(&account).await
}
