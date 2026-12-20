//! 원격 MCP 서버의 OAuth 서버 찾기(RFC 9728 · 8414) · 동적 등록(RFC 7591).

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Body, Http, initialize, mcp_headers};

use crate::providers::no_browser_login;

/// MCP 서버의 OAuth 서버.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AuthServer {
    pub issuer: String,
    /// 토큰을 쓸 곳 (RFC 8707 `resource`).
    pub resource: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    pub revocation_endpoint: Option<String>,
    pub cimd_supported: bool,
    /// 401 `scope=` 또는 `scopes_supported`.
    pub scopes: Vec<String>,
    /// 401 `scope=` 로 받은 것인가 (요청할 최소 스코프로 쓴다).
    pub challenge_scope: bool,
}

fn origin(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(u) => u.origin().ascii_serialization(),
        Err(_) => url.trim_end_matches('/').to_string(),
    }
}

/// `WWW-Authenticate: Bearer realm="OAuth", resource_metadata="…", scope="read write"` 의 값 하나.
pub fn auth_param<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=");
    let at = header.find(&key)? + key.len();
    let rest = &header[at..];
    match rest.strip_prefix('"') {
        Some(q) => q.split('"').next(),
        None => rest.split([',', ' ']).next(),
    }
}

/// RFC 8414: 경로가 있는 issuer 는 well-known 뒤에 경로를 붙인다.
fn well_known(issuer: &str, kind: &str) -> String {
    match reqwest::Url::parse(issuer) {
        Ok(u) if u.path().trim_matches('/').is_empty() => {
            format!("{}/.well-known/{kind}", u.origin().ascii_serialization())
        }
        Ok(u) => format!(
            "{}/.well-known/{kind}{}",
            u.origin().ascii_serialization(),
            u.path().trim_end_matches('/')
        ),
        Err(_) => format!("{}/.well-known/{kind}", issuer.trim_end_matches('/')),
    }
}

async fn get_json(http: &dyn Http, url: &str) -> Option<Value> {
    let r = http
        .exchange(
            "GET",
            url,
            &[("Accept".into(), "application/json".into())],
            None,
        )
        .await
        .ok()?;
    if !r.ok() {
        return None;
    }
    serde_json::from_str(&r.body).ok()
}

/// MCP 주소 → OAuth 서버. 401 의 `resource_metadata` 가 없으면 well-known 을 직접 본다.
pub async fn discover(http: &dyn Http, mcp_url: &str) -> AppResult<AuthServer> {
    let probe = http
        .exchange(
            "POST",
            mcp_url,
            &mcp_headers(None, None),
            Some(Body::Json(initialize(0))),
        )
        .await?;
    let challenge = probe.header("www-authenticate").unwrap_or_default();
    let mut prm = None;
    if let Some(u) = auth_param(challenge, "resource_metadata") {
        prm = get_json(http, u).await;
    }
    for base in [mcp_url.to_string(), origin(mcp_url)] {
        if prm.is_none() {
            prm = get_json(http, &well_known(&base, "oauth-protected-resource")).await;
        }
    }
    let prm = prm.unwrap_or(Value::Null);
    let issuer = prm
        .pointer("/authorization_servers/0")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| origin(mcp_url));
    let mut meta = None;
    for kind in ["oauth-authorization-server", "openid-configuration"] {
        meta = get_json(http, &well_known(&issuer, kind)).await;
        if meta.is_some() {
            break;
        }
    }
    let not_supported = || no_browser_login(mcp_url);
    let meta = meta.ok_or_else(not_supported)?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let list = |v: &Value, k: &str| -> Vec<String> {
        v.get(k)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let challenge_scopes: Vec<String> = auth_param(challenge, "scope")
        .map(|x| x.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    let challenge_scope = !challenge_scopes.is_empty();
    let scopes = if challenge_scope {
        challenge_scopes
    } else {
        list(&prm, "scopes_supported")
    };
    Ok(AuthServer {
        issuer: s(&meta, "issuer").unwrap_or(issuer),
        resource: s(&prm, "resource").unwrap_or_else(|| mcp_url.to_string()),
        authorization_endpoint: s(&meta, "authorization_endpoint").ok_or_else(not_supported)?,
        token_endpoint: s(&meta, "token_endpoint").ok_or_else(not_supported)?,
        registration_endpoint: s(&meta, "registration_endpoint"),
        revocation_endpoint: s(&meta, "revocation_endpoint"),
        cimd_supported: meta
            .get("client_id_metadata_document_supported")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        scopes,
        challenge_scope,
    })
}

/// 동적 등록 (RFC 7591). 공개 클라이언트로만 쓴다: 응답에 `client_secret` 이 오면 한 번 다시 등록해 보고,
/// 그래도 오면 그 `client_id` 를 쓰되 시크릿은 버린다.
pub async fn register(
    http: &dyn Http,
    mcp_url: &str,
    endpoint: &str,
    redirect_uri: &str,
) -> AppResult<String> {
    let (id, confidential) = register_once(http, mcp_url, endpoint, redirect_uri).await?;
    if !confidential {
        return Ok(id);
    }
    Ok(register_once(http, mcp_url, endpoint, redirect_uri)
        .await?
        .0)
}

/// `(client_id, 시크릿이 왔는가)`.
async fn register_once(
    http: &dyn Http,
    mcp_url: &str,
    endpoint: &str,
    redirect_uri: &str,
) -> AppResult<(String, bool)> {
    let r = http
        .exchange(
            "POST",
            endpoint,
            &[("Accept".into(), "application/json".into())],
            Some(Body::Json(json!({
                "client_name": "tting-task-manager",
                "redirect_uris": [redirect_uri],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none",
            }))),
        )
        .await?;
    let v = r.json();
    let Some(id) = v
        .get("client_id")
        .and_then(Value::as_str)
        .filter(|_| r.ok())
    else {
        // 등록 주소만 알리고 받아 주지 않는 서버가 있다(Figma).
        if (400..500).contains(&r.status) {
            return Err(no_browser_login(mcp_url));
        }
        return Err(AppError::unavailable(format!(
            "client registration failed {}: {}",
            r.status,
            tting_task_manager_scrub::scrubbed_line(&r.body, 200)
        )));
    };
    let confidential = v
        .get("client_secret")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    Ok((id.to_string(), confidential))
}

#[cfg(test)]
mod tests {
    use tting_task_manager_mcp::fake::FakeHttp;

    use super::*;

    #[test]
    fn challenge_params() {
        let h = r#"Bearer realm="OAuth", resource_metadata="https://mcp.linear.app/.well-known/oauth-protected-resource/mcp", scope="read write""#;
        assert_eq!(
            auth_param(h, "resource_metadata"),
            Some("https://mcp.linear.app/.well-known/oauth-protected-resource/mcp")
        );
        assert_eq!(auth_param(h, "scope"), Some("read write"));
        assert_eq!(
            auth_param("Bearer error=invalid_token", "error"),
            Some("invalid_token")
        );
        assert_eq!(auth_param(h, "nope"), None);
    }

    #[test]
    fn well_known_paths() {
        assert_eq!(
            well_known("https://mcp.linear.app", "oauth-authorization-server"),
            "https://mcp.linear.app/.well-known/oauth-authorization-server"
        );
        assert_eq!(
            well_known("https://auth.example.com/tenant1/", "openid-configuration"),
            "https://auth.example.com/.well-known/openid-configuration/tenant1"
        );
    }

    #[tokio::test]
    async fn discover_and_register() {
        let http = FakeHttp::default()
            .route(
                "POST",
                "https://mcp.example.com/mcp",
                json!({"__status": 401, "__headers": {"WWW-Authenticate": "Bearer resource_metadata=\"https://mcp.example.com/.well-known/oauth-protected-resource/mcp\", scope=\"read\""}}),
            )
            .route(
                "GET",
                "oauth-protected-resource/mcp",
                json!({"resource": "https://mcp.example.com/mcp", "authorization_servers": ["https://mcp.example.com"]}),
            )
            .route(
                "GET",
                "/.well-known/oauth-authorization-server",
                json!({"authorization_endpoint": "https://mcp.example.com/authorize", "token_endpoint": "https://mcp.example.com/token", "registration_endpoint": "https://mcp.example.com/register"}),
            )
            .route(
                "POST",
                "/register",
                json!({"__status": 201, "__body": {"client_id": "dyn-1", "client_secret": ""}}),
            );
        let a = discover(&http, "https://mcp.example.com/mcp")
            .await
            .unwrap();
        assert_eq!(a.resource, "https://mcp.example.com/mcp");
        assert_eq!(a.token_endpoint, "https://mcp.example.com/token");
        assert_eq!(a.scopes, vec!["read"]);
        let c = register(
            &http,
            "https://mcp.example.com/mcp",
            a.registration_endpoint.as_deref().unwrap(),
            "http://127.0.0.1:7990/oauth/callback",
        )
        .await
        .unwrap();
        assert_eq!(c, "dyn-1");
        let calls = http.calls.lock().unwrap().clone();
        assert!(
            calls.iter().any(|c| c.contains("/register")
                && c.contains("\"token_endpoint_auth_method\":\"none\""))
        );
    }
}
