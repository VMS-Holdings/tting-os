//! `mcp__tting-task-manager__authorize`: 세션 도중 만료된 원본 권한을 다시 받는다.
//!
//! 도구가 성공하면 그 세션의 `Running.reconnect` 를 세우고, 턴이 끝나면 엔진이 프로세스를 내려
//! 새 `--mcp-config` 로 다시 띄운 뒤 `session-resume-after-authorize` 로 이어 간다.

use std::sync::Arc;

use async_trait::async_trait;
use serde::Serialize;
use tting_task_manager_accounts::flow::Outcome;
use tting_task_manager_accounts::names;
use tting_task_manager_base::AppResult;
use tting_task_manager_config::{AccountConfig, Config};
use tting_task_manager_runtime::Ctx;

/// 다시 인가할 수 있는 원본.
pub(crate) const SOURCES: [&str; 9] = [
    "slack",
    "github",
    "linear",
    "notion",
    "jira",
    "gcal",
    "gmail",
    "outlook_calendar",
    "outlook",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AuthOutcome {
    /// `authorized`(끝남) · `pending`(사용자가 `url` 을 열어 마쳐야 함)
    pub status: String,
    pub url: Option<String>,
    pub account: Option<String>,
    pub note: Option<String>,
}

/// 원본 인가 흐름 경계. 시험은 가짜를 끼운다.
#[async_trait]
pub trait Authorizer: Send + Sync {
    async fn authorize(
        &self,
        cfg: &Config,
        source: &str,
        account: Option<&str>,
    ) -> AppResult<AuthOutcome>;
}

/// 원본의 계정을 고른다: 연결 이름이 있으면 그 연결, 없으면 그 원본의 첫 계정.
fn pick_account(cfg: &Config, source: &str, account: Option<&str>) -> AppResult<String> {
    let usable = |_: &str, c: &AccountConfig| c.source == source;
    if let Some(name) = account {
        return names::pick(cfg, name, usable).map(|(n, _)| n.clone());
    }
    let first = cfg.accounts.iter().find(|(n, c)| usable(n, c));
    first
        .map(|(n, _)| n.clone())
        .ok_or_else(|| tting_task_manager_accounts::client::not_connected(source))
}

/// 계정 연결(`accounts`)의 인가 주소를 사용자에게 준다.
pub(crate) struct LocalAuthorizer(pub(crate) Arc<Ctx>);

#[async_trait]
impl Authorizer for LocalAuthorizer {
    async fn authorize(
        &self,
        cfg: &Config,
        source: &str,
        account: Option<&str>,
    ) -> AppResult<AuthOutcome> {
        let account = pick_account(cfg, source, account)?;
        let (url, note) = match tting_task_manager_accounts::reconnect(&self.0, &account).await? {
            Outcome::Browser { url, .. } => (url, None),
            Outcome::Device {
                user_code,
                verification_uri,
                ..
            } => (
                verification_uri,
                Some(format!("Enter the code {user_code}")),
            ),
            Outcome::Saved { .. } => {
                return Err(tting_task_manager_accounts::client::needs_reauth(&account));
            }
        };
        Ok(AuthOutcome {
            status: "pending".into(),
            url: Some(url),
            account: Some(names::of_account(cfg, &account)),
            note,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_by_connection_name() {
        let cfg = tting_task_manager_config::parse(
            "connections:\n  l1: {name: 회사, provider: linear}\n  l2: {name: 개인, provider: linear}\naccounts:\n  a_linear: {source: linear, connection: l1}\n  b_linear: {source: linear, connection: l2}\n",
        )
        .unwrap();
        assert_eq!(
            pick_account(&cfg, "linear", Some("개인")).unwrap(),
            "b_linear"
        );
        assert_eq!(pick_account(&cfg, "linear", None).unwrap(), "a_linear");
        assert!(pick_account(&cfg, "slack", Some("개인")).is_err());
        assert!(pick_account(&cfg, "slack", None).is_err());
    }
}
