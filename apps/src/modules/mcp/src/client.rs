//! 다른 로컬 서버의 MCP 도구를 HTTP 로 부른다 (`tools/call`).

use std::time::Duration;

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};

pub struct McpClient {
    url: String,
    client: reqwest::Client,
}

impl McpClient {
    /// `base` 는 서버 주소 (`http://127.0.0.1:7890`). 끝점은 `<base>/mcp`.
    pub fn new(base: &str, timeout: Duration) -> Self {
        Self {
            url: format!("{base}/mcp"),
            client: reqwest::Client::builder()
                .timeout(timeout)
                .build()
                .expect("reqwest 클라이언트"),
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
            .header("accept", "application/json, text/event-stream")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::unavailable(format!("{} 에 닿지 않음: {e}", self.url)))?
            .json()
            .await
            .map_err(|e| AppError::unavailable(format!("{} 응답: {e}", self.url)))?;
        if let Some(e) = v.get("error") {
            return Err(AppError::unavailable(format!("{name}: {e}")));
        }
        let r = &v["result"];
        if r["isError"] == true {
            let msg = r
                .pointer("/content/0/text")
                .and_then(Value::as_str)
                .unwrap_or("?");
            return Err(AppError::invalid(format!("{name} 거부: {msg}")));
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
