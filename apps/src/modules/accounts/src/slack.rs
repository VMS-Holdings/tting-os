//! Slack 로그인. 사용자가 자기 워크스페이스에 만든 Slack 앱의 Client ID 로 연다. 시크릿은 받지 않는다(PKCE).
//! <https://docs.slack.dev/authentication/using-pkce>

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Http;

use crate::discover::AuthServer;
use crate::flow::parse_identity;
use crate::oauth::TokenBundle;
use crate::store::Identity;

pub const PROVIDER: &str = "slack";
const API: &str = "https://slack.com/api/";
const NEW_APP: &str = "https://api.slack.com/apps?new_app=1";
/// 포트와 경로를 비워 두면 Slack 은 그 호스트의 모든 포트 · 경로를 받는다.
/// <https://docs.slack.dev/ai/slack-mcp-server/connect-to-harnesses>
const REDIRECTS: [&str; 2] = ["http://127.0.0.1", "http://localhost"];

pub const READ: &[&str] = &[
    "search:read",
    "channels:read",
    "groups:read",
    "im:read",
    "mpim:read",
    "channels:history",
    "groups:history",
    "im:history",
    "mpim:history",
    "users:read",
    "users:read.email",
    "usergroups:read",
    "reactions:read",
    "files:read",
];
pub const WRITE: &[&str] = &["chat:write"];

/// 이름 · 권한 · 로그인 방식이 채워진 「앱 만들기」 화면의 주소.
/// <https://docs.slack.dev/app-manifests/configuring-apps-with-app-manifests>
pub fn new_app_url() -> String {
    let scopes = [READ, WRITE].concat();
    let manifest = json!({
        "display_information": {
            "name": "tting-task-manager",
            "description": "Read and send your Slack messages from tting-task-manager on your computer",
        },
        "oauth_config": {
            "redirect_urls": REDIRECTS,
            "scopes": {"user": scopes},
            "pkce_enabled": true,
        },
    });
    let mut u = url::Url::parse(NEW_APP).expect("new app url");
    u.query_pairs_mut()
        .append_pair("manifest_json", &manifest.to_string());
    u.to_string()
}

/// `1234567890.1234567890`. 잘못 복사한 App ID · 시크릿은 Slack 까지 가지 않고 여기서 알린다.
pub fn client_id(typed: &str) -> AppResult<String> {
    let id = typed.trim();
    let digits = |s: &str| s.len() >= 8 && s.chars().all(|c| c.is_ascii_digit());
    match id.split_once('.') {
        Some((a, b)) if digits(a) && digits(b) => Ok(id.to_string()),
        _ => Err(AppError::invalid("not a Slack client id")
            .with_key("server.error.slack_client_id", Default::default())),
    }
}

pub(crate) fn auth_server() -> AuthServer {
    AuthServer {
        issuer: "https://slack.com".into(),
        authorization_endpoint: "https://slack.com/oauth/v2/authorize".into(),
        token_endpoint: format!("{API}oauth.v2.access"),
        revocation_endpoint: Some(format!("{API}auth.revoke")),
        ..Default::default()
    }
}

async fn get(http: &dyn Http, method: &str, token: &str) -> AppResult<Value> {
    let auth = [("Authorization".to_string(), format!("Bearer {token}"))];
    let r = http
        .exchange("GET", &format!("{API}{method}"), &auth, None)
        .await?;
    let v = r.json();
    if v["ok"] == true {
        return Ok(v);
    }
    let code = v["error"].as_str().unwrap_or("no answer");
    Err(
        AppError::unavailable(format!("slack {method}: {code}")).keyed(
            "server.error.identity_unavailable",
            "provider",
            PROVIDER,
        ),
    )
}

pub(crate) async fn identify(http: &dyn Http, token: &str) -> AppResult<Identity> {
    let me = get(http, "auth.test", token).await?;
    let id = me["user_id"].as_str().unwrap_or_default();
    let user = get(http, &format!("users.info?user={id}"), token).await?;
    let v = json!({
        "user": {
            "id": id,
            "email": user.pointer("/user/profile/email"),
            "name": user.pointer("/user/real_name").or_else(|| me.get("user")),
        },
        "workspace": {"id": me["team_id"], "name": me["team"]},
    });
    parse_identity(&v).ok_or_else(|| {
        AppError::unavailable("slack: unreadable identity").keyed(
            "server.error.identity_unavailable",
            "provider",
            PROVIDER,
        )
    })
}

/// Slack 의 폐기는 RFC 7009 가 아니라 토큰으로 부르는 메서드다.
pub(crate) async fn revoke(http: &dyn Http, b: &TokenBundle) -> bool {
    get(http, "auth.revoke", &b.access_token).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_app_page_is_filled_in() {
        let u = url::Url::parse(&new_app_url()).unwrap();
        assert_eq!(u.host_str(), Some("api.slack.com"));
        let m = u
            .query_pairs()
            .find(|(k, _)| k == "manifest_json")
            .unwrap()
            .1
            .to_string();
        let m: Value = serde_json::from_str(&m).unwrap();
        assert_eq!(m["oauth_config"]["pkce_enabled"], true);
        let user = m["oauth_config"]["scopes"]["user"].as_array().unwrap();
        assert_eq!(user.len(), READ.len() + WRITE.len());
        assert!(m["oauth_config"]["scopes"].get("bot").is_none());
    }

    #[test]
    fn client_ids() {
        assert_eq!(
            client_id(" 1234567890123.9876543210987 ").unwrap(),
            "1234567890123.9876543210987"
        );
        for bad in [
            "",
            "A0000000000",
            "1234567890",
            "12.34",
            "0123456789abcdef0123456789abcdef",
        ] {
            assert!(client_id(bad).is_err(), "{bad}");
        }
    }
}
