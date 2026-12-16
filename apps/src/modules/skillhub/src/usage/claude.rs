//! Claude 기록(`projects/**.jsonl`) 한 줄씩. 메시지 하나가 내용 블록마다 줄로 나뉘어 같은 `usage` 를 되풀이한다.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use memchr::memmem::Finder;
use serde::Deserialize;
use serde_json::value::RawValue;

use super::{Delta, Kind, LogFile, LogParser, Tokens, parse_time};

static ASSISTANT: LazyLock<Finder<'static>> =
    LazyLock::new(|| Finder::new(br#""type":"assistant""#));
static TOOL_RESULT: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"tool_result"));

const SKILL_TOOL: &str = "Skill";
const MCP_PREFIX: &str = "mcp__";
/// 서브에이전트 줄이 끼어들어도 같은 메시지를 알아보게, 최근 메시지 몇 개를 기억한다.
const RECENT_MESSAGES: usize = 16;
const PENDING_RESULTS: usize = 256;

#[derive(Deserialize)]
struct Line<'a> {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<String>,
    #[serde(borrow)]
    message: Option<Message<'a>>,
    #[serde(rename = "attributionSkill")]
    skill: Option<String>,
    #[serde(rename = "attributionMcpServer")]
    mcp_server: Option<String>,
}

#[derive(Deserialize)]
struct Message<'a> {
    id: Option<String>,
    usage: Option<Usage>,
    #[serde(borrow, default)]
    content: Blocks<'a>,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<i64>,
    output_tokens: Option<i64>,
    cache_creation_input_tokens: Option<i64>,
    cache_read_input_tokens: Option<i64>,
}

#[derive(Deserialize)]
struct Block<'a> {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    name: Option<String>,
    #[serde(borrow)]
    input: Option<&'a RawValue>,
    tool_use_id: Option<String>,
    #[serde(borrow)]
    content: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct SkillInput {
    skill: String,
}

/// `content` 는 블록 배열이거나(도구 호출 · 결과) 그냥 글이다. 글이면 볼 것이 없다.
#[derive(Default)]
struct Blocks<'a>(Vec<Block<'a>>);

impl<'de: 'a, 'a> Deserialize<'de> for Blocks<'a> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<'a>(std::marker::PhantomData<&'a ()>);
        impl<'de: 'a, 'a> serde::de::Visitor<'de> for V<'a> {
            type Value = Blocks<'a>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("content blocks or text")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut blocks = Vec::new();
                while let Some(b) = seq.next_element()? {
                    blocks.push(b);
                }
                Ok(Blocks(blocks))
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(Blocks::default())
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(Blocks::default())
            }
        }
        d.deserialize_any(V(std::marker::PhantomData))
    }
}

struct Seen {
    id: String,
    skill: bool,
    mcp: bool,
}

struct Call {
    server: String,
    tool: String,
    at: DateTime<Utc>,
}

pub(crate) struct ClaudeLog {
    recent: VecDeque<Seen>,
    tool_ids: VecDeque<String>,
    pending: HashMap<String, Call>,
}

pub(crate) fn parser(file: &LogFile<'_>) -> Box<dyn LogParser> {
    let recent = file
        .carry
        .unwrap_or_default()
        .split(',')
        .filter(|id| !id.is_empty())
        .map(|id| Seen {
            id: id.to_string(),
            skill: true,
            mcp: true,
        })
        .collect();
    Box::new(ClaudeLog {
        recent,
        tool_ids: VecDeque::new(),
        pending: HashMap::new(),
    })
}

/// `Skill` 도구에는 `/이름` 으로도 넘어온다.
fn skill_id(raw: &str) -> &str {
    raw.trim().trim_start_matches('/')
}

/// 문자열이면 글자 수, 블록 배열이면 `text` 블록의 글자 수 합. 그림은 세지 않는다.
fn result_chars(content: &RawValue) -> usize {
    match serde_json::from_str::<serde_json::Value>(content.get()) {
        Ok(serde_json::Value::String(s)) => s.chars().count(),
        Ok(serde_json::Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .map(|t| t.chars().count())
            .sum(),
        _ => 0,
    }
}

impl ClaudeLog {
    fn seen(&mut self, id: &str) -> &mut Seen {
        if let Some(i) = self.recent.iter().position(|s| s.id == id) {
            return &mut self.recent[i];
        }
        if self.recent.len() >= RECENT_MESSAGES {
            self.recent.pop_front();
        }
        self.recent.push_back(Seen {
            id: id.to_string(),
            skill: false,
            mcp: false,
        });
        self.recent.back_mut().expect("just pushed")
    }

    fn first_time(&mut self, tool_id: Option<&str>) -> bool {
        let Some(id) = tool_id else { return true };
        if self.tool_ids.iter().any(|t| t == id) {
            return false;
        }
        if self.tool_ids.len() >= RECENT_MESSAGES * 4 {
            self.tool_ids.pop_front();
        }
        self.tool_ids.push_back(id.to_string());
        true
    }

    fn assistant(&mut self, line: Line<'_>, out: &mut Delta) {
        let (Some(msg), Some(at)) = (line.message, line.timestamp.as_deref().and_then(parse_time))
        else {
            return;
        };
        for b in msg
            .content
            .0
            .iter()
            .filter(|b| b.kind.as_deref() == Some("tool_use"))
        {
            let Some(name) = b.name.as_deref() else {
                continue;
            };
            if !self.first_time(b.id.as_deref()) {
                continue;
            }
            if name == SKILL_TOOL {
                let input = b
                    .input
                    .and_then(|raw| serde_json::from_str::<SkillInput>(raw.get()).ok());
                if let Some(i) = input {
                    out.call(Kind::Skill, skill_id(&i.skill), "", at);
                }
            } else if let Some((server, tool)) = name
                .strip_prefix(MCP_PREFIX)
                .and_then(|rest| rest.split_once("__"))
            {
                out.call(Kind::Mcp, server, tool, at);
                if let Some(id) = &b.id {
                    if self.pending.len() >= PENDING_RESULTS {
                        self.pending.clear();
                    }
                    let (server, tool) = (server.to_string(), tool.to_string());
                    self.pending.insert(id.clone(), Call { server, tool, at });
                }
            }
        }
        let (Some(id), Some(u)) = (msg.id, msg.usage) else {
            return;
        };
        let tokens = Tokens {
            input: u.input_tokens.unwrap_or(0),
            output: u.output_tokens.unwrap_or(0),
            cache_write: u.cache_creation_input_tokens.unwrap_or(0),
            cache_read: u.cache_read_input_tokens.unwrap_or(0),
        };
        if let Some(skill) = line.skill.filter(|_| !self.seen(&id).skill) {
            self.seen(&id).skill = true;
            out.tokens(Kind::Skill, skill_id(&skill), at, tokens);
        }
        if let Some(shown) = line.mcp_server.filter(|_| !self.seen(&id).mcp) {
            self.seen(&id).mcp = true;
            let server = out.server(&shown);
            out.tokens(Kind::Mcp, &server, at, tokens);
        }
    }

    fn results(&mut self, line: Line<'_>, out: &mut Delta) {
        let Some(msg) = line.message else { return };
        for b in msg
            .content
            .0
            .iter()
            .filter(|b| b.kind.as_deref() == Some("tool_result"))
        {
            let call = b
                .tool_use_id
                .as_deref()
                .and_then(|id| self.pending.remove(id));
            if let (Some(call), Some(content)) = (call, b.content) {
                out.result(&call.server, &call.tool, call.at, result_chars(content));
            }
        }
    }
}

impl LogParser for ClaudeLog {
    fn line(&mut self, line: &[u8], out: &mut Delta) {
        let assistant = ASSISTANT.find(line).is_some();
        // 도구 결과 줄은 크다. 기다리는 MCP 호출의 id 가 든 줄만 푼다.
        let awaited = !assistant
            && !self.pending.is_empty()
            && TOOL_RESULT.find(line).is_some()
            && self
                .pending
                .keys()
                .any(|id| memchr::memmem::find(line, id.as_bytes()).is_some());
        if !assistant && !awaited {
            return;
        }
        let Ok(parsed) = serde_json::from_slice::<Line<'_>>(line) else {
            return;
        };
        match parsed.kind.as_deref() {
            Some("assistant") => self.assistant(parsed, out),
            Some("user") => self.results(parsed, out),
            _ => {}
        }
    }

    fn carry(&self) -> Option<String> {
        let ids: Vec<&str> = self.recent.iter().map(|s| s.id.as_str()).collect();
        (!ids.is_empty()).then(|| ids.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(p: &mut dyn LogParser, lines: &[&str]) -> Delta {
        let mut out = Delta::default();
        for l in lines {
            p.line(l.as_bytes(), &mut out);
        }
        out
    }

    fn file() -> LogFile<'static> {
        LogFile {
            path: std::path::Path::new("s.jsonl"),
            modified: Utc::now(),
            carry: None,
        }
    }

    const USAGE: &str = r#""usage":{"input_tokens":3,"output_tokens":7,"cache_creation_input_tokens":11,"cache_read_input_tokens":13}"#;

    #[test]
    fn counts_calls_tokens_and_results_once() {
        let skill = format!(
            r#"{{"type":"assistant","timestamp":"2026-12-10T01:00:00Z","attributionSkill":"design:research-synthesis","message":{{"id":"m1","content":[{{"type":"tool_use","id":"t1","name":"Skill","input":{{"skill":"/design:research-synthesis","args":"x"}}}}],{USAGE}}}}}"#
        );
        let mcp = format!(
            r#"{{"type":"assistant","timestamp":"2026-12-10T01:00:01Z","attributionSkill":"design:research-synthesis","attributionMcpServer":"claude.ai Linear","attributionMcpTool":"list_issues","message":{{"id":"m1","content":[{{"type":"tool_use","id":"t2","name":"mcp__claude_ai_Linear__list_issues","input":{{"skill":{{"not":"a string"}}}}}}],{USAGE}}}}}"#
        );
        let other = format!(
            r#"{{"type":"assistant","timestamp":"2026-12-10T01:00:02Z","message":{{"id":"m2","content":[{{"type":"text","text":"hi"}},{{"type":"tool_use","id":"t3","name":"Bash","input":{{"command":"ls"}}}}],{USAGE}}}}}"#
        );
        let result = r#"{"type":"user","timestamp":"2026-12-10T01:00:03Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t2","content":[{"type":"text","text":"가나다"},{"type":"image","source":{"data":"AAAA"}},{"type":"text","text":"ab"}]}]},"toolUseResult":"가나다ab"}"#;
        let unrelated = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t3","content":"ignored"}]}}"#;
        let prompt = r#"{"type":"user","message":{"role":"user","content":"tool_result t2 typed by a person"}}"#;
        let progress = format!(
            r#"{{"type":"progress","data":{{"message":{{"type":"assistant","message":{{"id":"m9","content":[{{"type":"tool_use","id":"t9","name":"Skill","input":{{"skill":"pdf"}}}}],{USAGE}}}}}}}}}"#
        );
        let mut p = parser(&file());
        let d = feed(
            p.as_mut(),
            &[
                &skill, &skill, &mcp, &other, &progress, prompt, unrelated, result, result,
                "not json",
            ],
        );
        assert_eq!(d.calls_of(Kind::Skill, "design:research-synthesis", ""), 1);
        assert_eq!(
            d.calls_of(Kind::Skill, "pdf", ""),
            0,
            "nested messages are not calls"
        );
        assert_eq!(d.calls_of(Kind::Mcp, "claude_ai_Linear", "list_issues"), 1);
        let t = Tokens {
            input: 3,
            output: 7,
            cache_write: 11,
            cache_read: 13,
        };
        assert_eq!(d.tokens_of(Kind::Skill, "design:research-synthesis"), t);
        assert_eq!(d.tokens_of(Kind::Mcp, "claude_ai_Linear"), t);
        assert_eq!(t.spent(), 21);
        assert_eq!(d.shown_name("claude_ai_Linear"), Some("claude.ai Linear"));
        assert_eq!(d.result_chars_of("claude_ai_Linear", "list_issues"), 5);
        assert_eq!(
            p.carry().as_deref(),
            Some("m1"),
            "only attributed messages are remembered"
        );
    }

    #[test]
    fn a_message_split_across_two_reads_is_counted_once() {
        let line = |tool: &str| {
            format!(
                r#"{{"type":"assistant","timestamp":"2026-12-10T01:00:00Z","attributionSkill":"pdf","message":{{"id":"m1","content":[{{"type":"tool_use","id":"{tool}","name":"Skill","input":{{"skill":"pdf"}}}}],{USAGE}}}}}"#
            )
        };
        let mut first = parser(&file());
        let a = feed(first.as_mut(), &[&line("t1")]);
        let carry = first.carry();
        let mut second = parser(&LogFile {
            carry: carry.as_deref(),
            ..file()
        });
        let b = feed(second.as_mut(), &[&line("t2")]);
        assert_eq!(a.tokens_of(Kind::Skill, "pdf").input, 3);
        assert_eq!(b.tokens_of(Kind::Skill, "pdf").input, 0);
        assert_eq!(b.calls_of(Kind::Skill, "pdf", ""), 1);
    }
}
