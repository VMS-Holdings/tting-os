//! Claude 기록(`projects/**.jsonl`) 한 줄씩. 메시지 하나가 내용 블록마다 줄로 나뉘어 같은 `usage` 를 되풀이한다.

use std::collections::VecDeque;
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;

use super::{Delta, Kind, LogFile, LogParser, Tokens, parse_time, text_chars};

static ASSISTANT: LazyLock<Finder<'static>> =
    LazyLock::new(|| Finder::new(br#""type":"assistant""#));
static TOOL_RESULT: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"tool_result"));
static COMMAND: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(COMMAND_NAME.as_bytes()));

const SKILL_TOOL: &str = "Skill";
const MCP_PREFIX: &str = "mcp__";
/// 서브에이전트 줄이 끼어들어도 같은 메시지를 알아보게, 최근 메시지 몇 개를 기억한다.
const RECENT_MESSAGES: usize = 16;
const OPEN_CALLS: usize = 256;
const COMMAND_OPEN: &str = "<command-";
const COMMAND_NAME: &str = "<command-name>";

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

/// 파일을 이어 읽을 때 넘기는 값.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Carry {
    /// 토큰을 센 응답 id. 한 응답이 여러 줄로 적히고 줄마다 같은 토큰이 붙는다.
    counted: VecDeque<(String, Kind)>,
    /// 결과를 기다리는 MCP 호출 id.
    open: VecDeque<String>,
    typed: Option<Typed>,
}

/// 사람이 친 `/이름`. 바로 이어서 그 지침이 실리면 스킬이고, 아니면 앱 명령이다.
#[derive(Clone, Serialize, Deserialize)]
struct Typed {
    uuid: String,
    name: String,
    at: DateTime<Utc>,
}

pub(crate) struct ClaudeLog {
    carry: Carry,
}

pub(crate) fn parser(file: &LogFile<'_>) -> Box<dyn LogParser> {
    Box::new(ClaudeLog {
        carry: file.carried(),
    })
}

/// 사람이 슬래시로 부르면 이름 앞에 `/` 가 붙는다.
fn skill_id(raw: &str) -> &str {
    raw.trim().trim_start_matches('/')
}

fn result_chars(content: &RawValue) -> usize {
    serde_json::from_str(content.get()).map_or(0, |v| text_chars(&v))
}

fn remember<T>(list: &mut VecDeque<T>, item: T, limit: usize) {
    if list.len() >= limit {
        list.pop_front();
    }
    list.push_back(item);
}

impl ClaudeLog {
    fn first_time(&mut self, message: &str, kind: Kind) -> bool {
        let seen = |(id, k): &(String, Kind)| id == message && *k == kind;
        if self.carry.counted.iter().any(seen) {
            return false;
        }
        remember(
            &mut self.carry.counted,
            (message.to_string(), kind),
            RECENT_MESSAGES,
        );
        true
    }

    fn assistant(&mut self, line: Line<'_>, pos: u64, out: &mut Delta) {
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
            let call_id = b.id.clone().unwrap_or_else(|| format!("{at}:{pos}"));
            if name == SKILL_TOOL {
                let input = b
                    .input
                    .and_then(|raw| serde_json::from_str::<SkillInput>(raw.get()).ok());
                if let Some(i) = input {
                    out.call(call_id, Kind::Skill, skill_id(&i.skill), "", at);
                }
            } else if let Some((server, tool)) = name
                .strip_prefix(MCP_PREFIX)
                .and_then(|rest| rest.split_once("__"))
            {
                if !self.carry.open.contains(&call_id) {
                    remember(&mut self.carry.open, call_id.clone(), OPEN_CALLS);
                }
                out.call(call_id, Kind::Mcp, server, tool, at);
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
        if let Some(skill) = line.skill.filter(|_| self.first_time(&id, Kind::Skill)) {
            out.tokens(Kind::Skill, skill_id(&skill), at, tokens);
        }
        if let Some(shown) = line.mcp_server.filter(|_| self.first_time(&id, Kind::Mcp)) {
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
            let Some(id) = b.tool_use_id.as_deref() else {
                continue;
            };
            let Some(i) = self.carry.open.iter().position(|o| o == id) else {
                continue;
            };
            self.carry.open.remove(i);
            if let Some(content) = b.content {
                out.result(id, result_chars(content));
            }
        }
    }

    fn typed_command(&mut self, line: &[u8]) {
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let text = v["message"]["content"].as_str().unwrap_or_default();
        if v["type"] != "user" || !text.starts_with(COMMAND_OPEN) {
            return;
        }
        let name = text
            .split_once(COMMAND_NAME)
            .and_then(|(_, rest)| rest.split_once("</"))
            .map(|(name, _)| skill_id(name).to_string());
        self.carry.typed = match (
            v["uuid"].as_str(),
            name,
            v["timestamp"].as_str().and_then(parse_time),
        ) {
            (Some(uuid), Some(name), Some(at)) => Some(Typed {
                uuid: uuid.to_string(),
                name,
                at,
            }),
            _ => None,
        };
    }

    /// 친 명령에 이어진 줄이면 그 명령이 스킬이었는지 여기서 정해진다.
    fn after_typed(&mut self, typed: &Typed, line: &[u8], out: &mut Delta) {
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if v["parentUuid"] != typed.uuid.as_str() {
            return;
        }
        self.carry.typed = None;
        if v["type"] == "user" && v["isMeta"] == true && v["message"]["content"].is_array() {
            let id = format!("typed:{}", typed.uuid);
            out.call(id, Kind::Skill, &typed.name, "", typed.at);
        }
    }
}

impl LogParser for ClaudeLog {
    fn line(&mut self, line: &[u8], pos: u64, out: &mut Delta) {
        if let Some(typed) = self.carry.typed.clone()
            && memchr::memmem::find(line, typed.uuid.as_bytes()).is_some()
        {
            self.after_typed(&typed, line, out);
        }
        let assistant = ASSISTANT.find(line).is_some();
        if !assistant && COMMAND.find(line).is_some() {
            self.typed_command(line);
        }
        let awaited = !assistant
            && !self.carry.open.is_empty()
            && TOOL_RESULT.find(line).is_some()
            && self
                .carry
                .open
                .iter()
                .any(|id| memchr::memmem::find(line, id.as_bytes()).is_some());
        if !assistant && !awaited {
            return;
        }
        let Ok(parsed) = serde_json::from_slice::<Line<'_>>(line) else {
            return;
        };
        match parsed.kind.as_deref() {
            Some("assistant") => self.assistant(parsed, pos, out),
            Some("user") => self.results(parsed, out),
            _ => {}
        }
    }

    fn carry(&self) -> Option<String> {
        serde_json::to_string(&self.carry).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(p: &mut dyn LogParser, lines: &[&str]) -> Delta {
        let mut out = Delta::default();
        for (i, l) in lines.iter().enumerate() {
            p.line(l.as_bytes(), i as u64, &mut out);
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
        let carry: Carry = serde_json::from_str(&p.carry().unwrap()).unwrap();
        assert!(carry.open.is_empty() && carry.typed.is_none());
        assert_eq!(
            carry.counted,
            [
                ("m1".to_string(), Kind::Skill),
                ("m1".to_string(), Kind::Mcp)
            ],
            "only attributed messages are remembered"
        );
    }

    #[test]
    fn a_typed_skill_counts_and_an_app_command_does_not() {
        let typed = |uuid: &str, name: &str| {
            format!(
                r#"{{"type":"user","uuid":"{uuid}","timestamp":"2026-12-10T01:00:00Z","message":{{"role":"user","content":"<command-message>{name}</command-message>\n<command-name>/{name}</command-name>\n<command-args>x</command-args>"}}}}"#
            )
        };
        let next = |parent: &str, meta: bool, content: &str| {
            format!(
                r#"{{"type":"user","uuid":"n-{parent}","parentUuid":"{parent}","isMeta":{meta},"message":{{"role":"user","content":{content}}}}}"#
            )
        };
        let body = r#"[{"type":"text","text":"Base directory for this skill: /u/s"}]"#;
        let quoted = r#"{"type":"user","uuid":"q","message":{"role":"user","content":"what does <command-name>/x</command-name> mean"}}"#;
        let mut first = parser(&file());
        let a = feed(
            first.as_mut(),
            &[
                &typed("u1", "model"),
                &next(
                    "u1",
                    false,
                    r#""<local-command-stdout>ok</local-command-stdout>""#,
                ),
                quoted,
                &next("q", true, body),
                &typed("u2", "design:research"),
            ],
        );
        for name in ["model", "x", "design:research"] {
            assert_eq!(a.calls_of(Kind::Skill, name, ""), 0, "{name}");
        }
        let carry = first.carry();
        let mut second = parser(&LogFile {
            carry: carry.as_deref(),
            ..file()
        });
        let b = feed(second.as_mut(), &[&next("u2", true, body)]);
        assert_eq!(b.calls_of(Kind::Skill, "design:research", ""), 1);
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
