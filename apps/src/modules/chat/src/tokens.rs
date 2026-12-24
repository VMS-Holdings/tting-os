//! 세션이 쓴 토큰과 문맥. 턴마다 엔진이 알려 준 양을 더하고, 턴이 끊겼거나 앱이 세지 않은 세션은 Claude 기록 파일에 쌓인 것으로 맞춘다.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;

use crate::store::{self, Session};
use crate::trace;

const TOP_TOOLS: usize = 4;
const ASSISTANT_LINE: &str = r#""type":"assistant""#;

/// 쓴 토큰. `input` 은 캐시 밖에서 새로 읽힌 입력이다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spent {
    pub input: i64,
    pub output: i64,
    pub cache_write: i64,
    pub cache_read: i64,
}

fn count(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0).max(0)
}

impl Spent {
    fn add(&mut self, o: Spent) {
        self.input += o.input;
        self.output += o.output;
        self.cache_write += o.cache_write;
        self.cache_read += o.cache_read;
    }

    fn at_least(self, o: Spent) -> Self {
        Self {
            input: self.input.max(o.input),
            output: self.output.max(o.output),
            cache_write: self.cache_write.max(o.cache_write),
            cache_read: self.cache_read.max(o.cache_read),
        }
    }

    /// Claude `result` 의 `modelUsage` 모양(모델마다 한 칸)을 모두 더한다.
    pub(crate) fn of_models(usage: &Value) -> Self {
        let mut sum = Self::default();
        for u in usage.as_object().into_iter().flat_map(|m| m.values()) {
            sum.add(Self {
                input: count(u, "inputTokens"),
                output: count(u, "outputTokens"),
                cache_write: count(u, "cacheCreationInputTokens"),
                cache_read: count(u, "cacheReadInputTokens"),
            });
        }
        sum
    }

    /// Antigravity `session/prompt` 응답의 `usage`. `inputTokens` 는 캐시에서 읽은 것을 뺀 값이다.
    pub(crate) fn of_acp(usage: &Value) -> Self {
        Self {
            input: count(usage, "inputTokens"),
            output: count(usage, "outputTokens"),
            cache_write: count(usage, "cachedWriteTokens"),
            cache_read: count(usage, "cachedReadTokens"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub tokens: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageParts {
    pub user: i64,
    pub assistant: i64,
    pub tool_calls: i64,
    pub tool_results: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolPart {
    pub name: String,
    pub tokens: i64,
}

/// 문맥이 무엇으로 찼는가 (Claude 만 알려 준다). `used` 의 `id` 는 CLI 의 항목 이름, `buffer` 는 자동 요약에 남겨 두는 자리다.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContextParts {
    pub used: Vec<Part>,
    pub buffer: i64,
    pub free: i64,
    pub messages: MessageParts,
    pub tools: Vec<ToolPart>,
}

/// 마지막으로 잰 문맥. 한도를 모르는 세션(기록 파일로만 센 것)은 `max` 가 없다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Context {
    pub tokens: i64,
    pub max: Option<i64>,
    pub parts: Option<ContextParts>,
}

impl Context {
    /// Claude `get_context_usage` 의 응답. 아직 문맥에 올리지 않은 항목(`deferred`)은 뺀다. 응답이 아니면 `None`.
    pub(crate) fn of_claude(usage: &Value) -> Option<Self> {
        let categories = usage.get("categories")?.as_array()?;
        let mut parts = ContextParts::default();
        for c in categories {
            let tokens = count(c, "tokens");
            match c.get("kind").and_then(Value::as_str) {
                Some("used") if tokens > 0 => parts.used.push(Part {
                    id: c.get("id").and_then(Value::as_str)?.to_owned(),
                    name: c
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    tokens,
                }),
                Some("buffer") => parts.buffer += tokens,
                Some("free") => parts.free += tokens,
                _ => {}
            }
        }
        let by = &usage["messageBreakdown"];
        parts.messages = MessageParts {
            user: count(by, "userMessageTokens"),
            assistant: count(by, "assistantMessageTokens"),
            tool_calls: count(by, "toolCallTokens"),
            tool_results: count(by, "toolResultTokens"),
        };
        let tools = by["toolCallsByType"].as_array().into_iter().flatten();
        parts.tools = tools
            .filter_map(|t| {
                Some(ToolPart {
                    name: t.get("name").and_then(Value::as_str)?.to_owned(),
                    tokens: count(t, "callTokens") + count(t, "resultTokens"),
                })
            })
            .filter(|t| t.tokens > 0)
            .collect();
        parts.tools.sort_by_key(|t| std::cmp::Reverse(t.tokens));
        parts.tools.truncate(TOP_TOOLS);
        Some(Self {
            tokens: count(usage, "totalTokens"),
            max: usage.get("maxTokens").and_then(Value::as_i64),
            parts: Some(parts),
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counted {
    pub spent: Spent,
    /// 마지막 답을 만들 때 모델이 읽은 양
    pub context: Option<i64>,
}

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "isSidechain", default)]
    sidechain: bool,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: i64,
    #[serde(default)]
    output_tokens: i64,
    #[serde(default)]
    cache_creation_input_tokens: i64,
    #[serde(default)]
    cache_read_input_tokens: i64,
}

/// 세션 기록(과 하위 에이전트 기록)의 답마다 `usage` 를 더한다. 답 하나가 여러 줄로 나뉘어 같은 `usage` 를 되풀이하므로 답 id 마다 한 번만 센다.
pub(crate) fn count_transcripts(root: &Path, claude_session_id: &str) -> Counted {
    let mut answers: HashMap<String, Spent> = HashMap::new();
    let mut context = None;
    for (i, path) in trace::transcript_files(root, claude_session_id)
        .iter()
        .enumerate()
    {
        let Ok(file) = std::fs::File::open(path) else {
            continue;
        };
        for line in BufReader::new(file).lines().map_while(Result::ok) {
            if !line.contains(ASSISTANT_LINE) {
                continue;
            }
            let Ok(l) = serde_json::from_str::<Line>(&line) else {
                continue;
            };
            let Some((id, u)) = l.message.and_then(|m| Some((m.id?, m.usage?))) else {
                continue;
            };
            // 첫 파일이 세션 자신의 기록이다
            if i == 0 && !l.sidechain {
                context = Some(
                    u.input_tokens + u.cache_creation_input_tokens + u.cache_read_input_tokens,
                );
            }
            answers.insert(
                id,
                Spent {
                    input: u.input_tokens,
                    output: u.output_tokens,
                    cache_write: u.cache_creation_input_tokens,
                    cache_read: u.cache_read_input_tokens,
                },
            );
        }
    }
    let mut spent = Spent::default();
    answers.into_values().for_each(|s| spent.add(s));
    Counted { spent, context }
}

/// 세션 기록의 마지막 `cost-state` 줄과, 그 기록에 쌓인 토큰.
/// 토큰은 `cost-state` 의 누적과 답마다 센 것 가운데 큰 쪽이다: 갑자기 죽은 CLI 는 `cost-state` 를 남기지 못한다.
pub(crate) async fn read_record(claude_session_id: String) -> AppResult<(Option<Value>, Counted)> {
    let read = move || {
        let root = trace::projects_dir();
        let last = trace::last_cost(&root, &claude_session_id);
        let mut counted = count_transcripts(&root, &claude_session_id);
        let noted = last.as_ref().map(|c| Spent::of_models(&c["modelUsage"]));
        counted.spent = counted.spent.at_least(noted.unwrap_or_default());
        (last, counted)
    };
    tokio::task::spawn_blocking(read)
        .await
        .map_err(AppError::internal)
}

/// 앱이 쓴 양을 적기 전에 있던 세션 · 터미널에서 돈 세션은 처음 볼 때 한 번 센다.
pub(crate) async fn counted_once(ctx: &Arc<Ctx>, s: Session) -> AppResult<Session> {
    let never = !s.tokens_settled && (s.engine_started || s.kind == "terminal");
    if !never || s.engine() != Engine::Claude || crate::engine(ctx).get(&s.id).is_some() {
        return Ok(s);
    }
    let (_, counted) = read_record(s.claude_session_id.clone()).await?;
    let pool = ctx.app_sqlite()?;
    store::settle_tokens(pool, &s.id, counted).await?;
    store::get(pool, &s.id).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fixture(name: &str) -> Vec<Value> {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn context_responses(name: &str) -> Vec<Context> {
        fixture(name)
            .iter()
            .filter(|v| v["type"] == "control_response")
            .filter_map(|v| Context::of_claude(&v["response"]["response"]))
            .collect()
    }

    /// 실제 CLI 2.1.355 의 응답: 쓴 항목의 합이 문맥 크기이고, 미룬 도구는 들어 있지 않다.
    #[test]
    fn context_usage_keeps_what_is_in_the_context() {
        let all = context_responses("claude_usage.jsonl");
        assert_eq!(all.len(), 2);
        let c = &all[0];
        let parts = c.parts.as_ref().unwrap();
        assert_eq!((c.tokens, c.max), (31_348, Some(1_000_000)));
        assert_eq!(parts.used.iter().map(|p| p.tokens).sum::<i64>(), c.tokens);
        assert!(parts.used.iter().all(|p| !p.id.ends_with("_deferred")));
        assert_eq!(
            (parts.buffer, parts.free),
            (33_000, 1_000_000 - 33_000 - c.tokens)
        );
        assert_eq!(
            parts.messages,
            MessageParts {
                user: 19,
                assistant: 337,
                tool_calls: 44,
                tool_results: 27
            }
        );
        assert_eq!(
            parts.tools,
            vec![ToolPart {
                name: "Bash".into(),
                tokens: 71
            }]
        );
    }

    #[test]
    fn mcp_server_instructions_are_a_part_of_their_own() {
        let c = &context_responses("claude_usage_mcp.jsonl")[0];
        let parts = c.parts.as_ref().unwrap();
        let of = |id: &str| parts.used.iter().find(|p| p.id == id).map(|p| p.tokens);
        assert_eq!(of("mcp_instructions"), Some(47));
        assert_eq!(parts.used.iter().map(|p| p.tokens).sum::<i64>(), c.tokens);
        let names: Vec<&str> = parts.tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["ToolSearch", "mcp__probe__lookup_row"]);
    }

    #[test]
    fn other_answers_are_not_a_context() {
        assert_eq!(Context::of_claude(&json!({"behavior": "allow"})), None);
        assert_eq!(Context::of_claude(&Value::Null), None);
    }

    #[test]
    fn usage_of_every_model_is_added() {
        let u = json!({
            "a": {"inputTokens": 4, "outputTokens": 174, "cacheReadInputTokens": 43165, "cacheCreationInputTokens": 19321},
            "b": {"inputTokens": 1, "outputTokens": 2, "cacheReadInputTokens": 3, "cacheCreationInputTokens": 4},
        });
        let want = Spent {
            input: 5,
            output: 176,
            cache_write: 19325,
            cache_read: 43168,
        };
        assert_eq!(Spent::of_models(&u), want);
        assert_eq!(Spent::of_models(&Value::Null), Spent::default());
    }

    /// 실제 CLI 2.1.355 가 남긴 기록(이어 띄운 것까지 두 프로세스, 세 턴): 답마다 센 것이 마지막 `cost-state` 의 누적과 같다.
    #[test]
    fn a_real_record_counts_the_same_as_its_last_cost_state() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("-w");
        std::fs::create_dir_all(&dir).unwrap();
        let from = format!(
            "{}/tests/fixtures/claude_record.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::copy(from, dir.join("sid.jsonl")).unwrap();
        let counted = count_transcripts(root.path(), "sid");
        let want = Spent {
            input: 8,
            output: 181,
            cache_write: 19_401,
            cache_read: 105_897,
        };
        assert_eq!(counted.spent, want);
        assert_eq!(counted.context, Some(2 + 40 + 31_386));
        let last = trace::last_cost(root.path(), "sid").unwrap();
        assert_eq!(Spent::of_models(&last["modelUsage"]), want);
        assert_eq!(want.at_least(Spent::default()), want);
    }

    fn answer(id: &str, usage: [i64; 4], sidechain: bool) -> String {
        json!({"type": "assistant", "isSidechain": sidechain, "message": {"id": id, "usage": {
            "input_tokens": usage[0], "output_tokens": usage[1],
            "cache_creation_input_tokens": usage[2], "cache_read_input_tokens": usage[3],
        }}})
        .to_string()
    }

    /// 답 하나가 여러 줄이어도 한 번, 하위 에이전트의 기록도 함께 센다. 문맥은 세션 자신의 마지막 답이 읽은 양이다.
    #[test]
    fn transcripts_are_counted_once_per_answer() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("-w-p");
        std::fs::create_dir_all(dir.join("sid/subagents")).unwrap();
        let main = [
            json!({"type": "user", "message": {"content": "hi"}}).to_string(),
            answer("m1", [2, 171, 19115, 12025], false),
            answer("m1", [2, 171, 19115, 12025], false),
            "not json".to_string(),
            json!({"type": "assistant", "message": {"content": []}}).to_string(),
            answer("m2", [2, 3, 206, 31140], false),
        ];
        std::fs::write(dir.join("sid.jsonl"), main.join("\n")).unwrap();
        std::fs::write(
            dir.join("sid/subagents/agent-1.jsonl"),
            answer("s1", [10, 20, 30, 40], true),
        )
        .unwrap();
        let c = count_transcripts(root.path(), "sid");
        let want = Spent {
            input: 14,
            output: 194,
            cache_write: 19351,
            cache_read: 43205,
        };
        assert_eq!(c.spent, want);
        assert_eq!(c.context, Some(2 + 206 + 31140));
        assert_eq!(count_transcripts(root.path(), "none"), Counted::default());
    }
}
