//! Antigravity 대화 기록(`brain/<대화>/.system_generated/logs/transcript.jsonl`). 토큰은 스킬 · 서버별로 나뉘어 있지 않다.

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
const ARG_DEPTH: usize = 3;

struct AgyLog;

pub(crate) fn parser(_: &LogFile<'_>) -> Box<dyn LogParser> {
    Box::new(AgyLog)
}

/// 스킬에는 호출 도구가 없다. 에이전트가 그 스킬의 `SKILL.md` 를 읽은 도구 호출을 사용으로 센다.
fn skills_read(args: &Value, depth: usize, out: &mut Vec<String>) {
    match args {
        Value::String(s) => {
            if let Some(c) = SKILL_PATH.captures(s.trim())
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
    fn line(&mut self, line: &[u8], out: &mut Delta) {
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
        for call in calls {
            let args = &call["args"];
            if call["name"] == MCP_CALL {
                if let (Some(server), Some(tool)) =
                    (args["ServerName"].as_str(), args["ToolName"].as_str())
                {
                    let server = out.server(server);
                    out.call(Kind::Mcp, &server, tool.trim(), at);
                }
                continue;
            }
            let mut skills = Vec::new();
            skills_read(args, ARG_DEPTH, &mut skills);
            for skill in skills {
                out.call(Kind::Skill, &skill, "", at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut p = AgyLog;
        let mut d = Delta::default();
        for l in lines {
            p.line(l.replace('\n', " ").as_bytes(), &mut d);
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
}
