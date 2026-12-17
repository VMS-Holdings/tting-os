//! Codex 세션 기록(`sessions/YYYY/MM/DD/rollout-*.jsonl`). Codex CLI 0.178.0 이 쓴 파일로 확인한 모양이다.
//! 토큰은 턴 단위(`token_count`)로만 있어 스킬 · 서버 몫을 나눌 수 없다.

use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use memchr::memmem::Finder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Delta, Kind, LogFile, LogParser, parse_time, text_chars};

static CALL: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"function_call"));
static SKILL: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(SKILL_OPEN.as_bytes()));
static SESSION: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"session_meta"));
static SKILL_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<name>\s*([^<]+?)\s*</name>").unwrap());

const SKILL_OPEN: &str = "<skill>";
const MCP_PREFIX: &str = "mcp__";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct CodexLog {
    /// 결과를 기다리는 MCP 호출: 모델이 붙인 id → 남긴 호출 id.
    open: HashMap<String, String>,
}

pub(crate) fn parser(file: &LogFile<'_>) -> Box<dyn LogParser> {
    Box::new(file.carried::<CodexLog>())
}

/// 모델이 붙이는 `call_id` 는 세션 안에서만 겹치지 않아, 시각을 앞에 붙인다.
fn event_id(at: DateTime<Utc>, id: &str) -> String {
    format!("{}:{id}", at.timestamp_millis())
}

impl CodexLog {
    fn call(&mut self, p: &Value, at: DateTime<Utc>, out: &mut Delta) {
        let name = p["name"].as_str().unwrap_or_default();
        let split = match p["namespace"].as_str() {
            Some(ns) => ns.strip_prefix(MCP_PREFIX).map(|server| (server, name)),
            None => name
                .strip_prefix(MCP_PREFIX)
                .and_then(|r| r.split_once("__")),
        };
        let Some((server, tool)) = split else { return };
        let id = p["call_id"].as_str().unwrap_or_default();
        let event = event_id(at, id);
        let server = out.server(server);
        out.call(event.clone(), Kind::Mcp, &server, tool, at);
        self.open.insert(id.to_string(), event);
    }

    fn skills(p: &Value, at: DateTime<Utc>, out: &mut Delta) {
        let texts = p["content"].as_array().into_iter().flatten();
        for text in texts.filter_map(|part| part["text"].as_str()) {
            if text.trim_start().starts_with(SKILL_OPEN)
                && let Some(c) = SKILL_NAME.captures(text)
            {
                let id = event_id(at, &format!("skill:{}", &c[1]));
                out.call(id, Kind::Skill, &c[1], "", at);
            }
        }
    }
}

impl LogParser for CodexLog {
    fn line(&mut self, line: &[u8], _: u64, out: &mut Delta) {
        if SESSION.find(line).is_some() {
            self.open.clear();
        }
        if CALL.find(line).is_none() && SKILL.find(line).is_none() {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let (true, Some(at)) = (
            v["type"] == "response_item",
            v["timestamp"].as_str().and_then(parse_time),
        ) else {
            return;
        };
        let p = &v["payload"];
        match p["type"].as_str() {
            Some("function_call") => self.call(p, at, out),
            Some("function_call_output") => {
                let id = p["call_id"].as_str().unwrap_or_default();
                if let Some(event) = self.open.remove(id) {
                    out.result(event, text_chars(&p["output"]));
                }
            }
            Some("message") if p["role"] == "user" => Self::skills(p, at, out),
            _ => {}
        }
    }

    fn carry(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sample_made_from_real_sessions() {
        let sample = include_str!("../../tests/fixtures/codex-rollout.jsonl");
        let mut p = CodexLog::default();
        let mut d = Delta::default();
        for l in sample.lines() {
            p.line(l.as_bytes(), 0, &mut d);
        }
        assert_eq!(d.calls_of(Kind::Mcp, "demo", "echo"), 2);
        assert_eq!(d.calls_of(Kind::Skill, "demo-shared", ""), 1);
        let one = "Wall time: 0.0009 seconds\nOutput:".chars().count() + "echo: hi".chars().count();
        assert_eq!(d.result_chars_of("demo", "echo"), 2 * one as i64);
    }

    #[test]
    fn repeated_call_ids_and_other_tools_are_not_counted() {
        let lines = [
            r#"{"timestamp":"2026-12-16T06:00:00Z","type":"response_item","payload":{"type":"function_call","name":"mcp__linear__list","call_id":"c1"}}"#,
            r#"{"timestamp":"2026-12-16T06:00:00Z","type":"response_item","payload":{"type":"function_call","name":"mcp__linear__list","call_id":"c1"}}"#,
            r#"{"timestamp":"2026-12-16T06:00:01Z","type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"c2"}}"#,
            r#"{"timestamp":"2026-12-16T06:00:02Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"how do I write <skill> tags with <name>x</name>?"}]}}"#,
            r#"{"timestamp":"2026-12-16T06:00:03Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"<skill>\n<name>y</name>"}]}}"#,
        ];
        let mut p = CodexLog::default();
        let mut d = Delta::default();
        for l in lines {
            p.line(l.as_bytes(), 0, &mut d);
        }
        assert_eq!(d.calls_of(Kind::Mcp, "linear", "list"), 1);
        assert_eq!(d.calls_of(Kind::Skill, "x", ""), 0);
        assert_eq!(d.calls_of(Kind::Skill, "y", ""), 0);
    }
}
