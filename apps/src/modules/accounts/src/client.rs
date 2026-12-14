//! 토큰을 받아 가는 쪽 (memory-server 수집기 · CLI). 갱신은 앱 서버의 단일 갱신자만 한다.
//! 앱 서버가 꺼져 있으면 키 저장소를 읽기만 하고, 만료된 토큰은 내주지 않는다.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;
use tting_os_base::{AppError, AppResult};
use tting_os_secrets::SecretStore;
use tting_os_server_kit::AgentClient;

use crate::oauth::check_resource;
use crate::store;

/// 앱 서버 내부 RPC 경로. 데스크톱 `/agent/call` 과 따로 둔다 (렌더러가 토큰을 받지 못하게).
pub const INTERNAL_PATH: &str = "/internal/call";

pub const NOT_CONNECTED: &str = "server.error.account_not_connected";
pub const NEEDS_REAUTH: &str = "server.error.account_needs_reauth";
pub const TOKEN_EXPIRED: &str = "server.error.account_token_expired";
pub const REFRESH_FAILED: &str = "server.error.account_refresh_failed";
pub const RESOURCE_MISMATCH: &str = "server.error.account_resource_mismatch";

const TOKEN_TIMEOUT: Duration = Duration::from_secs(40);

/// 봉투에서 되살리는 계정 오류 키.
const ACCOUNT_KEYS: &[&str] = &[
    NOT_CONNECTED,
    NEEDS_REAUTH,
    TOKEN_EXPIRED,
    RESOURCE_MISMATCH,
    REFRESH_FAILED,
];

/// 수집기가 `skipped` 로 넘길 계정 오류인가. 갱신 실패는 다시 시도할 일이라 넣지 않는다.
pub fn is_account_key(key: &str) -> bool {
    key != REFRESH_FAILED && ACCOUNT_KEYS.contains(&key)
}

#[async_trait]
pub trait Tokens: Send + Sync {
    /// `resource` 를 주면 그 MCP 주소용으로 받은 토큰만 내준다.
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String>;
}

pub fn not_connected(account: &str) -> AppError {
    AppError::not_found(format!(
        "no token: OS keychain `accounts/{account}/oauth` or `accounts/{account}/token`"
    ))
    .keyed(NOT_CONNECTED, "account", account)
}

pub fn needs_reauth(account: &str) -> AppError {
    AppError::forbidden(format!("{account}: sign-in expired, reconnect the account")).keyed(
        NEEDS_REAUTH,
        "account",
        account,
    )
}

/// 키 저장소를 읽기만 한다. 만료됐거나 다시 인가해야 하면 실패.
pub async fn read_only(
    secrets: &dyn SecretStore,
    account: &str,
    resource: Option<&str>,
) -> AppResult<String> {
    if let Some(b) = store::load_bundle(secrets, account).await? {
        check_resource(&b, resource)?;
        if b.needs_reauth {
            return Err(needs_reauth(account));
        }
        if b.expiring_within(chrono::Duration::zero()) {
            return Err(AppError::unavailable(format!(
                "{account}: token expired and the app server is not running to renew it"
            ))
            .keyed(TOKEN_EXPIRED, "account", account));
        }
        return Ok(b.access_token);
    }
    match store::load_plain(secrets, account).await? {
        Some(t) => Ok(t.expose().to_string()),
        None => Err(not_connected(account)),
    }
}

/// 앱 서버 `accounts.access_token` 을 부르고, 닿지 않으면 [`read_only`].
pub struct AppServerTokens {
    secrets: Arc<dyn SecretStore>,
    app: AgentClient,
}

impl AppServerTokens {
    pub fn new(secrets: Arc<dyn SecretStore>, app_base: &str) -> Self {
        Self {
            secrets,
            app: AgentClient::new(app_base, TOKEN_TIMEOUT)
                .path(INTERNAL_PATH)
                .keys(ACCOUNT_KEYS),
        }
    }
}

#[async_trait]
impl Tokens for AppServerTokens {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        let body = json!({"method": "accounts.access_token", "args": {"account": account, "resource": resource}});
        let v = match self.app.post(None, &body).await {
            Ok(v) => v,
            Err(e) if e.is_connect() => {
                return read_only(self.secrets.as_ref(), account, resource).await;
            }
            Err(e) => return Err(AppError::unavailable(format!("app server: {e}"))),
        };
        tting_os_server_kit::open_envelope(v, ACCOUNT_KEYS)?["access_token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::internal("accounts.access_token: no access_token"))
    }
}

#[cfg(test)]
mod tests {
    use tting_os_secrets::{MemoryStore, SecretKey, SecretString};

    use super::*;

    async fn put(s: &MemoryStore, key: &str, v: &str) {
        s.set(&SecretKey::parse(key).unwrap(), SecretString::new(v))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn read_only_never_renews() {
        let s = MemoryStore::default();
        put(&s, "accounts/a_x/token", "plain-value").await;
        assert_eq!(read_only(&s, "a_x", None).await.unwrap(), "plain-value");
        put(
            &s,
            "accounts/a_y/oauth",
            r#"{"access_token":"old","refresh_token":"r","expires_at":"2020-01-01T00:00:00Z","token_endpoint":"http://127.0.0.1:9/token"}"#,
        )
        .await;
        let e = read_only(&s, "a_y", None).await.unwrap_err();
        assert_eq!(e.key(), Some(TOKEN_EXPIRED));
        let e = read_only(&s, "nobody", None).await.unwrap_err();
        assert_eq!(e.key(), Some(NOT_CONNECTED));
    }

    #[tokio::test]
    async fn app_server_down_falls_back_to_read_only() {
        let s = Arc::new(MemoryStore::default());
        put(
            &s,
            "accounts/a_z/oauth",
            r#"{"access_token":"live","expires_at":"2099-01-01T00:00:00Z","resource":"https://mcp.example.com/mcp"}"#,
        )
        .await;
        let t = AppServerTokens::new(s.clone(), "http://127.0.0.1:9");
        assert_eq!(t.access_token("a_z", None).await.unwrap(), "live");
        let e = t
            .access_token("a_z", Some("https://other.example/mcp"))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "forbidden");
    }

    #[test]
    fn account_keys() {
        assert!(is_account_key(NEEDS_REAUTH));
        assert!(!is_account_key(REFRESH_FAILED));
    }
}
