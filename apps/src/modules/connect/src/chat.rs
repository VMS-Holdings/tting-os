//! 대화 도구 중 RPC 한 번으로 끝나지 않는 것: 메시지 쪽 읽기 · 보내고 답 기다리기 · 승인 요청 모으기.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::{ToolOutput, list_limit, require_str};
use tting_task_manager_server_kit::ServerEvent;

use crate::Connect;

const WAIT_DEFAULT_SECS: u64 = 120;
/// MCP 클라이언트의 호출 제한보다 길게 붙잡지 않는다.
const WAIT_MAX_SECS: u64 = 600;

/// 한 턴을 기다린 결과.
enum Turn {
    Done { text: String, is_error: bool },
    Approval,
    Failed(String),
    TimedOut,
}

impl Turn {
    fn state(&self) -> &'static str {
        match self {
            Turn::Done { .. } => "done",
            Turn::Approval => "approval",
            Turn::Failed(_) => "error",
            Turn::TimedOut => "running",
        }
    }
}

pub(crate) async fn get(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    let session = require_str(a, "session")?;
    let limit = list_limit(a);
    let room = c.rpc.call("chat.room", json!({"session": session})).await?;
    let msgs = c
        .rpc
        .call(
            "chat.messages",
            json!({"session": session, "before_seq": a.get("before_seq"), "limit": limit}),
        )
        .await?;
    let items = msgs["items"].as_array().cloned().unwrap_or_default();
    // 꽉 찼으면 더 앞이 있을 수 있다
    let before = (items.len() as i64 >= limit)
        .then(|| items.first().map(|m| m["seq"].clone()))
        .flatten();
    let summary = format!(
        "{} · {} messages{}",
        room["title"].as_str().unwrap_or(session),
        items.len(),
        if room["busy"] == true {
            " · replying"
        } else {
            ""
        }
    );
    Ok(ToolOutput::new(
        summary,
        json!({"session": room, "messages": items, "next_before_seq": before}),
    ))
}

/// 보내고(기본) 그 턴의 답을 기다린다. 제한 시간을 넘기면 돌고 있다는 표시와 함께 돌려준다.
pub(crate) async fn send(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    let session = require_str(a, "session")?;
    let wait = a.get("wait").and_then(Value::as_bool).unwrap_or(true);
    let secs = a
        .get("timeout_secs")
        .and_then(Value::as_u64)
        .unwrap_or(WAIT_DEFAULT_SECS)
        .clamp(1, WAIT_MAX_SECS);
    // 보내기 전에 구독해야 빠른 답을 놓치지 않는다
    let mut rx = c.ctx.events.subscribe();
    c.rpc
        .call(
            "chat.send",
            json!({"session": session, "text": require_str(a, "text")?}),
        )
        .await?;
    if !wait {
        return Ok(ToolOutput::new(
            "Sent (not waiting for the reply)",
            json!({"session": session, "state": "sent"}),
        ));
    }
    let turn = wait_turn(&mut rx, session, Duration::from_secs(secs)).await;
    let room = c.rpc.call("chat.room", json!({"session": session})).await?;
    let mut out = json!({
        "session": session,
        "state": turn.state(),
        "busy": room["busy"],
        "approvals": room["approvals"],
    });
    let summary = match turn {
        Turn::Done { text, is_error } => {
            let reply = if text.trim().is_empty() {
                last_reply(c, session).await?
            } else {
                text
            };
            out["is_error"] = json!(is_error);
            out["reply"] = json!(reply);
            reply
        }
        Turn::Approval => {
            "Waiting for an approval. Read it with list_approvals and answer with answer_approval"
                .into()
        }
        Turn::Failed(m) => {
            out["error"] = json!(m);
            format!("The chat stopped: {m}")
        }
        Turn::TimedOut => {
            format!("The reply did not finish within {secs}s. Read it later with get_chat")
        }
    };
    Ok(ToolOutput::new(summary, out))
}

/// 이 방의 다음 턴 끝까지. 대기열에 남은 발화가 있으면(`continues`) 그것까지 기다린다.
async fn wait_turn(rx: &mut Receiver<ServerEvent>, session: &str, limit: Duration) -> Turn {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        let ev = match tokio::time::timeout_at(deadline, rx.recv()).await {
            Err(_) => return Turn::TimedOut,
            Ok(Err(RecvError::Lagged(_))) => continue,
            Ok(Err(RecvError::Closed)) => return Turn::Failed("the event stream closed".into()),
            Ok(Ok(ev)) => ev,
        };
        let d = &ev.data;
        if ev.kind != "chat" || d["sessionId"] != session {
            continue;
        }
        match d["type"].as_str().unwrap_or_default() {
            "done" if d["continues"] != true => {
                return Turn::Done {
                    text: d["text"].as_str().unwrap_or_default().to_string(),
                    is_error: d["isError"] == true,
                };
            }
            "approval" => return Turn::Approval,
            "error" => {
                return Turn::Failed(d["message"].as_str().unwrap_or_default().to_string());
            }
            "closed" => return Turn::Failed("the engine process exited".into()),
            _ => {}
        }
    }
}

async fn last_reply(c: &Connect, session: &str) -> AppResult<String> {
    let msgs = c
        .rpc
        .call("chat.messages", json!({"session": session, "limit": 20}))
        .await?;
    Ok(msgs["items"]
        .as_array()
        .and_then(|v| v.iter().rev().find(|m| m["role"] == "assistant"))
        .and_then(|m| m["text"].as_str())
        .unwrap_or_default()
        .to_string())
}

/// 대기 중인 승인 요청. 방을 주지 않으면 돌고 있는 모든 대화·Run 세션에서 모은다.
pub(crate) async fn approvals(c: &Connect, session: Option<&str>) -> AppResult<ToolOutput> {
    let with = |s: &Value, kind: &Value, p: &Value| {
        let mut p = p.clone();
        p["session"] = s.clone();
        p["kind"] = kind.clone();
        p
    };
    let items: Vec<Value> = match session {
        Some(s) => {
            let room = c.rpc.call("chat.room", json!({"session": s})).await?;
            room["approvals"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| with(&json!(s), &room["kind"], p))
                .collect()
        }
        None => {
            let procs = c.rpc.call("chat.processes", json!({})).await?;
            procs["items"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|x| {
                    x["approvals"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| with(&x["session"], &x["kind"], p))
                })
                .collect()
        }
    };
    Ok(ToolOutput::new(
        format!("{} approval requests", items.len()),
        json!({"items": items}),
    ))
}
