//! 원격 MCP 서버(streamable HTTP)에 붙는다: OAuth 서버 찾기(RFC 9728 · 8414) · 동적 등록(RFC 7591) ·
//! 도구 부르기. 토큰은 계정 연결(accounts)이 그 서버의 OAuth 로 받아 키체인에 둔 것이고, 갱신은 수집기만 한다.

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};

use crate::env::{Account, Body, CollectEnv, Exchange, Http};
use crate::oauth::{RefreshStyle, access_token};

pub const PROTOCOL: &str = "2025-06-18";

/// MCP 서버의 OAuth 서버.
#[derive(Debug, Clone, PartialEq)]
pub struct AuthServer {
    /// 토큰을 쓸 곳 (RFC 8707 `resource`).
    pub resource: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    /// 서버가 알려 준 scope.
    pub scopes: Vec<String>,
}

/// 동적 등록으로 받은 클라이언트.
#[derive(Debug, Clone, PartialEq)]
pub struct Client {
    pub client_id: String,
    pub client_secret: Option<String>,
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

fn mcp_headers(token: Option<&str>, session: Option<&str>) -> Vec<(String, String)> {
    let mut h = vec![
        (
            "Accept".to_string(),
            "application/json, text/event-stream".to_string(),
        ),
        ("MCP-Protocol-Version".to_string(), PROTOCOL.to_string()),
    ];
    if let Some(t) = token {
        h.push(("Authorization".into(), format!("Bearer {t}")));
    }
    if let Some(s) = session {
        h.push(("Mcp-Session-Id".into(), s.to_string()));
    }
    h
}

fn initialize(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": {"name": "tting-os", "version": env!("CARGO_PKG_VERSION")},
        },
    })
}

/// MCP 주소 → OAuth 서버. 토큰 없이 부르면 401 과 `resource_metadata` 를 주고,
/// 없으면 `/.well-known/oauth-protected-resource` 를 본다.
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
    if prm.is_none() {
        prm = get_json(http, &well_known(mcp_url, "oauth-protected-resource")).await;
    }
    if prm.is_none() {
        prm = get_json(
            http,
            &well_known(&origin(mcp_url), "oauth-protected-resource"),
        )
        .await;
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
    let meta = meta.ok_or_else(|| {
        AppError::unavailable(format!(
            "{mcp_url}: this MCP server does not support OAuth login"
        ))
    })?;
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
    let mut scopes = auth_param(challenge, "scope")
        .map(|x| x.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    if Vec::is_empty(&scopes) {
        scopes = list(&prm, "scopes_supported");
    }
    Ok(AuthServer {
        resource: s(&prm, "resource").unwrap_or_else(|| mcp_url.to_string()),
        authorization_endpoint: s(&meta, "authorization_endpoint")
            .ok_or_else(|| AppError::unavailable("OAuth server has no authorization_endpoint"))?,
        token_endpoint: s(&meta, "token_endpoint")
            .ok_or_else(|| AppError::unavailable("OAuth server has no token_endpoint"))?,
        registration_endpoint: s(&meta, "registration_endpoint"),
        scopes,
    })
}

/// 동적 등록 (RFC 7591). 공개 클라이언트(비밀 없음)로 등록한다.
pub async fn register(http: &dyn Http, endpoint: &str, redirect_uri: &str) -> AppResult<Client> {
    let r = http
        .exchange(
            "POST",
            endpoint,
            &[("Accept".into(), "application/json".into())],
            Some(Body::Json(json!({
                "client_name": "tting-os",
                "redirect_uris": [redirect_uri],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none",
            }))),
        )
        .await?;
    let v: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    match v.get("client_id").and_then(Value::as_str) {
        Some(id) if r.ok() => Ok(Client {
            client_id: id.to_string(),
            client_secret: v
                .get("client_secret")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        }),
        _ => Err(AppError::unavailable(format!(
            "client registration failed {}: {}",
            r.status,
            tting_os_scrub::scrubbed_line(&r.body, 200)
        ))),
    }
}

/// JSON 본문 또는 SSE(`data:` 줄) 에서 JSON-RPC 응답 하나.
pub fn parse_message(body: &str) -> AppResult<Value> {
    let t = body.trim();
    if t.starts_with('{') {
        return serde_json::from_str(t)
            .map_err(|e| AppError::internal(format!("MCP response: {e}")));
    }
    let mut out = None;
    for line in t.lines() {
        let Some(d) = line.strip_prefix("data:") else {
            continue;
        };
        if let Ok(v) = serde_json::from_str::<Value>(d.trim())
            && (v.get("result").is_some() || v.get("error").is_some())
        {
            out = Some(v);
        }
    }
    out.ok_or_else(|| AppError::internal("empty MCP response"))
}

/// 도구 결과 → 값. `structuredContent` 가 있으면 그것, 아니면 글 내용(JSON 이면 풀어서).
pub fn tool_value(result: &Value) -> Value {
    if let Some(s) = result.get("structuredContent").filter(|v| !v.is_null()) {
        return s.clone();
    }
    let text: String = result
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

/// MCP 세션 하나.
pub struct Session<'a> {
    http: &'a dyn Http,
    url: String,
    token: String,
    session: Option<String>,
    next: u64,
}

impl<'a> Session<'a> {
    /// `initialize` → `notifications/initialized`.
    pub async fn open(http: &'a dyn Http, url: &str, token: &str) -> AppResult<Self> {
        let mut s = Self {
            http,
            url: url.to_string(),
            token: token.to_string(),
            session: None,
            next: 1,
        };
        let init = s.post(initialize(0)).await?;
        if let Some(e) = init.as_ref().and_then(|v| v.get("error")) {
            return Err(AppError::unavailable(format!("MCP initialize: {e}")));
        }
        s.post(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await?;
        Ok(s)
    }

    async fn post(&mut self, body: Value) -> AppResult<Option<Value>> {
        let r: Exchange = self
            .http
            .exchange(
                "POST",
                &self.url,
                &mcp_headers(Some(&self.token), self.session.as_deref()),
                Some(Body::Json(body)),
            )
            .await?;
        if r.status == 401 || r.status == 403 {
            return Err(AppError::forbidden(format!(
                "MCP login expired ({}): reconnect the account",
                r.status
            )));
        }
        if !r.ok() {
            return Err(AppError::unavailable(format!(
                "MCP {}: {}",
                r.status,
                tting_os_scrub::scrubbed_line(&r.body, 200)
            )));
        }
        if let Some(id) = r.header("mcp-session-id") {
            self.session = Some(id.to_string());
        }
        if r.status == 202 || r.body.trim().is_empty() {
            return Ok(None);
        }
        parse_message(&r.body).map(Some)
    }

    /// JSON-RPC 요청 하나 → `result`.
    async fn request(&mut self, label: &str, method: &str, params: Value) -> AppResult<Value> {
        let id = self.next;
        self.next += 1;
        let resp = self
            .post(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await?
            .ok_or_else(|| AppError::internal(format!("{label}: no response")))?;
        if let Some(e) = resp.get("error") {
            return Err(AppError::unavailable(format!(
                "{label}: {}",
                tting_os_scrub::scrubbed_line(&e.to_string(), 200)
            )));
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    /// 서버가 가진 도구 이름 (`tools/list`, 쪽 넘김 포함).
    pub async fn tools(&mut self) -> AppResult<Vec<String>> {
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..20 {
            let params = match &cursor {
                Some(c) => json!({"cursor": c}),
                None => json!({}),
            };
            let r = self.request("tools/list", "tools/list", params).await?;
            out.extend(
                r.get("tools")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.get("name").and_then(Value::as_str))
                    .map(str::to_string),
            );
            cursor = r
                .get("nextCursor")
                .and_then(Value::as_str)
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(out)
    }

    /// `tools/call`. 도구 오류(`isError`)도 오류로 돌려준다.
    pub async fn call(&mut self, tool: &str, args: Value) -> AppResult<Value> {
        let result = self
            .request(tool, "tools/call", json!({"name": tool, "arguments": args}))
            .await?;
        let value = tool_value(&result);
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            let msg = match &value {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            return Err(AppError::unavailable(format!(
                "{tool}: {}",
                tting_os_scrub::scrubbed_line(&msg, 200)
            )));
        }
        Ok(value)
    }
}

/// 계정의 MCP 세션. 계정 설정 `mcp_url` · 키체인 토큰(갱신 포함)을 쓴다.
pub async fn connect<'a>(env: &'a CollectEnv, acc: &Account) -> AppResult<Session<'a>> {
    let url = acc
        .extra_str("mcp_url")
        .ok_or_else(|| AppError::invalid(format!("{}: no mcp_url", acc.name)))?;
    let token = access_token(env, &acc.name, "", RefreshStyle::Form).await?;
    Session::open(env.http.as_ref(), &url, &token).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeHttp;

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

    #[test]
    fn messages_json_and_sse() {
        let j = parse_message(r#"{"jsonrpc":"2.0","id":1,"result":{"ok":true}}"#).unwrap();
        assert_eq!(j["result"]["ok"], true);
        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"issues\\\":[]}\"}]}}\n\n";
        let v = parse_message(sse).unwrap();
        assert_eq!(tool_value(&v["result"]), json!({"issues": []}));
        assert_eq!(
            tool_value(&json!({"content": [{"type": "text", "text": "그냥 글"}]})),
            json!("그냥 글")
        );
        assert_eq!(
            tool_value(&json!({"structuredContent": {"a": 1}, "content": []})),
            json!({"a": 1})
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
            a.registration_endpoint.as_deref().unwrap(),
            "http://localhost:7890/oauth/callback",
        )
        .await
        .unwrap();
        assert_eq!(
            c,
            Client {
                client_id: "dyn-1".into(),
                client_secret: None
            }
        );
        let calls = http.calls.lock().unwrap().clone();
        assert!(
            calls.iter().any(|c| c.contains("/register")
                && c.contains("\"token_endpoint_auth_method\":\"none\""))
        );
    }

    #[tokio::test]
    async fn session_calls_tool() {
        let http = FakeHttp::default()
            .route(
                "POST",
                "\"method\":\"initialize\"",
                json!({"__status": 200, "__headers": {"Mcp-Session-Id": "s-1"}, "__body": {"jsonrpc": "2.0", "id": 0, "result": {"protocolVersion": PROTOCOL}}}),
            )
            .route(
                "POST",
                "notifications/initialized",
                json!({"__status": 202}),
            )
            .route(
                "POST",
                "\"name\":\"whoami\"",
                json!({"__status": 200, "__body": "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"user\\\":{\\\"email\\\":\\\"a@b.c\\\"}}\"}]}}\n\n"}),
            )
            .route(
                "POST",
                "\"name\":\"broken\"",
                json!({"__status": 200, "__body": {"jsonrpc": "2.0", "id": 2, "result": {"isError": true, "content": [{"type": "text", "text": "nope"}]}}}),
            );
        let mut s = Session::open(&http, "https://mcp.example.com/mcp", "tok")
            .await
            .unwrap();
        let me = s.call("whoami", json!({})).await.unwrap();
        assert_eq!(me["user"]["email"], "a@b.c");
        assert!(s.call("broken", json!({})).await.is_err());
    }
}
