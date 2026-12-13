//! OAuth 조각: 토큰 응답 · PKCE · 키 저장소에 두는 토큰 묶음.

use std::fmt;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tting_os_base::{AppError, AppResult};

/// 토큰 응답에서 꺼낸 값. Slack 사용자 토큰은 `authed_user` 아래에 온다.
#[derive(Clone, PartialEq)]
pub struct Grant {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// RFC3339
    pub expires_at: Option<String>,
    pub scope: Option<String>,
}

impl fmt::Debug for Grant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Grant")
            .field("expires_at", &self.expires_at)
            .field("scope", &self.scope)
            .finish_non_exhaustive()
    }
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
            refresh_token: s("refresh_token").filter(|t| !t.is_empty()),
            expires_at: src
                .get("expires_in")
                .and_then(Value::as_i64)
                .map(|e| (Utc::now() + Duration::seconds(e)).to_rfc3339()),
            scope: s("scope"),
        })
    }
}

/// 키 저장소 `accounts/<계정>/oauth` (05 §4). 값이 비밀이라 `Debug` 를 만들지 않는다.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TokenBundle {
    pub access_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    #[serde(alias = "token_url")]
    pub token_endpoint: String,
    pub client_id: String,
    pub resource: String,
    pub scope: String,
    pub method: String,
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revocation_endpoint: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub needs_reauth: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub write: bool,
}

impl TokenBundle {
    pub fn parse(raw: &str) -> Option<Self> {
        serde_json::from_str::<Self>(raw)
            .ok()
            .filter(|b| !b.access_token.is_empty())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn expires(&self) -> Option<DateTime<Utc>> {
        self.expires_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|t| t.with_timezone(&Utc))
    }

    /// 만료 `margin` 전이면 참. 만료 시각이 없으면 거짓.
    pub fn expiring_within(&self, margin: Duration) -> bool {
        self.expires().is_some_and(|t| t < Utc::now() + margin)
    }

    pub fn apply(&mut self, g: Grant) {
        self.access_token = g.access_token;
        if let Some(r) = g.refresh_token {
            self.refresh_token = Some(r);
        }
        self.expires_at = g.expires_at;
        if let Some(s) = g.scope {
            self.scope = s;
        }
        self.needs_reauth = false;
    }
}

/// RFC 8707 대상 비교용 정규 주소: 소문자 호스트 · 기본 포트 생략 · 끝 `/` 없음 · 쿼리 없음.
pub fn canonical_resource(url: &str) -> String {
    match url::Url::parse(url.trim()) {
        Ok(u) => {
            let host = u.host_str().unwrap_or_default().to_ascii_lowercase();
            let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
            format!(
                "{}://{host}{port}{}",
                u.scheme(),
                u.path().trim_end_matches('/')
            )
        }
        Err(_) => url.trim().trim_end_matches('/').to_string(),
    }
}

/// 저장된 `resource` 와 호출 대상이 같아야 토큰을 내준다 (05 §3-4).
pub fn check_resource(bundle: &TokenBundle, target: Option<&str>) -> AppResult<()> {
    let Some(target) = target.filter(|t| !t.is_empty()) else {
        return Ok(());
    };
    if bundle.resource.is_empty()
        || canonical_resource(&bundle.resource) == canonical_resource(target)
    {
        return Ok(());
    }
    Err(
        AppError::forbidden(format!("token is not issued for {target}")).keyed(
            "server.error.account_resource_mismatch",
            "url",
            target,
        ),
    )
}

/// URL 에 실어도 되는 무작위 값 (state · code_verifier). 256비트.
pub fn random_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("os random");
    base64(&b, URL, false)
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
        assert_eq!(random_token().len(), 43);
        assert_ne!(random_token(), random_token());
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
            &json!({"access_token": "a", "refresh_token": "r", "expires_in": 60, "scope": "read"}),
        )
        .unwrap();
        assert_eq!(g.access_token, "a");
        assert_eq!(g.refresh_token.as_deref(), Some("r"));
        assert_eq!(g.scope.as_deref(), Some("read"));
        assert!(g.expires_at.is_some());
        assert!(!format!("{g:?}").contains("\"a\""));
        let s = Grant::from_response(&json!({"ok": true, "authed_user": {"access_token": "u-1"}}))
            .unwrap();
        assert_eq!(s.access_token, "u-1");
        assert_eq!(
            Grant::from_response(&json!({"error": "invalid_code"})),
            None
        );
    }

    #[test]
    fn resources() {
        assert_eq!(
            canonical_resource("HTTPS://MCP.Example.com:443/mcp/"),
            "https://mcp.example.com/mcp"
        );
        let b = TokenBundle {
            access_token: "a".into(),
            resource: "https://mcp.example.com/mcp".into(),
            ..Default::default()
        };
        assert!(check_resource(&b, Some("https://mcp.example.com/mcp/")).is_ok());
        assert!(check_resource(&b, None).is_ok());
        let e = check_resource(&b, Some("https://other.example/mcp")).unwrap_err();
        assert_eq!(e.code(), "forbidden");
    }

    #[test]
    fn bundle_reads_old_token_url() {
        let b =
            TokenBundle::parse(r#"{"access_token":"a","token_url":"https://x/token"}"#).unwrap();
        assert_eq!(b.token_endpoint, "https://x/token");
        assert!(TokenBundle::parse("plain").is_none());
    }
}
