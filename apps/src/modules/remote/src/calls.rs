//! 폰 · 웹이 보낸 명령 하나: 허용 목록을 보고 앱 RPC 를 그대로 불러, 답을 tting 에 올린다.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::Body;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_tting::paths;

use crate::wire::{self, Cmd, REPLY_MAX};
use crate::{Service, allow, computer_name};

const MESSAGES_MAX: i64 = 50;
const RETRY_AFTER: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// 명령 id 는 답을 올리는 경로에 들어간다. uuid 글자만 받는다.
const ID_MAX: usize = 64;
/// 로그 · 거절 글에 적는 명령 이름의 길이. 서버는 64자까지만 넘긴다.
const METHOD_SHOWN: usize = 64;

struct Refusal {
    code: &'static str,
    message: String,
}

impl Refusal {
    /// 안쪽 오류의 원문(경로 · SQL)은 컴퓨터 밖으로 내보내지 않는다.
    fn of(svc: &Service, e: AppError) -> Self {
        let message = match (e.key(), &e) {
            (Some(key), _) => svc.ctx.t(key, &e.vars().clone().into_iter().collect()),
            (None, AppError::Internal(_)) => {
                tracing::warn!(error = %e, "remote command failed");
                "internal error".to_string()
            }
            (None, _) => e.text().to_string(),
        };
        Self {
            code: e.code(),
            message,
        }
    }
}

#[derive(Deserialize)]
struct WatchArgs {
    session: String,
}

pub(crate) async fn handle(svc: Arc<Service>, rpc: Arc<Rpc>, cmd: Cmd) {
    let valid = |c: char| c.is_ascii_hexdigit() || c == '-';
    if cmd.id.is_empty() || cmd.id.len() > ID_MAX || !cmd.id.chars().all(valid) {
        tracing::debug!("remote command with a malformed id dropped");
        return;
    }
    let start = Instant::now();
    let reply = answer(&svc, &rpc, &cmd.method, cmd.params).await;
    let (ok, bytes) = (reply["ok"] == true, reply.to_string().len());
    let ms = start.elapsed().as_millis() as u64;
    let method = clip(&cmd.method, METHOD_SHOWN);
    tracing::info!(%method, ok, bytes, ms, "remote command");
    post(&svc, &cmd.id, reply).await;
}

async fn answer(svc: &Service, rpc: &Rpc, method: &str, params: Value) -> Value {
    let refused =
        |r: Refusal| json!({"ok": false, "error": {"code": r.code, "message": r.message}});
    match run(svc, rpc, method, params).await {
        Ok(result) => {
            let reply = json!({"ok": true, "result": result});
            if reply.to_string().len() <= REPLY_MAX {
                return reply;
            }
            refused(Refusal {
                code: "response_too_large",
                message: format!("the answer to {method} is over 1MB"),
            })
        }
        Err(r) => refused(r),
    }
}

async fn run(svc: &Service, rpc: &Rpc, method: &str, params: Value) -> Result<Value, Refusal> {
    if !allow::methods().any(|m| m == method) {
        let method = clip(method, METHOD_SHOWN);
        return Err(Refusal {
            code: "method_not_allowed",
            message: format!("{method} cannot be called from Remote"),
        });
    }
    let app = |e| Refusal::of(svc, e);
    let args = prepared(method, params).map_err(app)?;
    match method {
        allow::HELLO => Ok(json!({
            "app_version": tting_task_manager_base::VERSION,
            "name": computer_name().await,
            "methods": allow::methods().collect::<Vec<_>>(),
        })),
        allow::WATCH => {
            let a: WatchArgs = serde_json::from_value(args)
                .map_err(|e| app(AppError::invalid(format!("bad arguments: {e}"))))?;
            let seconds = svc.watch(&a.session).as_secs();
            Ok(json!({"ok": true, "seconds": seconds}))
        }
        _ => {
            let mut v = rpc.call(method, args).await.map_err(app)?;
            if method == allow::MESSAGES {
                wire::limit_messages(&mut v);
            }
            Ok(v)
        }
    }
}

/// 폰이 보낸 출처는 버리고, 쓰기에는 활동 기록의 출처를 리모트로 넣는다.
fn prepared(method: &str, params: Value) -> AppResult<Value> {
    let mut args = match params {
        Value::Null => Map::new(),
        Value::Object(o) => o,
        _ => return Err(AppError::invalid("params must be an object")),
    };
    args.remove("_via");
    args.remove("source");
    if allow::WRITE.contains(&method) {
        args.insert("_via".into(), json!({"remote": true}));
    }
    if method == allow::MESSAGES {
        let asked = args.get("limit").and_then(Value::as_i64);
        let limit = asked.unwrap_or(MESSAGES_MAX).clamp(1, MESSAGES_MAX);
        args.insert("limit".into(), json!(limit));
    }
    Ok(Value::Object(args))
}

/// 닿지 않거나 서버 오류면 몇 번 다시 올려 보고 버린다. 폰은 20초까지만 기다린다.
async fn post(svc: &Service, id: &str, reply: Value) {
    let t = tting_task_manager_tting::adapter(&svc.ctx);
    let path = paths::remote_reply(id);
    for wait in RETRY_AFTER.map(Some).into_iter().chain([None]) {
        let body = Some(Body::Json(reply.clone()));
        let why = match t.call("POST", &path, &[], body).await {
            Ok(r) if r.status >= 500 => r.status.to_string(),
            Ok(r) => {
                if !r.ok() {
                    tracing::debug!(status = r.status, "tting did not take a remote reply");
                }
                return;
            }
            Err(AppError::Forbidden(_)) => return,
            Err(e) => e.to_string(),
        };
        match wait {
            Some(d) => tokio::time::sleep(d).await,
            None => tracing::debug!(why, "remote reply not delivered"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_carry_the_remote_origin_and_reads_do_not() {
        let sent =
            json!({"session": "S", "text": "hi", "_via": {"plugin": "x"}, "source": "plugin:x"});
        let w = prepared("chat.send", sent.clone()).unwrap();
        assert_eq!(
            w,
            json!({"session": "S", "text": "hi", "_via": {"remote": true}})
        );
        let r = prepared("chat.room", sent).unwrap();
        assert_eq!(r, json!({"session": "S", "text": "hi"}));
        assert_eq!(prepared("runs.live", Value::Null).unwrap(), json!({}));
        assert!(prepared("runs.live", json!([1])).is_err());
    }

    #[test]
    fn a_page_of_messages_is_fifty_at_most() {
        let limit = |sent: Value| prepared("chat.messages", sent).unwrap()["limit"].clone();
        assert_eq!(limit(json!({"session": "S"})), 50);
        assert_eq!(limit(json!({"session": "S", "limit": 200})), 50);
        assert_eq!(limit(json!({"session": "S", "limit": 20})), 20);
        assert_eq!(limit(json!({"session": "S", "limit": 0})), 1);
        assert!(
            prepared("chat.rooms", json!({}))
                .unwrap()
                .get("limit")
                .is_none()
        );
    }
}
