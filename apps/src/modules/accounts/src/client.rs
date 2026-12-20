//! 토큰을 받아 가는 쪽 (CLI). 갱신은 앱 서버의 단일 갱신자만 한다.
//! 키 저장소는 앱 서버만 연다. 앱 서버가 꺼져 있을 때 CLI 만 키 저장소를 읽기만 하고, 만료된 토큰은 내주지 않는다.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Config;
use tting_task_manager_secrets::{SecretStore, SecretString};
use tting_task_manager_server_kit::{AgentClient, INTERNAL_PATH};

use crate::oauth::check_resource;
use crate::store::{self, Owner};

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
    /// 서버가 받지 않은(401) `refused` 대신 갱신한 토큰. 갱신하지 못하는 쪽은 다시 로그인해야 한다고 답한다.
    async fn renew(&self, account: &str, _refused: &str) -> AppResult<String> {
        Err(needs_reauth(account))
    }
    async fn expire(&self, _account: &str, _refused: &str) -> AppResult<()> {
        Ok(())
    }
    /// 아이디 · 비밀번호로 붙은 계정의 비밀번호, 주소로 구독한 계정의 주소.
    async fn secret(&self, account: &str) -> AppResult<SecretString> {
        Err(not_connected(account))
    }
}

pub fn not_connected(account: &str) -> AppError {
    AppError::not_found(format!("{account}: not connected")).keyed(
        NOT_CONNECTED,
        "account",
        account,
    )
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
    owner: &Owner,
    resource: Option<&str>,
) -> AppResult<String> {
    let account = owner.label.as_str();
    if let Some(b) = store::load_bundle(secrets, owner).await? {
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
    match store::load_token(secrets, owner).await? {
        Some(t) => Ok(t.expose().to_string()),
        None => Err(not_connected(account)),
    }
}

/// 앱 서버 `accounts.access_token` 을 부른다. `fallback` 을 준 쪽(CLI)만 앱 서버가 꺼져 있을 때 [`read_only`].
pub struct AppServerTokens {
    fallback: Option<(Arc<dyn SecretStore>, Config)>,
    app: AgentClient,
}

impl AppServerTokens {
    pub fn new(app_base: &str) -> Self {
        Self {
            fallback: None,
            app: AgentClient::new(app_base, TOKEN_TIMEOUT)
                .path(INTERNAL_PATH)
                .keys(ACCOUNT_KEYS),
        }
    }

    pub fn fallback(mut self, secrets: Arc<dyn SecretStore>, cfg: Config) -> Self {
        self.fallback = Some((secrets, cfg));
        self
    }
}

#[async_trait]
impl Tokens for AppServerTokens {
    async fn access_token(&self, account: &str, resource: Option<&str>) -> AppResult<String> {
        let args = json!({"account": account, "resource": resource});
        let Some(v) = self.app.call_if_up("accounts.access_token", args).await? else {
            return match &self.fallback {
                Some((s, cfg)) => read_only(s.as_ref(), &Owner::of(cfg, account), resource).await,
                None => Err(AppError::unavailable(
                    "app server is not running to hand out account tokens",
                )),
            };
        };
        v["access_token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| AppError::internal("accounts.access_token: no access_token"))
    }

    async fn secret(&self, account: &str) -> AppResult<SecretString> {
        let args = json!({"account": account});
        let Some(v) = self.app.call_if_up("accounts.secret", args).await? else {
            return match &self.fallback {
                Some((s, cfg)) => store::load_secret(s.as_ref(), &Owner::of(cfg, account))
                    .await?
                    .ok_or_else(|| not_connected(account)),
                None => Err(AppError::unavailable(
                    "app server is not running to hand out account secrets",
                )),
            };
        };
        v["secret"]
            .as_str()
            .map(SecretString::new)
            .ok_or_else(|| AppError::internal("accounts.secret: no secret"))
    }
}

#[cfg(test)]
mod tests {
    use tting_task_manager_secrets::{MemoryStore, SecretKey, SecretString};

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
        assert_eq!(
            read_only(&s, &Owner::account("a_x"), None).await.unwrap(),
            "plain-value"
        );
        put(
            &s,
            "accounts/a_y/oauth",
            r#"{"access_token":"old","refresh_token":"r","expires_at":"2020-01-01T00:00:00Z","token_endpoint":"http://127.0.0.1:9/token"}"#,
        )
        .await;
        let e = read_only(&s, &Owner::account("a_y"), None)
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some(TOKEN_EXPIRED));
        let e = read_only(&s, &Owner::account("nobody"), None)
            .await
            .unwrap_err();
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
        let t = AppServerTokens::new("http://127.0.0.1:9").fallback(s.clone(), Config::default());
        assert_eq!(t.access_token("a_z", None).await.unwrap(), "live");
        let e = t
            .access_token("a_z", Some("https://other.example/mcp"))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "forbidden");
        let e = AppServerTokens::new("http://127.0.0.1:9")
            .access_token("a_z", None)
            .await
            .unwrap_err();
        assert_eq!(
            e.code(),
            "unavailable",
            "fallback 없으면 키 저장소를 열지 않는다"
        );
    }

    #[test]
    fn account_keys() {
        assert!(is_account_key(NEEDS_REAUTH));
        assert!(!is_account_key(REFRESH_FAILED));
    }
}
