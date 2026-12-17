//! Gemini CLI 세션 파일(`tmp/<프로젝트>/chats/session-*`). 0.26.0(`.json`, 통째로 다시 씀)과 0.74.0(`.jsonl`, 덧붙임)이 쓴 파일로 확인한 모양이다.

use std::sync::LazyLock;

use memchr::memmem::Finder;
use regex::Regex;
use serde_json::Value;

use super::{Delta, Kind, LogFile, LogParser, parse_time};

static CALLS: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(br#""toolCalls""#));
/// 도구 이름에는 서버와 도구의 경계가 남지 않아, 둘을 나눠 적은 보이는 이름에서 읽는다.
static MCP_TOOL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+) \((.+) MCP Server\)$").unwrap());

const SKILL_TOOL: &str = "activate_skill";

struct GeminiLog;

pub(crate) fn parser(_: &LogFile<'_>) -> Box<dyn LogParser> {
    Box::new(GeminiLog)
}

fn result_chars(call: &Value) -> Option<usize> {
    let parts = call["result"].as_array()?;
    let output = |p: &Value| match &p["functionResponse"]["response"]["output"] {
        Value::String(s) => s.chars().count(),
        Value::Null => 0,
        other => other.to_string().chars().count(),
    };
    Some(parts.iter().map(output).sum())
}

/// 같은 호출이 예약 · 실행 · 끝남마다 다시 적힌다. 같은 id 라 한 번으로 남는다.
fn calls(message: &Value, out: &mut Delta) {
    for call in message["toolCalls"].as_array().into_iter().flatten() {
        let (Some(id), Some(at)) = (
            call["id"].as_str(),
            call["timestamp"].as_str().and_then(parse_time),
        ) else {
            continue;
        };
        if call["name"] == SKILL_TOOL {
            let skill = call["args"]["name"].as_str().unwrap_or_default();
            out.call(id, Kind::Skill, skill, "", at);
        } else if let Some(c) = call["displayName"]
            .as_str()
            .and_then(|shown| MCP_TOOL.captures(shown))
        {
            let server = out.server(&c[2]);
            out.call(id, Kind::Mcp, &server, &c[1], at);
            if let Some(chars) = result_chars(call) {
                out.result(id, chars);
            }
        }
    }
}

impl LogParser for GeminiLog {
    fn line(&mut self, line: &[u8], _: u64, out: &mut Delta) {
        if CALLS.find(line).is_none() {
            return;
        }
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        calls(&v, out);
        for list in [&v["messages"], &v["$set"]["messages"]] {
            for message in list.as_array().into_iter().flatten() {
                calls(message, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(d: &Delta, result: &str) {
        assert_eq!(d.calls_of(Kind::Skill, "demo-notes", ""), 1);
        assert_eq!(d.calls_of(Kind::Mcp, "my_probe_two", "get_x"), 2);
        assert_eq!(d.shown_name("my_probe_two"), Some("my_probe two"));
        assert_eq!(
            d.result_chars_of("my_probe_two", "get_x"),
            2 * result.len() as i64
        );
    }

    #[test]
    fn reads_the_sample_made_by_0_74() {
        let mut d = Delta::default();
        for l in include_str!("../../tests/fixtures/gemini-session.jsonl").lines() {
            GeminiLog.line(l.as_bytes(), 0, &mut d);
        }
        check(&d, "<untrusted_context>\nx is 1\n</untrusted_context>");
    }

    #[test]
    fn reads_the_sample_made_by_0_26() {
        let mut d = Delta::default();
        let whole = include_bytes!("../../tests/fixtures/gemini-session.json");
        GeminiLog.line(whole, 0, &mut d);
        check(&d, "x is 1");
    }
}
