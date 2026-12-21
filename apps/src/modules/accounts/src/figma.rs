//! Figma 개인 토큰. 원격 MCP 와 OAuth 는 Figma 가 등록한 앱만 받아, 사용자가 만든 토큰으로 REST API 를 쓴다.
//! <https://developers.figma.com/docs/rest-api/personal-access-tokens/>

use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Exchange, Http};

use crate::oauth::TokenBundle;
use crate::providers::Method;
use crate::store::Identity;

pub const PROVIDER: &str = "figma";
pub const API: &str = "https://api.figma.com/v1";
/// 토큰을 만들 때 켜는 권한. Figma 화면의 차례이고, 안내 창과 문서도 이 차례로 적는다.
pub const SCOPES: [&str; 5] = [
    "current_user:read",
    "file_comments:read",
    "file_comments:write",
    "file_content:read",
    "file_metadata:read",
];
/// 고를 수 있는 가장 긴 기간. 실제 만료일은 API 로 알 수 없다.
const DAYS: i64 = 90;

pub fn auth_header(token: &str) -> (String, String) {
    ("X-Figma-Token".into(), token.into())
}

/// 답이 토큰을 거절한 것인가. 파일이 없거나 권한이 모자란 것과 가른다.
pub fn signed_out(r: &Exchange) -> bool {
    let err = r.json()["err"].as_str().unwrap_or_default().to_lowercase();
    r.status == 401 || (r.status == 403 && err.contains("token"))
}

/// 토큰을 만들 때 이 권한을 켜지 않았다.
pub fn lacks_scope(r: &Exchange) -> bool {
    r.status == 403 && r.body.to_lowercase().contains("scope")
}

pub fn scope_error() -> AppError {
    AppError::forbidden("the Figma token is missing a permission")
        .with_key("server.error.figma_scope", Default::default())
}

fn refused() -> AppError {
    AppError::forbidden("Figma refused the token")
        .with_key("server.error.figma_token", Default::default())
}

pub(crate) async fn identify(http: &dyn Http, token: &str) -> AppResult<Identity> {
    if !token.chars().all(|c| c.is_ascii_graphic()) {
        return Err(refused());
    }
    let r = http
        .exchange("GET", &format!("{API}/me"), &[auth_header(token)], None)
        .await?;
    if lacks_scope(&r) {
        return Err(scope_error());
    }
    if signed_out(&r) {
        return Err(refused());
    }
    let v = r.json();
    let text = |k: &str| {
        let s = v.get(k).and_then(Value::as_str)?.trim();
        (!s.is_empty()).then(|| s.to_string())
    };
    let Some(id) = text("id").filter(|_| r.ok()) else {
        return Err(AppError::unavailable(format!("Figma {}", r.status)));
    };
    let (handle, email) = (text("handle"), text("email"));
    Ok(Identity {
        label: [handle.as_deref(), email.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · "),
        id,
        email: email.map(|e| e.to_ascii_lowercase()),
        name: handle,
    })
}

/// `label` 에서 이름만. 댓글에서 나를 부른 `@이름` 이다.
pub fn handle(label: &str) -> &str {
    label.rsplit_once(" · ").map_or(label, |(h, _)| h)
}

pub(crate) fn bundle(token: &str) -> TokenBundle {
    let until = chrono::Utc::now() + chrono::Duration::days(DAYS);
    TokenBundle {
        access_token: token.into(),
        expires_at: Some(until.to_rfc3339()),
        scope: SCOPES.join(" "),
        method: Method::PersonalToken.as_str().into(),
        provider: PROVIDER.into(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tting_task_manager_mcp::fake::FakeHttp;

    use super::*;

    async fn ask(answer: Value) -> AppResult<Identity> {
        let http = FakeHttp::default().route("GET", "/v1/me", answer);
        identify(&http, "test-token").await
    }

    #[tokio::test]
    async fn the_token_says_who_it_belongs_to() {
        let id = ask(json!({"id": "77", "handle": "Ada · Lee", "email": "Ada@acme.test"}))
            .await
            .unwrap();
        assert_eq!(
            (id.id.as_str(), id.label.as_str()),
            ("77", "Ada · Lee · Ada@acme.test")
        );
        assert_eq!(handle(&id.label), "Ada · Lee");
        assert_eq!(handle("Ada"), "Ada");
        let refusal = |status: u16, err: &str| json!({"__status": status, "__body": {"status": status, "err": err}});
        for status in [401, 403] {
            let e = ask(refusal(status, "Invalid token")).await.unwrap_err();
            assert_eq!(e.key(), Some("server.error.figma_token"), "{status}");
        }
        let e = ask(refusal(403, "Invalid scope(s): file_comments:read"))
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("server.error.figma_scope"));
        assert_eq!(
            ask(refusal(500, "x")).await.unwrap_err().code(),
            "unavailable"
        );
        let http = FakeHttp::default();
        let e = identify(&http, "붙여 넣은 다른 글").await.unwrap_err();
        assert_eq!(e.key(), Some("server.error.figma_token"));
        assert!(
            http.calls.lock().unwrap().is_empty(),
            "토큰이 아니면 보내지 않는다"
        );
    }
}
