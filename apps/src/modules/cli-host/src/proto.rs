//! 통로의 규격. 한 줄에 JSON 하나다.
//!
//! 앱 서버는 자기보다 먼저 뜬 호스트와도 말해야 한다. 그래서:
//! - 붙자마자 서로의 규격 범위를 견줘 둘 다 아는 가장 높은 것으로 정한다.
//! - 칸을 더하는 것은 규격을 올리지 않는다. 모르는 칸은 무시하고, 없는 칸은 기본값으로 읽는다.
//! - 있는 칸의 뜻을 바꾸거나 새 명령이 꼭 있어야 하면 [`PROTO`] 를 올리고, 옛 규격으로 말하는 길을 [`MIN_PROTO`] 까지 남긴다.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTO: u32 = 1;
pub(crate) const MIN_PROTO: u32 = 1;

/// 앱 서버 → 호스트. `req` 가 있는 것은 [`Event::Reply`] 로 답한다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(crate) enum Op {
    /// 첫 줄. 새로 붙은 쪽이 앞사람을 밀어낸다.
    Hello {
        min: u32,
        max: u32,
    },
    List {
        req: u64,
    },
    Spawn {
        req: u64,
        #[serde(flatten)]
        spawn: Box<SpawnOp>,
    },
    /// 상태와 아직 처리하지 않은 줄을 받고, 그 뒤로 나오는 줄을 계속 받는다.
    Attach {
        req: u64,
        id: String,
    },
    /// CLI 의 stdin 에 한 줄. `tag` 는 다시 붙었을 때 무엇을 보냈는지 알아보는 값이다.
    Write {
        id: String,
        line: String,
        #[serde(default)]
        tag: Value,
    },
    /// `n` 까지 처리했다. 그때의 상태를 맡긴다.
    Ack {
        id: String,
        n: u64,
        #[serde(default)]
        state: Value,
    },
    Kill {
        id: String,
        grace_ms: u64,
        why: Why,
    },
    /// 맡은 CLI 를 모두 끝내고 호스트도 끝난다.
    End {
        req: u64,
        grace_ms: u64,
    },
    /// 뒷날의 규격이 더한 명령.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub(crate) struct SpawnOp {
    pub id: String,
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    /// CLI 가 끝나면 지울 폴더 (MCP 설정 파일).
    #[serde(default)]
    pub temp: Option<String>,
    /// 바뀌지 않는 정보. 호스트는 읽지 않고 돌려주기만 한다.
    #[serde(default)]
    pub info: Value,
    #[serde(default)]
    pub state: Value,
}

/// 앱 서버가 CLI 를 끝낸 까닭.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// 멈춤. 하던 답은 끝난 것이다.
    Stop,
    /// 같은 대화를 새 CLI 로 곧 이어 간다.
    Move,
}

/// 호스트 → 앱 서버.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ev", rename_all = "snake_case")]
pub(crate) enum Event {
    /// `proto` 가 없으면 함께 아는 규격이 없다.
    Hello {
        proto: Option<u32>,
        id: String,
        pid: u32,
        #[serde(default)]
        build: String,
    },
    Reply {
        req: u64,
        #[serde(default)]
        ok: Value,
        #[serde(default)]
        error: Option<String>,
    },
    Entry {
        id: String,
        #[serde(flatten)]
        entry: Entry,
    },
    /// 다른 앱 서버가 붙어 이 통로는 끝난다.
    Taken,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub n: u64,
    #[serde(flatten)]
    pub kind: EntryKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryKind {
    Out {
        line: String,
    },
    /// 앱 서버가 보낸 줄. 다시 붙을 때만 받는다.
    In {
        #[serde(default)]
        tag: Value,
    },
    /// 언제나 마지막이다. 처리했다고 알리면 호스트가 그 CLI 를 잊는다.
    Exit(Exit),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Exit {
    /// 스스로 끝났을 때의 까닭 (`exit code 1 / 0x1`).
    #[serde(default)]
    pub status: Option<String>,
    /// 앱 서버가 끝내라고 했으면 그 까닭.
    #[serde(default)]
    pub why: Option<Why>,
    #[serde(default)]
    pub stderr: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub pid: u32,
    /// CLI 가 끝났고, 그 끝을 아직 처리하지 않았다.
    #[serde(default)]
    pub ended: bool,
    #[serde(default)]
    pub age_ms: u64,
    #[serde(default)]
    pub info: Value,
}

/// [`Op::Attach`] · [`Op::Spawn`] 의 답.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Joined {
    pub pid: u32,
    #[serde(default)]
    pub age_ms: u64,
    #[serde(default)]
    pub info: Value,
    #[serde(default)]
    pub state: Value,
    pub acked: u64,
    /// 붙은 때의 마지막 번호. 여기까지가 밀린 줄이다.
    pub head: u64,
}

/// 둘 다 아는 가장 높은 규격.
pub(crate) fn agree(mine: (u32, u32), theirs: (u32, u32)) -> Option<u32> {
    let top = mine.1.min(theirs.1);
    (top >= mine.0.max(theirs.0)).then_some(top)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::*;

    /// 규격 1 의 줄 그대로. 먼저 깔린 호스트가 이렇게 말하므로 이 시험이 깨지게 고치면 안 된다.
    #[test]
    fn version_one_is_frozen() {
        let ops = [
            (
                json!({"op":"hello","min":1,"max":1}),
                Op::Hello { min: 1, max: 1 },
            ),
            (json!({"op":"list","req":1}), Op::List { req: 1 }),
            (
                json!({"op":"attach","req":2,"id":"S"}),
                Op::Attach {
                    req: 2,
                    id: "S".into(),
                },
            ),
            (
                json!({"op":"write","id":"S","line":"x","tag":{"prompt":3}}),
                Op::Write {
                    id: "S".into(),
                    line: "x".into(),
                    tag: json!({"prompt": 3}),
                },
            ),
            (
                json!({"op":"ack","id":"S","n":4,"state":{"busy":true}}),
                Op::Ack {
                    id: "S".into(),
                    n: 4,
                    state: json!({"busy": true}),
                },
            ),
            (
                json!({"op":"kill","id":"S","grace_ms":10,"why":"move"}),
                Op::Kill {
                    id: "S".into(),
                    grace_ms: 10,
                    why: Why::Move,
                },
            ),
            (
                json!({"op":"end","req":5,"grace_ms":10}),
                Op::End {
                    req: 5,
                    grace_ms: 10,
                },
            ),
            (
                json!({"op":"spawn","req":6,"id":"S","program":"claude","args":["-p"],"env":[["A","b"]],"cwd":"/w","temp":"/t","info":{"launch":"L"},"state":null}),
                Op::Spawn {
                    req: 6,
                    spawn: Box::new(SpawnOp {
                        id: "S".into(),
                        program: "claude".into(),
                        args: vec!["-p".into()],
                        env: vec![("A".into(), "b".into())],
                        cwd: "/w".into(),
                        temp: Some("/t".into()),
                        info: json!({"launch": "L"}),
                        state: Value::Null,
                    }),
                },
            ),
        ];
        for (wire, op) in ops {
            assert_eq!(serde_json::to_value(&op).unwrap(), wire);
            assert_eq!(serde_json::from_value::<Op>(wire).unwrap(), op);
        }
        let exit = Exit {
            status: Some("exit code 3 / 0x3".into()),
            why: None,
            stderr: vec!["bad".into()],
        };
        let events = [
            (
                json!({"ev":"hello","proto":1,"id":"H","pid":7,"build":"b"}),
                Event::Hello {
                    proto: Some(1),
                    id: "H".into(),
                    pid: 7,
                    build: "b".into(),
                },
            ),
            (
                json!({"ev":"reply","req":1,"ok":{"a":1},"error":null}),
                Event::Reply {
                    req: 1,
                    ok: json!({"a": 1}),
                    error: None,
                },
            ),
            (
                json!({"ev":"entry","id":"S","n":1,"kind":"out","line":"x"}),
                Event::Entry {
                    id: "S".into(),
                    entry: Entry {
                        n: 1,
                        kind: EntryKind::Out { line: "x".into() },
                    },
                },
            ),
            (
                json!({"ev":"entry","id":"S","n":2,"kind":"in","tag":null}),
                Event::Entry {
                    id: "S".into(),
                    entry: Entry {
                        n: 2,
                        kind: EntryKind::In { tag: Value::Null },
                    },
                },
            ),
            (
                json!({"ev":"entry","id":"S","n":3,"kind":"exit","status":"exit code 3 / 0x3","why":null,"stderr":["bad"]}),
                Event::Entry {
                    id: "S".into(),
                    entry: Entry {
                        n: 3,
                        kind: EntryKind::Exit(exit),
                    },
                },
            ),
            (json!({"ev":"taken"}), Event::Taken),
        ];
        for (wire, ev) in events {
            assert_eq!(serde_json::to_value(&ev).unwrap(), wire);
            assert_eq!(serde_json::from_value::<Event>(wire).unwrap(), ev);
        }
    }

    #[test]
    fn a_later_version_may_add_fields_and_messages() {
        let op = json!({"op":"list","req":1,"only":"live"});
        assert_eq!(
            serde_json::from_value::<Op>(op).unwrap(),
            Op::List { req: 1 }
        );
        assert_eq!(
            serde_json::from_value::<Op>(json!({"op":"pause","id":"S"})).unwrap(),
            Op::Unknown
        );
        assert_eq!(
            serde_json::from_value::<Event>(json!({"ev":"news","n":1})).unwrap(),
            Event::Unknown
        );
    }

    proptest! {
        #[test]
        fn both_sides_agree_on_the_highest_common_version(a in 1u32..6, b in 0u32..5, c in 1u32..6, d in 0u32..5) {
            let (mine, theirs) = ((a, a + b), (c, c + d));
            let got = agree(mine, theirs);
            prop_assert_eq!(got, agree(theirs, mine));
            let best = (1..=10).rev().find(|v| (mine.0..=mine.1).contains(v) && (theirs.0..=theirs.1).contains(v));
            prop_assert_eq!(got, best);
        }

        /// 어떤 글이든 한 줄에 실려 그대로 돌아온다.
        #[test]
        fn any_text_round_trips_on_one_line(line in any::<String>(), n in any::<u64>()) {
            let ev = Event::Entry { id: "S".into(), entry: Entry { n, kind: EntryKind::Out { line } } };
            let wire = serde_json::to_string(&ev).unwrap();
            prop_assert!(!wire.contains('\n'));
            prop_assert_eq!(serde_json::from_str::<Event>(&wire).unwrap(), ev);
        }
    }
}
