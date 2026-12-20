//! Cursor 는 MCP 호출을 온전히 남기는 기록 파일이 없다. 공식 hook 이 부르는 `tting-task-manager usage-hook cursor` 가
//! `~/.tting/usage/cursor-<달>.jsonl` 에 한 줄씩 적고, 여기서 그 파일을 읽는다. <https://cursor.com/docs/hooks>

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::ids::new_id;

use super::agy::{ARG_DEPTH, skills_read};
use super::{Delta, Kind, LogFile, LogParser};

const AFTER_MCP: &str = "afterMCPExecution";
const READ_TOOL: &str = "Read";

#[derive(Serialize, Deserialize)]
struct Used {
    id: String,
    at: DateTime<Utc>,
    kind: Kind,
    name: String,
    #[serde(default)]
    tool: String,
    #[serde(default)]
    result_chars: usize,
}

/// hook 이 받은 입력에서 이름만 뽑아 적을 줄들을 만든다. 대화 · 인자 · 결과 글은 버린다.
pub(crate) fn lines(input: &Value, now: DateTime<Utc>) -> Vec<String> {
    let mut used = Vec::new();
    let mut add = |kind, name: &str, tool: &str, result_chars| {
        used.push(Used {
            id: new_id(),
            at: now,
            kind,
            name: name.to_string(),
            tool: tool.to_string(),
            result_chars,
        });
    };
    if input["hook_event_name"] == AFTER_MCP {
        if let (Some(server), Some(tool)) = (
            input["mcp_server_name"].as_str(),
            input["tool_name"].as_str(),
        ) {
            let chars = input["result_json"]
                .as_str()
                .map_or(0, |r| r.chars().count());
            add(Kind::Mcp, server, tool, chars);
        }
    } else if input["tool_name"] == READ_TOOL {
        let mut skills = Vec::new();
        skills_read(&input["tool_input"], ARG_DEPTH, &mut skills);
        for skill in skills {
            add(Kind::Skill, &skill, "", 0);
        }
    }
    used.iter()
        .filter_map(|u| serde_json::to_string(u).ok())
        .collect()
}

struct Inbox;

pub(crate) fn parser(_: &LogFile<'_>) -> Box<dyn LogParser> {
    Box::new(Inbox)
}

impl LogParser for Inbox {
    fn line(&mut self, line: &[u8], _: u64, out: &mut Delta) {
        let Ok(u) = serde_json::from_slice::<Used>(line) else {
            return;
        };
        let name = match u.kind {
            Kind::Mcp => out.server(&u.name),
            Kind::Skill => u.name,
        };
        out.call(u.id.clone(), u.kind, &name, &u.tool, u.at);
        if u.kind == Kind::Mcp {
            out.result(u.id, u.result_chars);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn written(input: Value) -> Vec<String> {
        lines(&input, Utc::now())
    }

    #[test]
    fn keeps_names_and_drops_everything_else() {
        let mcp = written(json!({
            "hook_event_name": "afterMCPExecution", "tool_name": "list_issues", "mcp_server_name": "my linear",
            "tool_input": "{\"q\":\"SECRET\"}", "result_json": "SECRET", "user_email": "SECRET@example.com"
        }));
        let skill = written(json!({
            "hook_event_name": "postToolUse", "tool_name": "Read", "tool_use_id": "t1",
            "tool_input": {"path": "/u/.cursor/skills/notes/SKILL.md"}, "tool_output": "SECRET"
        }));
        for other in [
            json!({"hook_event_name": "postToolUse", "tool_name": "Read", "tool_input": {"path": "/u/README.md"}}),
            json!({"hook_event_name": "postToolUse", "tool_name": "Shell", "tool_input": {"command": "cat /u/skills/x/SKILL.md"}}),
            json!({"hook_event_name": "afterMCPExecution", "tool_name": "x"}),
            json!(null),
        ] {
            assert!(written(other.clone()).is_empty(), "{other}");
        }
        let all = [mcp, skill].concat();
        assert_eq!(all.len(), 2);
        assert!(!all.concat().contains("SECRET"));

        let mut d = Delta::default();
        for l in &all {
            Inbox.line(l.as_bytes(), 0, &mut d);
        }
        assert_eq!(d.calls_of(Kind::Mcp, "my_linear", "list_issues"), 1);
        assert_eq!(d.shown_name("my_linear"), Some("my linear"));
        assert_eq!(d.result_chars_of("my_linear", "list_issues"), 6);
        assert_eq!(d.calls_of(Kind::Skill, "notes", ""), 1);
    }
}
