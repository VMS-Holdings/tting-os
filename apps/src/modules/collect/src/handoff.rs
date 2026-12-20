//! Slack 🤖 맡기기 → 앱. memory 가 app 에 쓰는 길은 앱 MCP 도구뿐이다 (`remember` 와 같은 길).
//! `handoff` 활동 중 아직 넘기지 않은 것을 `slack_handoff` 로 넘기고 `handoff_push` 에 남긴다.
//! 앱 쪽이 `<channel>/<ts>` 로 멱등이라 다시 보내도 Run 은 하나다.

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::Store;
use tting_task_manager_mcp::ToolCaller;
use tting_task_manager_store::ops;

const HANDOFF_BATCH: i64 = 50;

/// 넘길 것들을 넘긴다. 앱이 꺼져 있으면(`Unavailable`) 멈추고 다음 회차에 다시 한다.
pub async fn push_pending(store: &Store, app: &dyn ToolCaller) -> AppResult<usize> {
    let rows = ops::pending_handoffs(store, HANDOFF_BATCH).await?;
    let mut n = 0;
    for (id, payload) in rows {
        let p = payload.unwrap_or(Value::Null);
        let args = json!({
            "channel": p.get("channel"),
            "ts": p.get("ts"),
            "url": p.get("url"),
            "text": p.get("text").and_then(Value::as_str).unwrap_or(""),
            "author": p.get("author"),
            "baseline": p.get("baseline").and_then(Value::as_bool).unwrap_or(false),
        });
        let (outcome, task, error) = match app.call_tool("slack_handoff", args).await {
            Ok(v) => (
                v.get("outcome")
                    .and_then(Value::as_str)
                    .unwrap_or("queued")
                    .to_string(),
                v.get("task").and_then(Value::as_str).map(String::from),
                None,
            ),
            Err(AppError::Unavailable(e)) => {
                tracing::info!(error = %e, "app server is down, handoff deferred");
                break;
            }
            Err(e) => ("error".to_string(), None, Some(e.to_string())),
        };
        ops::record_handoff(store, &id, &outcome, task.as_deref(), error.as_deref()).await?;
        n += 1;
    }
    Ok(n)
}
