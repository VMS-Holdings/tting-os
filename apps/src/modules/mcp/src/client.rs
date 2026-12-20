//! 다른 로컬 서버의 MCP 도구를 HTTP 로 부른다 (`tools/call`).

use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};

/// 다른 서버의 MCP 도구를 부르는 자리. 제품은 [`McpClient`], 시험은 가짜를 끼운다.
#[async_trait::async_trait]
pub trait ToolCaller: Send + Sync {
    async fn call_tool(&self, name: &str, args: Value) -> AppResult<Value>;
}

#[async_trait::async_trait]
impl ToolCaller for McpClient {
    async fn call_tool(&self, name: &str, args: Value) -> AppResult<Value> {
        McpClient::call_tool(self, name, args).await
    }
}

pub struct McpClient {
    url: String,
    client: reqwest::Client,
}

impl McpClient {
    /// `base` 는 서버 주소 (`http://127.0.0.1:7890`). 끝점은 `<base>/mcp`.
    pub fn new(base: &str, timeout: Duration) -> Self {
        Self::at(&format!("{base}/mcp"), timeout)
    }

    /// 끝점을 그대로 준다 (`<base>/mcp/memory`).
    pub fn at(url: &str, timeout: Duration) -> Self {
        Self {
            url: url.to_string(),
            client: tting_task_manager_server_kit::loopback_client(Some(timeout)),
        }
    }

    /// 도구 응답의 둘째 블록(JSON)을 돌려준다.
    /// 서버에 닿지 않거나 프로토콜 오류면 `unavailable`, 도구가 거부하면(`isError`) `invalid`.
    pub async fn call_tool(&self, name: &str, args: Value) -> AppResult<Value> {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": args}});
        let v: Value = self
            .client
            .post(&self.url)
            .header("accept", crate::ACCEPT)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::unavailable(format!("{} unreachable: {e}", self.url)))?
            .json()
            .await
            .map_err(|e| AppError::unavailable(format!("{} bad response: {e}", self.url)))?;
        if let Some(e) = v.get("error") {
            return Err(AppError::unavailable(format!("{name}: {e}")));
        }
        let r = &v["result"];
        if r["isError"] == true {
            let msg = r
                .pointer("/content/0/text")
                .and_then(Value::as_str)
                .unwrap_or("?");
            return Err(AppError::invalid(format!("{name} rejected: {msg}")));
        }
        Ok(r.pointer("/content/1/text")
            .and_then(Value::as_str)
            .and_then(|t| serde_json::from_str(t).ok())
            .unwrap_or(Value::Null))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unreachable_server_is_unavailable() {
        let c = McpClient::new("http://127.0.0.1:9", Duration::from_secs(2));
        let e = c.call_tool("x", json!({})).await.unwrap_err();
        assert_eq!(e.code(), "unavailable");
    }
}
