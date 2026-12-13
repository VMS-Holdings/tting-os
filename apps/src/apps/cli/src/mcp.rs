//! `tting-os mcp`: stdio 만 말하는 MCP 클라이언트를 앱 서버의 HTTP MCP 끝점에 잇는다.
//! 한 줄 JSON-RPC 를 그대로 POST 하고 응답을 한 줄로 돌려준다. 알림(202)은 무응답.

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

/// 바깥 에이전트용 끝점 (`/mcp/connect`).
pub const DEFAULT_PATH: &str = "/mcp/connect";
const INTERNAL_ERROR: i64 = -32603;

pub async fn bridge(
    url: &str,
    input: impl AsyncBufRead + Unpin,
    mut out: impl AsyncWrite + Unpin,
) -> anyhow::Result<()> {
    // 루프백이라 프록시를 거치지 않는다. 대화 답을 기다리는 도구가 있어 시간 제한은 두지 않는다.
    let client = reqwest::Client::builder().no_proxy().build()?;
    let mut lines = input.lines();
    let mut session: Option<String> = None;
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let id = serde_json::from_str::<Value>(&line)
            .ok()
            .and_then(|m| m.get("id").cloned());
        let mut req = client
            .post(url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(line);
        if let Some(s) = &session {
            req = req.header("mcp-session-id", s);
        }
        let reply = match req.send().await {
            Ok(r) => {
                if let Some(s) = r
                    .headers()
                    .get("mcp-session-id")
                    .and_then(|v| v.to_str().ok())
                {
                    session = Some(s.to_string());
                }
                let status = r.status();
                let sse = r
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|c| c.starts_with("text/event-stream"));
                let body = r.text().await.unwrap_or_default();
                if body.trim().is_empty() {
                    if status.is_success() {
                        None
                    } else {
                        error_line(id.as_ref(), &format!("{url}: HTTP {status}"))
                    }
                } else if sse {
                    let data: Vec<&str> = body
                        .lines()
                        .filter_map(|l| l.strip_prefix("data:"))
                        .map(str::trim)
                        .collect();
                    (!data.is_empty()).then(|| data.join("\n"))
                } else {
                    Some(body.trim().to_string())
                }
            }
            Err(e) => {
                let msg = unreachable_message(url, &e);
                eprintln!("tting-os mcp: {msg}");
                error_line(id.as_ref(), &msg)
            }
        };
        if let Some(r) = reply {
            out.write_all(r.as_bytes()).await?;
            out.write_all(b"\n").await?;
            out.flush().await?;
        }
    }
    Ok(())
}

fn unreachable_message(url: &str, e: &reqwest::Error) -> String {
    if e.is_connect() {
        format!(
            "tting-os app server is offline (could not connect to {url}). Open the tting-os app and try again"
        )
    } else {
        format!("tting-os app server call failed ({url}): {e}")
    }
}

/// 요청(id 있음)에만 오류 응답을 만든다. 알림에는 답하지 않는다.
fn error_line(id: Option<&Value>, message: &str) -> Option<String> {
    id.map(|id| {
        json!({"jsonrpc": "2.0", "id": id, "error": {"code": INTERNAL_ERROR, "message": message}})
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::post;

    async fn echo(body: String) -> axum::response::Response {
        let m: Value = serde_json::from_str(&body).unwrap();
        match m.get("id") {
            Some(id) => (
                [("mcp-session-id", "s1")],
                axum::Json(json!({"jsonrpc": "2.0", "id": id, "result": {"method": m["method"]}})),
            )
                .into_response(),
            None => StatusCode::ACCEPTED.into_response(),
        }
    }

    async fn run(url: &str, input: &str) -> Vec<Value> {
        let mut out = Vec::new();
        bridge(url, input.as_bytes(), &mut out).await.unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn relays_requests_and_skips_notifications() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let app = Router::new().route(DEFAULT_PATH, post(echo));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "",
            r#"{"jsonrpc":"2.0","id":"b","method":"tools/list"}"#,
        ]
        .join("\n");
        let got = run(&format!("http://{addr}{DEFAULT_PATH}"), &input).await;
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["id"], 1);
        assert_eq!(got[0]["result"]["method"], "initialize");
        assert_eq!(got[1]["id"], "b");
    }

    #[tokio::test]
    async fn server_down_is_a_clear_error() {
        // 닫힌 포트: 바로 연결 거부
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        let input = [
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"initialize","params":{}}"#,
        ]
        .join("\n");
        let got = run(&format!("http://{addr}{DEFAULT_PATH}"), &input).await;
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["id"], 7);
        assert_eq!(got[0]["error"]["code"], INTERNAL_ERROR);
        assert!(
            got[0]["error"]["message"]
                .as_str()
                .unwrap()
                .contains("app server is offline")
        );
    }
}
