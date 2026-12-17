//! Grok 세션 폴더(`sessions/<작업 폴더>/<세션>/`). Grok 1.0.112 가 쓴 파일로 확인한 모양이다.
//! MCP 호출은 `updates.jsonl`, 스킬 사용은 `chat_history.jsonl` 에 있다.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use memchr::memmem::Finder;
use regex::Regex;
use serde_json::Value;

use super::{Delta, Kind, LogFile, LogParser};

pub(crate) const UPDATES_FILE: &str = "updates.jsonl";
pub(crate) const CHAT_FILE: &str = "chat_history.jsonl";

static TOOL_UPDATE: LazyLock<Finder<'static>> =
    LazyLock::new(|| Finder::new(TOOL_UPDATE_KIND.as_bytes()));
static MCP_OUTPUT: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(br#""MCP""#));
static REFERENCED: LazyLock<Finder<'static>> =
    LazyLock::new(|| Finder::new(b"<skills_referenced>"));
static REFERENCED_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<skills_referenced>(.*?)</skills_referenced>").unwrap());
static SKILL_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<skill\s+name="([^"]+)""#).unwrap());

const TOOL_UPDATE_KIND: &str = "tool_call_update";

struct Updates;

/// 스킬을 쓴 줄에는 시각이 없다. 읽을 때 그 파일이 마지막으로 바뀐 시각을 쓴다.
struct Chat {
    session: String,
    at: DateTime<Utc>,
}

pub(crate) fn parser(file: &LogFile<'_>) -> Box<dyn LogParser> {
    if file.path.file_name().is_some_and(|n| n == CHAT_FILE) {
        let session = file.path.parent().and_then(|d| d.file_name());
        Box::new(Chat {
            session: session.map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            at: file.modified,
        })
    } else {
        Box::new(Updates)
    }
}

impl LogParser for Updates {
    fn line(&mut self, line: &[u8], pos: u64, out: &mut Delta) {
        if TOOL_UPDATE.find(line).is_none() || MCP_OUTPUT.find(line).is_none() {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        let update = &v["params"]["update"];
        let output = &update["rawOutput"];
        let done = update["sessionUpdate"] == TOOL_UPDATE_KIND
            && update["status"] == "completed"
            && output["type"] == "MCP";
        let at = v["timestamp"]
            .as_f64()
            .and_then(|secs| DateTime::from_timestamp_millis((secs * 1000.0) as i64));
        let (true, Some(at), Some(server), Some(tool)) = (
            done,
            at,
            output["server_name"].as_str(),
            output["tool_name"].as_str(),
        ) else {
            return;
        };
        let call = match update["toolCallId"].as_str() {
            Some(id) if !id.is_empty() => id.to_string(),
            _ => pos.to_string(),
        };
        // 호출 id 는 세션 안에서만 겹치지 않는다.
        let session = v["params"]["sessionId"].as_str().unwrap_or_default();
        let id = format!("{session}:{call}");
        let server = out.server(server);
        out.call(id.clone(), Kind::Mcp, &server, tool, at);
        out.result(id, output["output"].to_string().chars().count());
    }
}

impl LogParser for Chat {
    fn line(&mut self, line: &[u8], pos: u64, out: &mut Delta) {
        if REFERENCED.find(line).is_none() {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if v["type"] != "user" {
            return;
        }
        let parts = v["content"].as_array().into_iter().flatten();
        for text in parts.filter_map(|p| p["text"].as_str()) {
            for block in REFERENCED_BLOCK.captures_iter(text) {
                for skill in SKILL_NAME.captures_iter(&block[1]) {
                    let id = format!("{}:{pos}:{}", self.session, &skill[1]);
                    out.call(id, Kind::Skill, &skill[1], "", self.at);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn read(file: &str, sample: &str) -> Delta {
        let mut p = parser(&LogFile {
            path: Path::new(file),
            modified: Utc::now(),
            carry: None,
        });
        let mut d = Delta::default();
        let mut pos = 0;
        for l in sample.lines().chain(sample.lines()) {
            p.line(l.as_bytes(), pos, &mut d);
            pos += l.len() as u64 + 1;
        }
        d
    }

    #[test]
    fn reads_the_samples_made_from_real_sessions() {
        let d = read(
            "/s/x/updates.jsonl",
            include_str!("../../tests/fixtures/grok-updates.jsonl"),
        );
        assert_eq!(
            d.calls_of(Kind::Mcp, "demo", "echo"),
            1,
            "one per toolCallId"
        );
        let output = r#"{"content":[{"type":"text","text":"echo: hi"}]}"#;
        assert_eq!(d.result_chars_of("demo", "echo"), output.len() as i64);

        let d = read(
            "/s/x/chat_history.jsonl",
            include_str!("../../tests/fixtures/grok-chat-history.jsonl"),
        );
        assert_eq!(
            d.calls_of(Kind::Skill, "demo-grok", ""),
            2,
            "one per prompt line"
        );
    }
}
