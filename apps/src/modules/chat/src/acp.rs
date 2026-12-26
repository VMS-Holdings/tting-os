//! Antigravity ACP 엔진 프로토콜. `agy acp` 줄 단위 JSON-RPC 2.0.
//!
//! 실제 `agy` 1.5.29 로 확인한 사실 (fixtures/acp_prompt.jsonl):
//! - `initialize` → `agentCapabilities.{loadSession, sessionCapabilities.resume, mcpCapabilities.http}`,
//!   `_meta.antigravity.systemPrompt.append = true`.
//! - `session/new` → `{sessionId, models.availableModels[]}` · `session/set_model {sessionId, modelId}` → `{}`.
//! - 없는 세션 `session/resume` → `error {code:-32603, message:"Failed to read session …"}` → 새 세션 + 이월.
//! - `session/update`: `agent_message_chunk{content.text}` · `tool_call{toolCallId,name,args,rawInput,status}` ·
//!   `tool_call_update{status: pending|in_progress|completed|failed}` · `usage_update{used, size}`(문맥의 크기와 한도) · info 류는 무시.
//! - `session/request_permission {toolCall, options:[{optionId, kind: allow_once|reject_once}]}` (id 는 문자열일 수 있다)
//!   → `result {outcome:{outcome:"selected", optionId}}`.
//! - `session/prompt` 응답 `{stopReason:"end_turn", usage:{inputTokens, outputTokens, cachedReadTokens, cachedWriteTokens, totalTokens}}` 이 턴 끝.
//!   `usage` 는 그 턴에 쓴 양이고 `inputTokens` 는 캐시에서 읽은 것을 뺀 값이다 (넷의 합이 `totalTokens`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::claude::Server;
use crate::files::Image;

pub(crate) fn request(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

/// 요청 id 를 글로. 승인 요청을 이 이름으로 부른다.
pub(crate) fn id_text(id: &Value) -> String {
    match id {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

pub(crate) fn respond(id: &Value, result: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
}

pub(crate) fn respond_error(id: &Value, code: i64, message: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}).to_string()
}

pub(crate) fn initialize_params() -> Value {
    json!({"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false}})
}

/// MCP 서버 목록: http 만 (sse 제외). 헤더는 `[{name, value}]` 로 stdin 에만 싣는다.
pub(crate) fn mcp_servers(servers: &[Server]) -> Value {
    let of = |s: &Server| {
        let h: Vec<Value> = s
            .headers
            .iter()
            .map(|(k, v)| json!({"name": k, "value": v}))
            .collect();
        json!({"type": "http", "name": s.name, "url": s.url, "headers": h})
    };
    servers.iter().map(of).collect()
}

pub(crate) fn session_params(
    cwd: &str,
    mcp: &Value,
    rules: Option<&str>,
    resume_id: Option<&str>,
) -> Value {
    let mut p = json!({"cwd": cwd, "mcpServers": mcp});
    if let Some(r) = rules.filter(|r| !r.trim().is_empty()) {
        p["_meta"] = json!({"antigravity": {"systemPrompt": {"append": r}}});
    }
    if let Some(id) = resume_id {
        p["sessionId"] = json!(id);
    }
    p
}

pub(crate) fn prompt_params(session_id: &str, text: &str, images: &[Image]) -> Value {
    let mut blocks: Vec<Value> = images
        .iter()
        .map(|i| json!({"type": "image", "mimeType": i.mime, "data": i.data}))
        .collect();
    blocks.push(json!({"type": "text", "text": text}));
    json!({"sessionId": session_id, "prompt": blocks})
}

/// 승인 선택지: 허락은 allow_once 우선(allow_always 는 agy 전역 규칙을 남겨 피한다), 거절은 reject_once 우선.
pub(crate) fn permission_option(options: &Value, allow: bool) -> Option<String> {
    let opts = options.as_array()?;
    let order: &[&str] = if allow {
        &["allow_once", "allow_always"]
    } else {
        &["reject_once", "reject_always"]
    };
    for k in order {
        if let Some(o) = opts
            .iter()
            .find(|o| o.get("kind").and_then(Value::as_str) == Some(k))
        {
            return o.get("optionId").and_then(Value::as_str).map(String::from);
        }
    }
    None
}

pub(crate) fn permission_result(option_id: Option<String>) -> Value {
    match option_id {
        Some(id) => json!({"outcome": {"outcome": "selected", "optionId": id}}),
        None => json!({"outcome": {"outcome": "cancelled"}}),
    }
}

/// 도구 이름 정규화: `call_mcp_tool({ServerName, ToolName, Arguments})` → `mcp__<Server>__<Tool>`.
pub(crate) fn normalize_tool(call: &Value) -> (String, Value) {
    let name = call
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| call.get("title").and_then(Value::as_str))
        .unwrap_or("tool");
    let args = call
        .get("args")
        .or_else(|| call.get("rawInput"))
        .cloned()
        .unwrap_or(json!({}));
    if name == "call_mcp_tool"
        && let (Some(s), Some(t)) = (
            args.get("ServerName").and_then(Value::as_str),
            args.get("ToolName").and_then(Value::as_str),
        )
    {
        let input = match args.get("Arguments") {
            Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(json!({"raw": s})),
            Some(v) => v.clone(),
            None => json!({}),
        };
        return (format!("mcp__{s}__{t}"), input);
    }
    (name.to_string(), args)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum AcpIn {
    Response {
        id: Value,
        result: Option<Value>,
        error: Option<Value>,
    },
    Text {
        text: String,
    },
    Tool {
        id: String,
        name: String,
        input: Value,
    },
    ToolDone {
        id: String,
        name: String,
        is_error: bool,
        text: String,
    },
    Permission {
        id: Value,
        tool: String,
        input: Value,
        title: Option<String>,
        options: Value,
    },
    Context {
        used: i64,
        size: i64,
    },
    /// 모르는 요청 (fs/* 등) — 오류로 답한다.
    OtherRequest {
        id: Value,
        method: String,
    },
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AcpParser {
    seen: HashSet<String>,
    finished: HashSet<String>,
}

fn tool_text(u: &Value) -> String {
    u.get("content")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    c.pointer("/content/text")
                        .or_else(|| c.get("text"))
                        .and_then(Value::as_str)
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

impl AcpParser {
    pub(crate) fn feed(&mut self, line: &str) -> Vec<AcpIn> {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
            return vec![];
        };
        let method = v.get("method").and_then(Value::as_str);
        let id = v.get("id").cloned();
        match (method, id) {
            (None, Some(id)) => vec![AcpIn::Response {
                id,
                result: v.get("result").cloned(),
                error: v.get("error").cloned(),
            }],
            (Some("session/request_permission"), Some(id)) => {
                let call = &v["params"]["toolCall"];
                let (tool, input) = normalize_tool(call);
                vec![AcpIn::Permission {
                    id,
                    tool,
                    input,
                    title: call.get("title").and_then(Value::as_str).map(String::from),
                    options: v["params"]["options"].clone(),
                }]
            }
            (Some(m), Some(id)) => vec![AcpIn::OtherRequest {
                id,
                method: m.to_string(),
            }],
            (Some("session/update"), None) => self.update(&v["params"]["update"]),
            _ => vec![],
        }
    }

    fn update(&mut self, u: &Value) -> Vec<AcpIn> {
        let mut out = Vec::new();
        match u.get("sessionUpdate").and_then(Value::as_str).unwrap_or("") {
            "agent_message_chunk" => {
                if let Some(t) = u.pointer("/content/text").and_then(Value::as_str) {
                    out.push(AcpIn::Text { text: t.into() });
                }
            }
            "tool_call" | "tool_call_update" => {
                let id = u
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let (name, input) = normalize_tool(u);
                if self.seen.insert(id.clone()) {
                    out.push(AcpIn::Tool {
                        id: id.clone(),
                        name: name.clone(),
                        input,
                    });
                }
                let status = u.get("status").and_then(Value::as_str).unwrap_or("");
                if matches!(status, "completed" | "failed") && self.finished.insert(id.clone()) {
                    out.push(AcpIn::ToolDone {
                        id,
                        name,
                        is_error: status == "failed",
                        text: tool_text(u),
                    });
                }
            }
            "usage_update" => {
                if let (Some(used), Some(size)) = (
                    u.get("used").and_then(Value::as_i64),
                    u.get("size").and_then(Value::as_i64),
                ) {
                    out.push(AcpIn::Context { used, size });
                }
            }
            _ => {}
        }
        out
    }
}

/// 세션 유실 오류인가 (resume 실패 → 새 세션 + 이월).
pub(crate) fn is_lost_session(err: &Value) -> bool {
    let msg = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    msg.contains("session") || err.get("code").and_then(Value::as_i64) == Some(-32603)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_image_blocks_before_the_text() {
        let img = Image {
            mime: "image/png".into(),
            data: "AA==".into(),
        };
        let p = prompt_params("s", "look", &[img]);
        assert_eq!(
            p["prompt"],
            json!([
                {"type": "image", "mimeType": "image/png", "data": "AA=="},
                {"type": "text", "text": "look"},
            ])
        );
    }

    #[test]
    fn parses_recorded_prompt() {
        let text = std::fs::read_to_string(format!(
            "{}/tests/fixtures/acp_prompt.jsonl",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let mut p = AcpParser::default();
        let ev: Vec<AcpIn> = text.lines().flat_map(|l| p.feed(l)).collect();
        // initialize · session/new · set_model · prompt 응답 4개
        let responses = ev
            .iter()
            .filter(|e| matches!(e, AcpIn::Response { .. }))
            .count();
        assert_eq!(responses, 4);
        let tools: Vec<_> = ev
            .iter()
            .filter(|e| matches!(e, AcpIn::Tool { .. }))
            .collect();
        assert_eq!(
            tools.len(),
            1,
            "tool_call 과 update 가 여러 번 와도 한 번만"
        );
        assert!(
            matches!(tools[0], AcpIn::Tool { name, input, .. } if name == "run_command" && input["CommandLine"] == "echo hi-acp")
        );
        assert!(ev.iter().any(|e| matches!(
            e,
            AcpIn::ToolDone {
                is_error: false,
                ..
            }
        )));
        let perm = ev
            .iter()
            .find_map(|e| {
                if let AcpIn::Permission { id, options, .. } = e {
                    Some((id.clone(), options.clone()))
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(perm.0, json!("1"));
        assert_eq!(permission_option(&perm.1, true).as_deref(), Some("allow"));
        assert_eq!(permission_option(&perm.1, false).as_deref(), Some("deny"));
        let text: String = ev
            .iter()
            .filter_map(|e| {
                if let AcpIn::Text { text } = e {
                    Some(text.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(text, "`hi-acp`");
        let last = ev.last().unwrap();
        assert!(
            matches!(last, AcpIn::Response { result: Some(r), .. } if r["stopReason"] == "end_turn")
        );
        let sizes: Vec<(i64, i64)> = ev
            .iter()
            .filter_map(|e| match e {
                AcpIn::Context { used, size } => Some((*used, *size)),
                _ => None,
            })
            .collect();
        assert_eq!(
            sizes,
            [(0, 1_048_576), (9265, 1_048_576), (9323, 1_048_576)]
        );
        let AcpIn::Response {
            result: Some(end), ..
        } = last
        else {
            unreachable!()
        };
        let spent = crate::tokens::Spent::of_acp(&end["usage"]);
        let want = crate::tokens::Spent {
            input: 11_508,
            output: 96,
            cache_write: 0,
            cache_read: 6984,
        };
        assert_eq!(spent, want);
        assert_eq!(
            spent.input + spent.output + spent.cache_write + spent.cache_read,
            end["usage"]["totalTokens"]
        );
    }

    #[test]
    fn normalizes_mcp_tool_and_lost_session() {
        let (n, i) = normalize_tool(
            &json!({"name": "call_mcp_tool", "args": {"ServerName": "tting-task-manager", "ToolName": "queue_output", "Arguments": "{\"kind\":\"slack_dm\"}"}}),
        );
        assert_eq!(n, "mcp__tting-task-manager__queue_output");
        assert_eq!(i["kind"], "slack_dm");
        assert!(is_lost_session(
            &json!({"code": -32603, "message": "Failed to read session 0000; retry, or load it with session/load"})
        ));
        let p = session_params("/w", &json!([]), Some("R"), Some("abc"));
        assert_eq!(p["_meta"]["antigravity"]["systemPrompt"]["append"], "R");
        assert_eq!(p["sessionId"], "abc");
        let m = mcp_servers(&[Server {
            name: "app".into(),
            url: "http://a/mcp".into(),
            headers: vec![("x-tting-task-manager-session".into(), "S".into())],
        }]);
        assert_eq!(m[0]["headers"][0]["value"], "S");
        assert_eq!(
            (&m[0]["name"], &m[0]["url"]),
            (&json!("app"), &json!("http://a/mcp"))
        );
    }
}
