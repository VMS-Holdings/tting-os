//! Slack Web API 호출. 만료된 토큰은 한 번 갱신하고, 한도(429)는 Slack 이 말한 만큼 한 번 기다린다.

use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_accounts::client::{self, Tokens};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Http;

/// 설정 `accounts.<계정>.source`
pub const SOURCE: &str = "slack";
const API: &str = "https://slack.com/api/";
/// 이보다 오래 기다리라고 하면 기다리지 않고 알린다.
const WAIT_MAX: Duration = Duration::from_secs(20);

pub struct Api<'a> {
    pub http: &'a dyn Http,
    pub tokens: &'a dyn Tokens,
    pub account: &'a str,
}

/// 로그인을 새로 해야 풀리는 오류. <https://docs.slack.dev/reference/methods/auth.test>
fn signed_out(code: &str) -> bool {
    matches!(
        code,
        "invalid_auth" | "not_authed" | "token_revoked" | "token_expired" | "account_inactive"
    )
}

fn failed(method: &str, code: &str) -> AppError {
    let text = format!("slack {method}: {code}");
    match code {
        "missing_scope" | "not_allowed_token_type" | "access_denied" => {
            AppError::forbidden(text).with_key("server.error.slack_scope", Default::default())
        }
        "channel_not_found" | "not_in_channel" | "thread_not_found" | "message_not_found"
        | "user_not_found" | "users_not_found" => AppError::not_found(text),
        _ => AppError::unavailable(text),
    }
}

impl Api<'_> {
    pub async fn call(&self, method: &str, params: &[(&str, String)]) -> AppResult<Value> {
        let mut token = self.tokens.access_token(self.account, None).await?;
        let (mut renewed, mut waited) = (false, false);
        loop {
            let r = self.get(method, params, &token).await?;
            if r.status == 429 {
                let secs = r.header("retry-after").and_then(|s| s.parse().ok());
                let wait = Duration::from_secs(secs.unwrap_or(1));
                if waited || wait > WAIT_MAX {
                    return Err(AppError::unavailable(format!(
                        "slack {method}: rate limited, retry in {}s",
                        wait.as_secs()
                    ))
                    .with_key(
                        "server.error.slack_busy",
                        [("seconds".to_string(), json!(wait.as_secs()))]
                            .into_iter()
                            .collect(),
                    ));
                }
                waited = true;
                tokio::time::sleep(wait).await;
                continue;
            }
            let v = r.json();
            if v["ok"] == true {
                return Ok(v);
            }
            let code = v["error"].as_str().unwrap_or("no answer").to_string();
            if !signed_out(&code) {
                return Err(failed(method, &code));
            }
            if renewed {
                self.tokens.expire(self.account, &token).await?;
                return Err(client::needs_reauth(self.account));
            }
            renewed = true;
            token = self.tokens.renew(self.account, &token).await?;
        }
    }

    async fn get(
        &self,
        method: &str,
        params: &[(&str, String)],
        token: &str,
    ) -> AppResult<tting_task_manager_mcp::Exchange> {
        let url = url::Url::parse_with_params(&format!("{API}{method}"), params)
            .map_err(AppError::internal)?;
        let auth = [("Authorization".to_string(), format!("Bearer {token}"))];
        self.http.exchange("GET", url.as_str(), &auth, None).await
    }
}
