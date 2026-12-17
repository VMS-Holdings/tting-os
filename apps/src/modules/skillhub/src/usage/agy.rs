//! Antigravity 대화 기록(`brain/<대화>/.system_generated/logs/transcript_full.jsonl`, 없으면 `transcript.jsonl`). 토큰은 스킬 · 서버별로 나뉘어 있지 않다.

use std::sync::LazyLock;

use memchr::memmem::Finder;
use regex::Regex;
use serde_json::Value;

use super::{Delta, Kind, LogFile, LogParser, parse_time};

static PLANNER: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"PLANNER_RESPONSE"));
static SKILL_FILE: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(b"SKILL.md"));
static MCP_TOOL: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(MCP_CALL.as_bytes()));
static SKILL_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[/\\]skills[/\\]([^/\\]+)[/\\]SKILL\.md$").unwrap());

const MCP_CALL: &str = "call_mcp_tool";
pub(super) const ARG_DEPTH: usize = 3;

struct AgyLog {
    conversation: String,
}

/// `<대화>/.system_generated/logs/<파일>`
const LOG_DEPTH: usize = 3;

pub(crate) fn parser(file: &LogFile<'_>) -> Box<dyn LogParser> {
    let dir = file.path.ancestors().nth(LOG_DEPTH);
    let name = dir.and_then(|d| d.file_name());
    Box::new(AgyLog {
        conversation: name.map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
    })
}

/// `transcript.jsonl` 의 문자열 값은 JSON 으로 한 번 더 싸여 따옴표가 붙어 있다.
fn plain(s: &str) -> &str {
    s.trim().trim_matches('"')
}

/// 스킬에는 호출 도구가 없다. 에이전트가 그 스킬의 `SKILL.md` 를 읽은 도구 호출을 사용으로 센다.
pub(super) fn skills_read(args: &Value, depth: usize, out: &mut Vec<String>) {
    match args {
        Value::String(s) => {
            if let Some(c) = SKILL_PATH.captures(plain(s))
                && !out.contains(&c[1].to_string())
            {
                out.push(c[1].to_string());
            }
        }
        Value::Array(items) if depth > 0 => {
            items.iter().for_each(|v| skills_read(v, depth - 1, out));
        }
        Value::Object(map) if depth > 0 => {
            map.values().for_each(|v| skills_read(v, depth - 1, out));
        }
        _ => {}
    }
}

impl LogParser for AgyLog {
    fn line(&mut self, line: &[u8], _: u64, out: &mut Delta) {
        if PLANNER.find(line).is_none()
            || (SKILL_FILE.find(line).is_none() && MCP_TOOL.find(line).is_none())
        {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let (Some(at), Some(calls)) = (
            v["created_at"].as_str().and_then(parse_time),
            v["tool_calls"].as_array(),
        ) else {
            return;
        };
        if v["type"] != "PLANNER_RESPONSE" {
            return;
        }
        for (i, call) in calls.iter().enumerate() {
            let args = &call["args"];
            // 온전한 기록과 줄인 기록 어느 쪽에서 읽어도 같은 id 가 된다.
            let id = format!("{}:{}:{i}", self.conversation, at.timestamp_micros());
            if call["name"] == MCP_CALL {
                if let (Some(server), Some(tool)) =
                    (args["ServerName"].as_str(), args["ToolName"].as_str())
                {
                    let server = out.server(plain(server));
                    out.call(id, Kind::Mcp, &server, plain(tool), at);
                }
                continue;
            }
            let mut skills = Vec::new();
            skills_read(args, ARG_DEPTH, &mut skills);
            for skill in skills {
                out.call(format!("{id}:{skill}"), Kind::Skill, &skill, "", at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> AgyLog {
        AgyLog {
            conversation: "c".into(),
        }
    }

    #[test]
    fn counts_skill_reads_and_mcp_calls() {
        let lines = [
            r#"{"type": "USER_INPUT", "created_at": "2026-12-10T01:00:00Z", "text": "read skills/x/SKILL.md and call_mcp_tool PLANNER_RESPONSE"}"#,
            r#"{"type": "PLANNER_RESPONSE", "created_at": "2026-12-10T01:00:01Z", "tool_calls": [
                {"name": "read_file", "args": {"Path": "/u/.gemini/config/skills/deploy/SKILL.md"}},
                {"name": "view_files", "args": {"Paths": ["C:\\u\\.agents\\skills\\notes\\SKILL.md", "/u/skills/notes/SKILL.md", "/u/skills/notes/README.md"]}},
                {"name": "call_mcp_tool", "args": {"ServerName": "my server", "ToolName": "echo", "Arguments": {"Path": "/u/skills/ghost/SKILL.md"}}},
                {"name": "call_mcp_tool", "args": {"ServerName": "my server"}}
            ]}"#,
            r#"{"type": "PLANNER_RESPONSE", "tool_calls": [{"name": "read_file", "args": {"Path": "/u/skills/deploy/SKILL.md"}}]}"#,
        ];
        let mut p = log();
        let mut d = Delta::default();
        for l in lines {
            p.line(l.replace('\n', " ").as_bytes(), 0, &mut d);
        }
        assert_eq!(d.calls_of(Kind::Skill, "deploy", ""), 1);
        assert_eq!(
            d.calls_of(Kind::Skill, "notes", ""),
            1,
            "one use per tool call"
        );
        assert_eq!(d.calls_of(Kind::Skill, "ghost", ""), 0);
        assert_eq!(d.calls_of(Kind::Mcp, "my_server", "echo"), 1);
        assert_eq!(d.shown_name("my_server"), Some("my server"));
    }

    #[test]
    fn reads_values_wrapped_in_quotes() {
        let line = r#"{"type": "PLANNER_RESPONSE", "created_at": "2026-12-10T01:00:01Z", "tool_calls": [{"name": "read_file", "args": {"Path": "\"/u/.gemini/config/skills/deploy/SKILL.md\""}}, {"name": "call_mcp_tool", "args": {"ServerName": "\"files\"", "ToolName": "\"list\""}}]}"#;
        let mut d = Delta::default();
        log().line(line.as_bytes(), 0, &mut d);
        assert_eq!(d.calls_of(Kind::Skill, "deploy", ""), 1);
        assert_eq!(d.calls_of(Kind::Mcp, "files", "list"), 1);
    }
}
