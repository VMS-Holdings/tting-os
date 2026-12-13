//! Slack 🤖 맡기기 → 앱. memory 가 app 에 쓰는 길은 앱 MCP 도구뿐이다 (`remember` 와 같은 길).
//! `handoff` 활동 중 아직 넘기지 않은 것을 `slack_handoff` 로 넘기고 `handoff_push` 에 남긴다.
//! 앱 쪽이 `<channel>/<ts>` 로 멱등이라 다시 보내도 Run 은 하나다.

use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_mcp::McpClient;

/// 앱 MCP 의 `slack_handoff` (시험은 가짜).
#[async_trait]
pub trait AppTools: Send + Sync {
    async fn slack_handoff(&self, args: Value) -> AppResult<Value>;
}

pub struct LiveAppTools(McpClient);

impl Default for LiveAppTools {
    fn default() -> Self {
        Self(McpClient::new(
            &tting_os_base::ports::app_base_url(),
            Duration::from_secs(30),
        ))
    }
}

#[async_trait]
impl AppTools for LiveAppTools {
    async fn slack_handoff(&self, args: Value) -> AppResult<Value> {
        self.0.call_tool("slack_handoff", args).await
    }
}

/// 넘길 것들을 넘긴다. 앱이 꺼져 있으면(`Unavailable`) 멈추고 다음 회차에 다시 한다.
pub async fn push_pending(pool: &PgPool, app: &dyn AppTools) -> AppResult<usize> {
    let rows: Vec<(String, Option<Value>)> = sqlx::query_as(
        "SELECT a.id, a.payload FROM activities a
          WHERE a.verb = 'handoff' AND a.source = 'slack'
            AND NOT EXISTS (SELECT 1 FROM handoff_push h WHERE h.activity_id = a.id)
          ORDER BY a.seq LIMIT 50",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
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
        let (outcome, task, error) = match app.slack_handoff(args).await {
            Ok(v) => (
                v.get("outcome")
                    .and_then(Value::as_str)
                    .unwrap_or("queued")
                    .to_string(),
                v.get("task").and_then(Value::as_str).map(String::from),
                None,
            ),
            Err(AppError::Unavailable(e)) => {
                tracing::info!(error = %e, "앱이 없어 맡기기를 다음에 넘긴다");
                break;
            }
            Err(e) => ("error".to_string(), None, Some(e.to_string())),
        };
        sqlx::query(
            "INSERT INTO handoff_push (activity_id, outcome, task_id, error) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(&id)
        .bind(&outcome)
        .bind(&task)
        .bind(&error)
        .execute(pool)
        .await
        .map_err(db_err)?;
        n += 1;
    }
    Ok(n)
}
