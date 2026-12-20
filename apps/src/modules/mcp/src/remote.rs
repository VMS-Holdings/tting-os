//! 원격 MCP 서버(streamable HTTP) 클라이언트: 세션 열기 · 도구 부르기 · 응답(JSON · SSE) 풀기.

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

use crate::transport::{Body, Exchange, Http};

pub const PROTOCOL: &str = "2025-06-18";
pub const ACCEPT: &str = "application/json, text/event-stream";

pub fn mcp_headers(token: Option<&str>, session: Option<&str>) -> Vec<(String, String)> {
    let mut h = vec![
        ("Accept".to_string(), ACCEPT.to_string()),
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

pub fn initialize(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": {"name": "tting-task-manager", "version": env!("CARGO_PKG_VERSION")},
        },
    })
}

/// JSON 본문 또는 SSE(`data:` 줄) 에서 JSON-RPC 응답 하나.
pub fn parse_message(body: &str) -> AppResult<Value> {
    let t = body.trim();
    if t.starts_with('{') {
        return serde_json::from_str(t)
            .map_err(|e| AppError::internal(format!("MCP response: {e}")));
    }
    sse_data(t)
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter(|v| v.get("result").is_some() || v.get("error").is_some())
        .last()
        .ok_or_else(|| AppError::internal("empty MCP response"))
}

/// SSE 본문의 `data:` 줄들.
pub fn sse_data(body: &str) -> impl Iterator<Item = &str> {
    body.lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .map(str::trim)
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
                tting_task_manager_scrub::scrubbed_line(&r.body, 200)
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
                tting_task_manager_scrub::scrubbed_line(&e.to_string(), 200)
            )));
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }

    /// 서버가 가진 도구 이름 (`tools/list`, 쪽 넘김 포함).
    pub async fn tools(&mut self) -> AppResult<Vec<String>> {
        Ok(self
            .tool_defs()
            .await?
            .iter()
            .filter_map(|t| t.get("name").and_then(Value::as_str))
            .map(str::to_string)
            .collect())
    }

    /// 서버가 가진 도구 정의 (`name` · `inputSchema` …).
    pub async fn tool_defs(&mut self) -> AppResult<Vec<Value>> {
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
                    .cloned(),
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
                tting_task_manager_scrub::scrubbed_line(&msg, 200)
            )));
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeHttp;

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
