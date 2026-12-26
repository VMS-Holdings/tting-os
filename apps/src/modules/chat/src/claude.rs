//! Claude Code CLI 엔진 프로토콜. `claude -p` stream-json 입출력.
//!
//! 실제 CLI(2.1.346)로 확인한 사실 (fixtures/claude_*.jsonl):
//! - 입력 한 줄: `{"type":"user","message":{"role":"user","content":"..."}}` — 같은 프로세스에 여러 턴을 이어 보낼 수 있다.
//! - 권한: `{"type":"control_request","request_id":R,"request":{"subtype":"can_use_tool","tool_name","input","description","tool_use_id"}}`
//!   → `{"type":"control_response","response":{"subtype":"success","request_id":R,"response":{"behavior":"allow","updatedInput":{..}}}}`
//!   (거절은 `{"behavior":"deny","message":".."}` → 도구 결과가 `is_error:true` 로 온다).
//! - 턴 끝: `{"type":"result","subtype":"success","is_error":false,"result":"..","total_cost_usd":..}` —
//!   `total_cost_usd` 는 누적이고, `--resume` 하면 앞 프로세스의 누적에서 이어 센다.
//! - `--include-partial-messages` 면 `stream_event` 의 `content_block_delta.text_delta` 로 글자가 흘러온다.
//! - 2.1.355 (fixtures/claude_usage*.jsonl): `result` 의 `modelUsage` 는 `--resume` 한 프로세스에서도 세션의 누적이고, `model_usage_since_last_result` 만 그 턴의 몫이다.
//! - `{"type":"control_request","request_id":R,"request":{"subtype":"get_context_usage"}}` 를 보내면 모델을 부르지 않고
//!   `control_response` 로 문맥의 크기 · 한도 · 항목(`categories`) · 메시지 구성(`messageBreakdown`)이 온다.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_config::Config;
use tting_task_manager_runtime::PluginServer;

use crate::files::Image;
use crate::tokens::{Context, Spent};

pub(crate) const APP_SERVER: &str = "tting-task-manager";
pub(crate) const MEMORY_SERVER: &str = "tting-task-manager-memory";

/// 자동 허락 도구 목록 (`--allowedTools`). tting-task-manager 서버 도구는 서버 단위로 허락하고 ASK 규칙이 위에서 가로챈다.
pub(crate) fn allowed_tools(plugins: &[PluginServer]) -> Vec<String> {
    let mut v = vec![
        format!("mcp__{APP_SERVER}"),
        format!("mcp__{MEMORY_SERVER}"),
        format!("mcp__{}", tting_task_manager_slack::MCP_NAME),
        format!("mcp__{}", tting_task_manager_figma::MCP_NAME),
    ];
    v.extend(plugins.iter().map(|p| format!("mcp__{}", p.server_name())));
    v.extend(
        [
            "ToolSearch",
            "Read",
            "Grep",
            "Glob",
            "WebSearch",
            "TodoWrite",
        ]
        .map(String::from),
    );
    v
}

/// 설정의 도구 규칙(`work.<영역>.ask|deny`)이 이 도구를 가리키는지. `mcp__tting-task-manager` 처럼 서버 이름이면 그 서버 도구 전부.
pub(crate) fn tool_matches(rules: &[String], tool: &str) -> bool {
    rules
        .iter()
        .any(|r| r == tool || tool.starts_with(&format!("{r}__")))
}

#[derive(Debug, Clone)]
pub(crate) struct SpawnSpec {
    pub model: String,
    pub claude_session_id: String,
    pub resume: bool,
    pub mcp_config_path: String,
    pub rules: Option<String>,
    /// `--effort` (비우면 엔진 기본)
    pub effort: Option<String>,
    /// 설정이 더하는 승인 · 막기 도구
    pub ask: Vec<String>,
    pub deny: Vec<String>,
    pub plugins: Vec<PluginServer>,
}

/// `claude -p` 실행 인자.
pub(crate) fn chat_args(s: &SpawnSpec) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
    ]
    .map(String::from)
    .to_vec();
    let effort = s.effort.as_deref().unwrap_or_default();
    let model = tting_task_manager_model::claude_model_args(&s.model, effort);
    a.extend(model.into_iter().map(String::from));
    // ask 규칙은 allow 보다 앞선다 — 사용자의 ~/.claude 허락 규칙이 있어도 카드로 온다
    let mut ask = crate::approvals::ask_rules();
    ask.extend(crate::approvals::plugin_ask_rules(&s.plugins));
    ask.extend(s.ask.iter().cloned());
    a.extend([
        "--settings".into(),
        json!({"permissions": {"ask": ask}}).to_string(),
    ]);
    a.extend(["--mcp-config".into(), s.mcp_config_path.clone()]);
    a.extend(["--allowedTools".into(), allowed_tools(&s.plugins).join(",")]);
    if !s.deny.is_empty() {
        a.extend(["--disallowedTools".into(), s.deny.join(",")]);
    }
    if let Some(r) = s.rules.as_ref().filter(|r| !r.trim().is_empty()) {
        a.extend(["--append-system-prompt".into(), r.clone()]);
    }
    a.extend(["--system-prompt-snapshot".into(), "off".into()]);
    if s.resume {
        a.extend(["--resume".into(), s.claude_session_id.clone()]);
    } else {
        a.extend(["--session-id".into(), s.claude_session_id.clone()]);
    }
    a
}

/// 세션에 싣는 MCP 서버 하나. 헤더는 `x-tting-task-manager-session` 같은 누가 부르는지다.
pub(crate) struct Server {
    pub name: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

/// Slack · Figma 는 연결했을 때만, 플러그인은 켜져 있고 도구를 낼 때만 싣는다. 도구가 많으면 모델이 읽을 것이 는다.
pub(crate) fn servers(
    cfg: &Config,
    headers: &[(String, String)],
    plugins: &[PluginServer],
) -> Vec<Server> {
    let app = cfg.ports.app_url();
    let on_app = |name: &str, path: &str| Server {
        name: name.to_string(),
        url: format!("{app}{path}"),
        headers: headers.to_vec(),
    };
    let mut out = vec![
        on_app(APP_SERVER, "/mcp"),
        Server {
            name: MEMORY_SERVER.into(),
            url: cfg.ports.memory_mcp_url(),
            headers: vec![],
        },
    ];
    if tting_task_manager_slack::connected(cfg) {
        out.push(on_app(
            tting_task_manager_slack::MCP_NAME,
            tting_task_manager_slack::MCP_PATH,
        ));
    }
    if tting_task_manager_figma::connected(cfg) {
        out.push(on_app(
            tting_task_manager_figma::MCP_NAME,
            tting_task_manager_figma::MCP_PATH,
        ));
    }
    out.extend(plugins.iter().map(|p| on_app(&p.server_name(), &p.path())));
    out
}

/// `--mcp-config` 파일 내용. 헤더는 이 임시 파일에만 둔다.
pub(crate) fn mcp_config(servers: &[Server]) -> Value {
    let of = |s: &Server| {
        let h: serde_json::Map<String, Value> = s
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        json!({"type": "http", "url": s.url, "headers": h})
    };
    let all: serde_json::Map<String, Value> = servers
        .iter()
        .map(|s| (s.name.to_string(), of(s)))
        .collect();
    json!({"mcpServers": all})
}

/// 그림이 있으면 `content` 는 블록 배열(그림 먼저)이다.
pub(crate) fn user_line(text: &str, images: &[Image]) -> String {
    let content = if images.is_empty() {
        json!(text)
    } else {
        let mut blocks: Vec<Value> = images
            .iter()
            .map(|i| json!({"type": "image", "source": {"type": "base64", "media_type": i.mime, "data": i.data}}))
            .collect();
        blocks.push(json!({"type": "text", "text": text}));
        json!(blocks)
    };
    json!({"type": "user", "message": {"role": "user", "content": content}}).to_string()
}

pub(crate) fn permission_response(request_id: &str, allow: bool, input: &Value) -> String {
    let resp = if allow {
        json!({"behavior": "allow", "updatedInput": input})
    } else {
        json!({"behavior": "deny", "message": "The user denied this tool call"})
    };
    json!({"type": "control_response", "response": {"subtype": "success", "request_id": request_id, "response": resp}}).to_string()
}

pub(crate) fn context_request(request_id: &str) -> String {
    json!({"type": "control_request", "request_id": request_id, "request": {"subtype": "get_context_usage"}}).to_string()
}

pub(crate) fn control_error(request_id: &str, msg: &str) -> String {
    json!({"type": "control_response", "response": {"subtype": "error", "request_id": request_id, "error": msg}}).to_string()
}

/// 하던 턴을 끊는다. CLI 는 그때까지의 비용이 든 `result` 를 낸다.
pub(crate) fn interrupt() -> String {
    json!({"type": "control_request", "request_id": "interrupt", "request": {"subtype": "interrupt"}}).to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Parsed {
    Init {
        session_id: String,
    },
    TextDelta {
        text: String,
    },
    AssistantText {
        text: String,
        parent: Option<String>,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
        parent: Option<String>,
    },
    ToolResult {
        id: String,
        name: String,
        is_error: bool,
        text: String,
        parent: Option<String>,
        background: bool,
    },
    Permission {
        request_id: String,
        tool: String,
        input: Value,
        description: Option<String>,
    },
    OtherControl {
        request_id: String,
        subtype: String,
    },
    /// 배경 서브에이전트 완료 알림 → 같은 id 로 tool_result 한 번 더.
    TaskDone {
        id: String,
        parent: Option<String>,
        is_error: bool,
    },
    Result {
        text: String,
        total_cost_usd: f64,
        turn_cost_usd: Option<f64>,
        is_error: bool,
        subtype: Option<String>,
        spent: Spent,
    },
    Context {
        context: Context,
    },
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct StreamParser {
    names: HashMap<String, String>,
    parents: HashMap<String, Option<String>>,
    wants_background: HashSet<String>,
    /// 실행 중인 배경 서브에이전트 (`Running.background`).
    pub background: HashMap<String, Option<String>>,
}

fn parent_of(v: &Value) -> Option<String> {
    v.get("parent_tool_use_id")
        .and_then(Value::as_str)
        .map(String::from)
}

pub(crate) fn content_text(c: &Value) -> String {
    match c {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

impl StreamParser {
    pub(crate) fn feed(&mut self, line: &str) -> Vec<Parsed> {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
            return vec![];
        };
        self.feed_value(&v)
    }

    fn feed_value(&mut self, v: &Value) -> Vec<Parsed> {
        let mut out = Vec::new();
        match v.get("type").and_then(Value::as_str).unwrap_or("") {
            "system" => match v.get("subtype").and_then(Value::as_str) {
                Some("init") => {
                    if let Some(s) = v.get("session_id").and_then(Value::as_str) {
                        out.push(Parsed::Init {
                            session_id: s.into(),
                        });
                    }
                }
                Some("task_notification") => {
                    let id = v
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .map(String::from)
                        .filter(|id| self.background.contains_key(id))
                        .or_else(|| {
                            (self.background.len() == 1)
                                .then(|| self.background.keys().next().cloned())
                                .flatten()
                        });
                    if let Some(id) = id {
                        let parent = self.background.remove(&id).flatten();
                        let status = v
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("completed");
                        out.push(Parsed::TaskDone {
                            id,
                            parent,
                            is_error: !matches!(status, "completed" | "success"),
                        });
                    }
                }
                _ => {}
            },
            "stream_event" => {
                if parent_of(v).is_none() {
                    let ev = &v["event"];
                    if ev.get("type").and_then(Value::as_str) == Some("content_block_delta")
                        && ev.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta")
                        && let Some(t) = ev.pointer("/delta/text").and_then(Value::as_str)
                    {
                        out.push(Parsed::TextDelta { text: t.into() });
                    }
                }
            }
            "assistant" => {
                let parent = parent_of(v);
                for b in v
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    match b.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let t = b.get("text").and_then(Value::as_str).unwrap_or("");
                            if !t.trim().is_empty() {
                                out.push(Parsed::AssistantText {
                                    text: t.into(),
                                    parent: parent.clone(),
                                });
                            }
                        }
                        Some("tool_use") => {
                            let id = b
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let name = b
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let input = b.get("input").cloned().unwrap_or(json!({}));
                            if matches!(name.as_str(), "Agent" | "Task")
                                && input.get("run_in_background").and_then(Value::as_bool)
                                    == Some(true)
                            {
                                self.wants_background.insert(id.clone());
                            }
                            self.names.insert(id.clone(), name.clone());
                            self.parents.insert(id.clone(), parent.clone());
                            out.push(Parsed::ToolUse {
                                id,
                                name,
                                input,
                                parent: parent.clone(),
                            });
                        }
                        _ => {}
                    }
                }
            }
            "user" => {
                let parent = parent_of(v);
                for b in v
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if b.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let id = b
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let is_error = b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                    let background = !is_error && self.wants_background.remove(&id);
                    let p = self.parents.get(&id).cloned().unwrap_or(parent.clone());
                    if background {
                        self.background.insert(id.clone(), p.clone());
                    }
                    out.push(Parsed::ToolResult {
                        name: self.names.get(&id).cloned().unwrap_or_default(),
                        id,
                        is_error,
                        text: content_text(b.get("content").unwrap_or(&Value::Null)),
                        parent: p,
                        background,
                    });
                }
            }
            "control_request" => {
                let rid = v
                    .get("request_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let r = &v["request"];
                let sub = r
                    .get("subtype")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if sub == "can_use_tool" {
                    out.push(Parsed::Permission {
                        request_id: rid,
                        tool: r
                            .get("tool_name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .into(),
                        input: r.get("input").cloned().unwrap_or(json!({})),
                        description: r
                            .get("description")
                            .and_then(Value::as_str)
                            .map(String::from),
                    });
                } else {
                    out.push(Parsed::OtherControl {
                        request_id: rid,
                        subtype: sub,
                    });
                }
            }
            "result" => out.push(Parsed::Result {
                text: v.get("result").and_then(Value::as_str).unwrap_or("").into(),
                total_cost_usd: v
                    .get("total_cost_usd")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
                turn_cost_usd: v
                    .get("model_usage_since_last_result")
                    .and_then(Value::as_object)
                    .map(|by| by.values().filter_map(|u| u.get("costUSD")?.as_f64()).sum()),
                is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                subtype: v.get("subtype").and_then(Value::as_str).map(String::from),
                spent: Spent::of_models(&v["model_usage_since_last_result"]),
            }),
            "control_response" => {
                if let Some(context) = Context::of_claude(&v["response"]["response"]) {
                    out.push(Parsed::Context { context });
                }
            }
            _ => {}
        }
        out
    }
}

/// 도구 단계 한 줄 요약. DB 에는 이것만 남긴다.
pub(crate) fn step_line(name: &str, input: &Value) -> String {
    let key = [
        "command",
        "file_path",
        "path",
        "pattern",
        "url",
        "query",
        "description",
        "prompt",
        "ref",
        "title",
    ]
    .iter()
    .find_map(|k| input.get(*k).and_then(Value::as_str));
    let detail = match key {
        Some(s) => s.to_string(),
        None => crate::loop_guard::stable_json(input),
    };
    tting_task_manager_scrub::scrubbed_line(&format!("{name}: {detail}"), 200)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<Parsed> {
        let text = std::fs::read_to_string(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let mut p = StreamParser::default();
        text.lines().flat_map(|l| p.feed(l)).collect()
    }

    #[test]
    fn ask_allow_transcript() {
        let ev = fixture("claude_ask_allow.jsonl");
        assert!(
            matches!(&ev[0], Parsed::Init { session_id } if session_id.starts_with("ba1e18f0"))
        );
        let perm = ev.iter().find_map(|e| match e {
            Parsed::Permission {
                tool,
                input,
                request_id,
                ..
            } => Some((tool.clone(), input.clone(), request_id.clone())),
            _ => None,
        });
        let (tool, input, rid) = perm.unwrap();
        assert_eq!(tool, "Bash");
        assert_eq!(input["command"], "echo hi-tting");
        assert_eq!(rid, "45f005e4-8027-4d08-bd52-866d3cf0f79b");
        assert!(
            ev.iter()
                .any(|e| matches!(e, Parsed::ToolUse { name, parent: None, .. } if name == "Bash"))
        );
        assert!(ev.iter().any(|e| matches!(e, Parsed::ToolResult { name, is_error: false, text, .. } if name == "Bash" && text == "hi-tting")));
        let deltas: String = ev
            .iter()
            .filter_map(|e| {
                if let Parsed::TextDelta { text } = e {
                    Some(text.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(deltas, "hi-tting");
        match ev.last().unwrap() {
            Parsed::Result {
                text,
                total_cost_usd,
                is_error,
                subtype,
                ..
            } => {
                assert_eq!(text, "hi-tting");
                assert!(*total_cost_usd > 0.0);
                assert!(!is_error);
                assert_eq!(subtype.as_deref(), Some("success"));
            }
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn deny_shows_error_result() {
        let ev = fixture("claude_resume_deny.jsonl");
        assert!(ev.iter().any(|e| matches!(e, Parsed::ToolResult { is_error: true, text, .. } if text == "user denied")));
        assert!(
            ev.iter()
                .any(|e| matches!(e, Parsed::AssistantText { text, .. } if text == "DENIED"))
        );
    }

    #[test]
    fn two_turns_cost_is_cumulative() {
        let (costs, turns): (Vec<f64>, Vec<f64>) = fixture("claude_two_turns.jsonl")
            .into_iter()
            .filter_map(|e| {
                if let Parsed::Result {
                    total_cost_usd,
                    turn_cost_usd,
                    ..
                } = e
                {
                    Some((total_cost_usd, turn_cost_usd.unwrap()))
                } else {
                    None
                }
            })
            .unzip();
        assert_eq!(costs.len(), 2);
        assert!((turns[0] + turns[1] - costs[1]).abs() < 1e-9);
        assert!(costs[1] > costs[0]);
    }

    fn turn_ends(name: &str) -> Vec<(Spent, Value)> {
        let text = std::fs::read_to_string(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        let results = lines.filter(|v: &Value| v["type"] == "result");
        fixture(name)
            .into_iter()
            .filter_map(|e| match e {
                Parsed::Result { spent, .. } => Some(spent),
                _ => None,
            })
            .zip(results)
            .collect()
    }

    #[test]
    fn each_result_carries_what_its_turn_spent() {
        let ends = turn_ends("claude_usage.jsonl");
        let want = [
            Spent {
                input: 4,
                output: 174,
                cache_write: 19321,
                cache_read: 43165,
            },
            Spent {
                input: 2,
                output: 4,
                cache_write: 40,
                cache_read: 31346,
            },
        ];
        assert_eq!(ends.iter().map(|e| e.0).collect::<Vec<_>>(), want);
        let total = Spent::of_models(&ends[1].1["modelUsage"]);
        assert_eq!(total.output, want[0].output + want[1].output);
        assert_eq!(total.cache_read, want[0].cache_read + want[1].cache_read);
    }

    /// `--resume` 한 프로세스의 `modelUsage` 는 앞 프로세스의 것까지 든 누적이다: 턴의 몫은 `model_usage_since_last_result` 로만 안다.
    #[test]
    fn a_resumed_process_reports_the_turn_apart_from_the_session_total() {
        let ends = turn_ends("claude_usage_resumed.jsonl");
        let (spent, line) = &ends[0];
        let want = Spent {
            input: 2,
            output: 3,
            cache_write: 40,
            cache_read: 31386,
        };
        assert_eq!(*spent, want);
        let total = Spent::of_models(&line["modelUsage"]);
        assert_eq!((total.output, total.cache_read), (181, 105_897));
    }

    #[test]
    fn context_usage_answer_is_read_and_other_answers_are_not() {
        let ev = fixture("claude_usage.jsonl");
        let sizes: Vec<i64> = ev
            .iter()
            .filter_map(|e| match e {
                Parsed::Context { context } => Some(context.tokens),
                _ => None,
            })
            .collect();
        assert_eq!(sizes, [31_348, 31_388]);
        let mut p = StreamParser::default();
        let allow = permission_response("r1", true, &json!({}));
        assert_eq!(p.feed(&allow), vec![]);
        let asked: Value = serde_json::from_str(&context_request("c1")).unwrap();
        assert_eq!(asked["request"]["subtype"], "get_context_usage");
    }

    #[test]
    fn background_agent_and_notification() {
        let mut p = StreamParser::default();
        p.feed(r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Agent","input":{"prompt":"x","run_in_background":true}}]},"parent_tool_use_id":null}"#);
        let r = p.feed(r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"started","is_error":false}]},"parent_tool_use_id":null}"#);
        assert!(matches!(
            &r[0],
            Parsed::ToolResult {
                background: true,
                ..
            }
        ));
        assert_eq!(p.background.len(), 1);
        let d = p.feed(r#"{"type":"system","subtype":"task_notification","task_id":"abc","status":"completed"}"#);
        assert!(matches!(&d[0], Parsed::TaskDone { id, is_error: false, .. } if id == "t1"));
        assert!(p.background.is_empty());
    }

    #[test]
    fn args_and_asks() {
        let a = chat_args(&SpawnSpec {
            model: "claude-haiku-5-5".into(),
            claude_session_id: "u".into(),
            resume: true,
            mcp_config_path: "/tmp/x.json".into(),
            rules: Some("R".into()),
            effort: None,
            ask: vec![],
            deny: vec![],
            plugins: vec![],
        });
        let s = a.join(" ");
        assert!(!s.contains("--effort") && !s.contains("--disallowedTools"));
        let b = chat_args(&SpawnSpec {
            model: "claude-haiku-5-5".into(),
            claude_session_id: "u".into(),
            resume: false,
            mcp_config_path: "/tmp/x.json".into(),
            rules: None,
            effort: Some("high".into()),
            ask: vec!["Bash".into()],
            deny: vec!["WebFetch".into(), "Write".into()],
            plugins: vec![],
        })
        .join(" ");
        assert!(b.contains("--effort high"));
        assert!(b.contains("--disallowedTools WebFetch,Write"));
        assert!(b.contains(r#""Bash"]"#), "ask 규칙에 더해짐: {b}");
        assert!(tool_matches(
            &["mcp__tting-task-manager".into()],
            "mcp__tting-task-manager__report"
        ));
        assert!(!tool_matches(
            &["mcp__tting-task-manager".into()],
            "mcp__tting-task-manager-memory__search"
        ));
        assert!(
            tool_matches(&["Bash".into()], "Bash") && !tool_matches(&["Bash".into()], "BashOutput")
        );
        assert!(s.contains("--permission-prompt-tool stdio"));
        assert!(s.contains("--resume u"));
        assert!(s.contains("--system-prompt-snapshot off"));
        assert!(s.contains("mcp__tting-task-manager__queue_output"));
        let r: Value =
            serde_json::from_str(&permission_response("r1", true, &json!({"a": 1}))).unwrap();
        assert_eq!(r["response"]["response"]["updatedInput"]["a"], 1);
    }
}
