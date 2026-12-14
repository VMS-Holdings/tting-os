//! `mcp__tting-os__authorize`: 세션 도중 만료된 원본 권한을 다시 받는다.
//!
//! 도구가 성공하면 그 세션의 `Running.reconnect` 를 세우고, 턴이 끝나면 엔진이 프로세스를 내려
//! 새 `--mcp-config` 로 다시 띄운 뒤 `session-resume-after-authorize` 로 이어 간다.

use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Config;

/// 다시 인가할 수 있는 원본.
pub(crate) const SOURCES: [&str; 6] = ["slack", "github", "linear", "notion", "calendar", "mail"];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AuthOutcome {
    /// `authorized`(끝남) · `pending`(사용자가 `url` 을 열어 마쳐야 함)
    pub status: String,
    pub url: Option<String>,
    pub account: Option<String>,
    pub note: Option<String>,
}

/// 원본 인가 흐름 경계. 실제는 로컬 OAuth 도우미, 시험은 가짜.
#[async_trait]
pub trait Authorizer: Send + Sync {
    async fn authorize(
        &self,
        cfg: &Config,
        source: &str,
        account: Option<&str>,
    ) -> AppResult<AuthOutcome>;
}

/// 설정에서 원본의 계정을 고른다 (이름이 주어지면 그것, 아니면 그 원본의 첫 계정).
fn pick_account(cfg: &Config, source: &str, account: Option<&str>) -> AppResult<Option<String>> {
    if let Some(a) = account {
        return match cfg.accounts.get(a) {
            Some(c) if c.source == source || source.is_empty() => Ok(Some(a.to_string())),
            Some(c) => Err(AppError::invalid(format!(
                "account {a} belongs to source {}",
                c.source
            ))),
            None => Err(AppError::not_found(format!("account {a}"))),
        };
    }
    Ok(cfg
        .accounts
        .iter()
        .find(|(_, c)| c.source == source)
        .map(|(n, _)| n.clone()))
}

/// 로컬 도우미 흐름: `tting-os-auth <source> [account]` 가 PATH 에 있으면 그것을 부르고
/// (JSON `{status, url?}` 을 낸다), 없으면 계정 설정의 `authorize_url` 을 돌려준다.
pub(crate) struct LocalAuthorizer;

#[async_trait]
impl Authorizer for LocalAuthorizer {
    async fn authorize(
        &self,
        cfg: &Config,
        source: &str,
        account: Option<&str>,
    ) -> AppResult<AuthOutcome> {
        let acc = pick_account(cfg, source, account)?;
        let helper = tting_os_model::resolve_cli_bin("tting-os-auth");
        if helper.is_absolute() {
            let mut cmd = tokio::process::Command::new(helper);
            cmd.arg(source);
            if let Some(a) = &acc {
                cmd.arg(a);
            }
            tting_os_platform::prepare_tokio_command(&mut cmd);
            cmd.env(
                "PATH",
                tting_os_model::with_user_path(std::env::var("PATH").ok().as_deref()),
            )
            .kill_on_drop(true);
            let out = tokio::time::timeout(Duration::from_secs(300), cmd.output())
                .await
                .map_err(|_| AppError::unavailable("authorization helper timed out"))?
                .map_err(|e| {
                    AppError::unavailable(format!("authorization helper failed to start: {e}"))
                })?;
            let text = String::from_utf8_lossy(&out.stdout);
            let v: Value = text
                .lines()
                .rev()
                .find_map(|l| serde_json::from_str(l.trim()).ok())
                .unwrap_or(json!({}));
            if !out.status.success() {
                return Err(AppError::unavailable(format!(
                    "authorization failed: {}",
                    tting_os_scrub::scrubbed_line(&String::from_utf8_lossy(&out.stderr), 300)
                )));
            }
            return Ok(AuthOutcome {
                status: v
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("authorized")
                    .to_string(),
                url: v.get("url").and_then(Value::as_str).map(String::from),
                account: acc,
                note: None,
            });
        }
        let url = acc
            .as_ref()
            .and_then(|a| cfg.accounts.get(a))
            .and_then(|c| c.extra.get("authorize_url"))
            .and_then(|v| v.as_str())
            .map(String::from);
        match url {
            Some(u) => Ok(AuthOutcome {
                status: "pending".into(),
                url: Some(u),
                account: acc,
                note: Some("Open this URL in a browser to finish authorization".into()),
            }),
            None => Err(AppError::unavailable(format!(
                "{source}: no authorization helper (tting-os-auth) and no authorize_url"
            ))),
        }
    }
}
