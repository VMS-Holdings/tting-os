//! OAuth 토큰 읽기·갱신. 동시에 갱신하면 refresh token 이 무효가 되므로 갱신은 수집기만 한다.
//!
//! 비밀값 모양: 그냥 access token 문자열, 또는
//! `{"access_token","refresh_token","expires_at"(RFC3339),"client_id","client_secret"}` JSON.
//! MCP 계정 토큰은 `token_url`(그 MCP 서버의 OAuth) · `resource` 도 갖고, 갱신은 그 주소로 한다.

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tting_os_base::{AppError, AppResult};

use crate::env::{Body, CollectEnv};

/// 프로세스 안 갱신 직렬화.
static REFRESH_LOCK: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone, Copy)]
pub enum RefreshStyle {
    /// Linear: form + client_id/secret 본문.
    Form,
    /// Notion: JSON + Basic 인증.
    JsonBasic,
}

pub async fn access_token(
    env: &CollectEnv,
    account: &str,
    token_url: &str,
    style: RefreshStyle,
) -> AppResult<String> {
    let _g = REFRESH_LOCK.lock().await;
    let raw = env
        .secrets
        .get(account)
        .await
        .ok_or_else(|| AppError::unavailable(crate::missing_token_note(account)))?;
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return Ok(raw);
    };
    let Some(access) = v.get("access_token").and_then(Value::as_str) else {
        return Err(AppError::invalid("token JSON has no access_token"));
    };
    let expiring = v
        .get("expires_at")
        .and_then(Value::as_str)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .is_some_and(|t| t.with_timezone(&Utc) < Utc::now() + Duration::minutes(5));
    let Some(refresh) = v
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|_| expiring)
    else {
        return Ok(access.to_string());
    };
    let token_url = v
        .get("token_url")
        .and_then(Value::as_str)
        .unwrap_or(token_url);
    if token_url.is_empty() {
        return Ok(access.to_string());
    }
    let cid = v
        .get("client_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let secret = v
        .get("client_secret")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let resp = match style {
        RefreshStyle::Form => {
            let mut form = vec![
                ("grant_type".into(), "refresh_token".into()),
                ("refresh_token".into(), refresh.to_string()),
                ("client_id".into(), cid.to_string()),
            ];
            // 공개 클라이언트(PKCE · MCP 동적 등록)는 비밀 없이 갱신한다. 빈 값을 보내면 거부하는 곳이 있다.
            if !secret.is_empty() {
                form.push(("client_secret".into(), secret.to_string()));
            }
            if let Some(r) = v.get("resource").and_then(Value::as_str) {
                form.push(("resource".into(), r.to_string()));
            }
            env.http
                .request("POST", token_url, &[], Some(Body::Form(form)))
                .await?
        }
        RefreshStyle::JsonBasic => {
            let basic = basic_auth(cid, secret);
            env.http
                .request(
                    "POST",
                    token_url,
                    &[("Authorization".into(), format!("Basic {basic}"))],
                    Some(Body::Json(
                        json!({"grant_type": "refresh_token", "refresh_token": refresh}),
                    )),
                )
                .await?
        }
    };
    let grant = Grant::from_response(&resp)
        .ok_or_else(|| AppError::unavailable("token refresh response has no access_token"))?;
    let mut next = v.clone();
    next["access_token"] = json!(grant.access_token);
    if let Some(r) = grant.refresh_token {
        next["refresh_token"] = json!(r);
    }
    if let Some(at) = grant.expires_at {
        next["expires_at"] = json!(at);
    }
    env.secrets.set(account, &next.to_string()).await?;
    Ok(grant.access_token)
}

/// 토큰 응답에서 꺼낸 값. Slack 사용자 토큰은 `authed_user` 아래에 온다.
#[derive(Debug, Clone, PartialEq)]
pub struct Grant {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// RFC3339
    pub expires_at: Option<String>,
}

impl Grant {
    pub fn from_response(resp: &Value) -> Option<Self> {
        let src = match resp.get("access_token").and_then(Value::as_str) {
            Some(_) => resp,
            None => resp.get("authed_user")?,
        };
        let s = |k: &str| src.get(k).and_then(Value::as_str).map(str::to_string);
        Some(Self {
            access_token: s("access_token").filter(|t| !t.is_empty())?,
            refresh_token: s("refresh_token"),
            expires_at: src
                .get("expires_in")
                .and_then(Value::as_i64)
                .map(|e| (Utc::now() + Duration::seconds(e)).to_rfc3339()),
        })
    }
}

/// HTTP Basic 인증 값 (`user:password` base64).
pub fn basic_auth(user: &str, password: &str) -> String {
    base64(format!("{user}:{password}").as_bytes(), STD, true)
}

/// PKCE `code_challenge` (S256).
pub fn pkce_challenge(verifier: &str) -> String {
    base64(&Sha256::digest(verifier.as_bytes()), URL, false)
}

const STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64(b: &[u8], table: &[u8; 64], pad: bool) -> String {
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(table[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn b64() {
        assert_eq!(base64(b"id:sec", STD, true), "aWQ6c2Vj");
        assert_eq!(base64(b"ab", STD, true), "YWI=");
    }

    #[test]
    fn pkce_rfc7636_example() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn grant_top_level_and_slack_user() {
        let g = Grant::from_response(
            &json!({"access_token": "a", "refresh_token": "r", "expires_in": 60}),
        )
        .unwrap();
        assert_eq!(g.access_token, "a");
        assert_eq!(g.refresh_token.as_deref(), Some("r"));
        assert!(g.expires_at.is_some());
        let s =
            Grant::from_response(&json!({"ok": true, "authed_user": {"access_token": "xoxp-1"}}))
                .unwrap();
        assert_eq!(s.access_token, "xoxp-1");
        assert_eq!(s.expires_at, None);
        assert_eq!(
            Grant::from_response(&json!({"ok": false, "error": "invalid_code"})),
            None
        );
    }
}
