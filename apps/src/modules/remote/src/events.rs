//! 서버 이벤트를 `ev` 프레임으로: 승인 · 끝남 같은 것은 늘, 글과 도구는 폰이 지켜보는 방만.

use serde_json::{Value, json};
use tting_task_manager_server_kit::ServerEvent;

use crate::Service;
use crate::wire::{self, TEXT_MAX};

const ALWAYS: [&str; 6] = [
    "approval",
    "approval_answered",
    "done",
    "error",
    "turn",
    "closed",
];
const WATCHED: [&str; 3] = ["text", "tool", "tool_result"];
const TEXT: &str = "text";

/// 답하는 글은 글자 몇 개씩 온다. 방마다 모아 두었다가 한 프레임으로 낸다 (서버는 컴퓨터마다 1분 3000개까지만 받는다).
#[derive(Default)]
pub(crate) struct Uplink {
    /// (방, 아직 안 올린 글). 먼저 온 방이 앞.
    text: Vec<(String, String)>,
}

impl Uplink {
    pub(crate) fn frames(&mut self, svc: &Service, e: &ServerEvent) -> Vec<String> {
        match e.kind.as_str() {
            "changed" => e.data["scope"]
                .as_str()
                .map(|scope| wire::ev(None, "changed", json!({"scope": scope})))
                .into_iter()
                .collect(),
            "chat" => self.chat(svc, &e.data),
            _ => Vec::new(),
        }
    }

    fn chat(&mut self, svc: &Service, d: &Value) -> Vec<String> {
        let (Some(kind), Some(session)) = (d["type"].as_str(), d["sessionId"].as_str()) else {
            return Vec::new();
        };
        let detail = WATCHED.contains(&kind);
        if !(detail && svc.watched(session) || ALWAYS.contains(&kind)) {
            return Vec::new();
        }
        if kind == TEXT {
            return self.add_text(session, d["text"].as_str().unwrap_or_default());
        }
        let mut out = self.flush(Some(session));
        let mut data = d.clone();
        if let Some(o) = data.as_object_mut() {
            o.remove("type");
            o.remove("sessionId");
        }
        out.push(wire::ev(Some(session), kind, data));
        out
    }

    /// 모은 글이 한 프레임의 글 한도를 넘으면 넘은 만큼 먼저 낸다.
    fn add_text(&mut self, session: &str, text: &str) -> Vec<String> {
        let i = match self.text.iter().position(|(s, _)| s == session) {
            Some(i) => i,
            None => {
                self.text.push((session.to_string(), String::new()));
                self.text.len() - 1
            }
        };
        let buf = &mut self.text[i].1;
        buf.push_str(text);
        let mut out = Vec::new();
        while buf.len() > TEXT_MAX {
            let mut head = buf.clone();
            wire::cut(&mut head, TEXT_MAX);
            buf.drain(..head.len());
            out.push(text_frame(session, head));
        }
        out
    }

    pub(crate) fn has_text(&self) -> bool {
        !self.text.is_empty()
    }

    /// 모아 둔 글을 낸다. `session` 을 주면 그 방 것만.
    pub(crate) fn flush(&mut self, session: Option<&str>) -> Vec<String> {
        let (out, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.text)
            .into_iter()
            .partition(|(s, _)| session.is_none_or(|only| only == s));
        self.text = kept;
        out.into_iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(s, text)| text_frame(&s, text))
            .collect()
    }
}

fn text_frame(session: &str, text: String) -> String {
    wire::ev(Some(session), TEXT, json!({"text": text}))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tting_task_manager_testkit::TestCtx;

    use super::*;

    struct Rig {
        svc: Arc<Service>,
        up: Uplink,
        _home: TestCtx,
    }

    fn rig() -> Rig {
        let home = TestCtx::new("{}");
        Rig {
            svc: crate::service(&home.ctx),
            up: Uplink::default(),
            _home: home,
        }
    }

    impl Rig {
        fn frames(&mut self, e: ServerEvent) -> Vec<Value> {
            parsed(&self.up.frames(&self.svc, &e))
        }

        fn flush(&mut self) -> Vec<Value> {
            parsed(&self.up.flush(None))
        }
    }

    fn parsed(frames: &[String]) -> Vec<Value> {
        let one = |f: &String| serde_json::from_str(f).unwrap();
        frames.iter().map(one).collect()
    }

    fn chat(kind: &str, session: &str, rest: Value) -> ServerEvent {
        let mut data = json!({"type": kind, "sessionId": session});
        data.as_object_mut()
            .unwrap()
            .extend(rest.as_object().unwrap().clone());
        ServerEvent {
            kind: "chat".into(),
            data,
        }
    }

    #[test]
    fn approvals_always_go_up_and_text_only_for_a_watched_room() {
        let mut r = rig();
        let text = || chat("text", "S1", json!({"text": "안녕"}));
        assert!(r.frames(text()).is_empty());
        assert!(!r.up.has_text(), "지켜보지 않는 방의 글은 모으지도 않는다");
        let tool = json!({"id": "t", "name": "Bash", "input": {}, "parent": null});
        assert!(r.frames(chat("tool", "S1", tool)).is_empty());

        let ask = json!({"requestId": "r1", "tool": "Bash", "input": {"command": "ls"}, "description": null});
        let got = r.frames(chat("approval", "S1", ask.clone()));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["session"], "S1");
        assert_eq!(got[0]["type"], "approval");
        assert_eq!(
            got[0]["data"], ask,
            "type 과 sessionId 는 data 에 싣지 않는다"
        );

        r.svc.watch("S1");
        assert!(r.frames(text()).is_empty());
        assert!(r.frames(text()).is_empty());
        let other = chat("text", "S2", json!({"text": "x"}));
        assert!(r.frames(other).is_empty());
        let out = r.flush();
        assert_eq!(out.len(), 1, "S2 는 지켜보지 않는다");
        assert_eq!(out[0]["type"], "text");
        assert_eq!(out[0]["data"], json!({"text": "안녕안녕"}));
        assert!(!r.up.has_text());
    }

    #[test]
    fn gathered_text_goes_before_the_next_event_of_that_room() {
        let mut r = rig();
        r.svc.watch("S1");
        r.svc.watch("S2");
        r.frames(chat("text", "S1", json!({"text": "하나"})));
        r.frames(chat("text", "S2", json!({"text": "둘"})));
        let done = json!({"text": "하나", "costUsd": 0.1, "isError": false, "subtype": null, "continues": false});
        let got = r.frames(chat("done", "S1", done));
        let kinds: Vec<_> = got.iter().map(|f| f["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["text", "done"]);
        assert_eq!(got[0]["data"]["text"], "하나");
        assert!(r.up.has_text(), "S2 의 글은 남아 있다");
    }

    #[test]
    fn a_long_run_of_text_is_sent_in_pieces_without_losing_any() {
        let mut r = rig();
        r.svc.watch("S1");
        let long = "가나다".repeat(2000);
        let mut got = r.frames(chat("text", "S1", json!({"text": long})));
        assert_eq!(got.len(), 2);
        got.extend(r.flush());
        let text = |f: &Value| f["data"]["text"].as_str().unwrap().to_string();
        assert_eq!(got.iter().map(text).collect::<String>(), long);
        assert!(got.iter().all(|f| f["data"].get("truncated").is_none()));
    }

    #[test]
    fn changed_carries_only_its_scope() {
        let mut r = rig();
        let e = ServerEvent {
            kind: "changed".into(),
            data: json!({"scope": "notices", "read": ["n1"]}),
        };
        let got = r.frames(e);
        assert_eq!(got[0]["data"], json!({"scope": "notices"}));
        assert!(got[0]["session"].is_null());
        let other = ServerEvent {
            kind: "notice".into(),
            data: json!({"key": "k"}),
        };
        assert!(r.frames(other).is_empty());
    }
}
