//! WebSocket 프레임과 크기 한도. 한도를 넘는 글은 자르고 `truncated: true` 를 붙인다.

use chrono::{SecondsFormat, Utc};
use serde::Deserialize;
use serde_json::{Value, json};

/// API Gateway WebSocket 의 프레임 한도(32KB) 아래로 정한 규약 값.
pub(crate) const FRAME_MAX: usize = 24 * 1024;
pub(crate) const TEXT_MAX: usize = 8 * 1024;
const INPUT_MAX: usize = 4 * 1024;
pub(crate) const REPLY_MAX: usize = 1024 * 1024;
const TEXT_FIELDS: [&str; 3] = ["text", "message", "description"];

/// 서버 → 컴퓨터.
#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub(crate) enum Down {
    Pong,
    Cmd(Cmd),
}

#[derive(Debug, Deserialize)]
pub(crate) struct Cmd {
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

pub(crate) const PING: &str = r#"{"t":"ping"}"#;

/// `ev` 프레임 하나. `data` 의 글과 도구 입력을 한도에 맞추고, 그래도 프레임이 크면 큰 칸부터 더 줄인다.
pub(crate) fn ev(session: Option<&str>, kind: &str, mut data: Value) -> String {
    limit(&mut data, "/input");
    let at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let frame = |data: &Value| {
        json!({"t": "ev", "session": session, "type": kind, "data": data, "at": at}).to_string()
    };
    let text = frame(&data);
    if text.len() <= FRAME_MAX {
        return text;
    }
    data["truncated"] = json!(true);
    shrink(
        &mut data,
        FRAME_MAX.saturating_sub(frame(&Value::Null).len()),
    );
    if !data.is_object() {
        data = json!({"truncated": true});
    }
    frame(&data)
}

pub(crate) fn limit_messages(result: &mut Value) {
    for m in result["items"].as_array_mut().into_iter().flatten() {
        limit(m, "/meta/tool/input");
    }
}

fn limit(v: &mut Value, input: &str) {
    let mut cut_any = false;
    for key in TEXT_FIELDS {
        if let Some(Value::String(s)) = v.get_mut(key) {
            cut_any |= cut(s, TEXT_MAX);
        }
    }
    if let Some(i) = v.pointer_mut(input) {
        cut_any |= shrink(i, INPUT_MAX);
    }
    if cut_any {
        v["truncated"] = json!(true);
    }
}

/// `max` 바이트를 넘지 않는 글자 경계에서 자른다.
pub(crate) fn cut(s: &mut String, max: usize) -> bool {
    if s.len() <= max {
        return false;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    true
}

/// 직렬화한 크기가 `max` 바이트 이하가 될 때까지 가장 긴 글 칸부터 줄인다. 줄일 글이 없으면 값을 비운다.
fn shrink(v: &mut Value, max: usize) -> bool {
    let mut cut_any = false;
    loop {
        let size = v.to_string().len();
        if size <= max {
            return cut_any;
        }
        cut_any = true;
        match longest(v) {
            Some(s) => {
                let keep = s.len().saturating_sub(size - max);
                cut(s, keep);
            }
            None => *v = Value::Null,
        }
    }
}

fn longest(v: &mut Value) -> Option<&mut String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s),
        Value::Array(a) => a.iter_mut().filter_map(longest).max_by_key(|s| s.len()),
        Value::Object(o) => o.values_mut().filter_map(longest).max_by_key(|s| s.len()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(frame: &str) -> Value {
        assert!(frame.len() <= FRAME_MAX, "{}", frame.len());
        serde_json::from_str(frame).unwrap()
    }

    #[test]
    fn frames_from_the_server() {
        let down = |s: &str| serde_json::from_str::<Down>(s);
        assert!(matches!(down(r#"{"t":"pong"}"#), Ok(Down::Pong)));
        let cmd = r#"{"t":"cmd","id":"0190a000-0000-7000-8000-000000000001","method":"chat.send","params":{"session":"S1","text":"hi"},"from":{"name":"iPhone"}}"#;
        let Ok(Down::Cmd(c)) = down(cmd) else {
            panic!("cmd")
        };
        assert_eq!(c.method, "chat.send");
        assert_eq!(c.params["text"], "hi");
        let bare = r#"{"t":"cmd","id":"1","method":"remote.hello","from":{"name":null}}"#;
        assert!(matches!(down(bare), Ok(Down::Cmd(c)) if c.params.is_null()));
        assert!(down(r#"{"t":"later"}"#).is_err());
    }

    #[test]
    fn an_event_frame_carries_the_session_type_data_and_time() {
        let v = parsed(&ev(Some("S1"), "turn", json!({})));
        assert_eq!(v["t"], "ev");
        assert_eq!(v["session"], "S1");
        assert_eq!(v["type"], "turn");
        assert_eq!(v["data"], json!({}));
        assert!(chrono::DateTime::parse_from_rfc3339(v["at"].as_str().unwrap()).is_ok());
        let v = parsed(&ev(None, "changed", json!({"scope": "tasks"})));
        assert!(v["session"].is_null());
        assert_eq!(v["data"], json!({"scope": "tasks"}));
    }

    #[test]
    fn long_text_and_tool_input_are_cut_and_marked() {
        let v = parsed(&ev(Some("S"), "done", json!({"text": "가".repeat(9000)})));
        let text = v["data"]["text"].as_str().unwrap();
        assert!(text.len() <= TEXT_MAX && text.len() > TEXT_MAX - 3);
        assert!(text.chars().all(|c| c == '가'));
        assert_eq!(v["data"]["truncated"], true);

        let input = json!({"command": "x".repeat(9000), "cwd": "/tmp", "lines": [1, 2]});
        let v = parsed(&ev(
            Some("S"),
            "tool",
            json!({"id": "t1", "name": "Bash", "input": input}),
        ));
        let d = &v["data"];
        assert!(d["input"].to_string().len() <= INPUT_MAX);
        assert_eq!(d["input"]["cwd"], "/tmp");
        assert_eq!(d["input"]["lines"], json!([1, 2]));
        assert_eq!(
            (d["id"].as_str(), d["truncated"].as_bool()),
            (Some("t1"), Some(true))
        );

        let short = parsed(&ev(Some("S"), "text", json!({"text": "hi"})));
        assert!(short["data"].get("truncated").is_none());
    }

    #[test]
    fn a_frame_never_goes_over_the_limit() {
        let quotes = "\"".repeat(TEXT_MAX);
        let data = json!({"text": quotes, "message": quotes, "description": quotes, "other": "y".repeat(30_000)});
        let v = parsed(&ev(Some("S"), "approval", data));
        assert_eq!(v["data"]["truncated"], true);
        let numbers: Vec<u32> = (0..9000).collect();
        let v = parsed(&ev(Some("S"), "tool", json!({"id": "t", "input": numbers})));
        assert!(v["data"]["input"].is_null());
        assert_eq!(v["data"]["id"], "t");
        let v = parsed(&ev(Some("S"), "tool", json!({"id": "t", "big": numbers})));
        assert_eq!(v["data"], json!({"truncated": true}));
    }

    #[test]
    fn messages_are_cut_one_by_one() {
        let mut page = json!({"items": [
            {"seq": 1, "role": "assistant", "text": "a".repeat(TEXT_MAX + 1), "meta": {}},
            {"seq": 2, "role": "tool", "text": "Bash: ls", "meta": {"tool": {"id": "t", "input": {"command": "b".repeat(5000)}}}},
            {"seq": 3, "role": "user", "text": null, "meta": {}},
        ]});
        limit_messages(&mut page);
        let items = page["items"].as_array().unwrap();
        assert_eq!(items[0]["text"].as_str().unwrap().len(), TEXT_MAX);
        assert_eq!(items[0]["truncated"], true);
        assert!(items[1]["meta"]["tool"]["input"].to_string().len() <= INPUT_MAX);
        assert_eq!(items[1]["truncated"], true);
        assert!(items[2].get("truncated").is_none());
    }
}
