//! 10회 반복 차단기.
//!
//! 네 가지 연속 패턴만 본다. 총 호출 수·작업 시간은 절대 제한하지 않는다.
//! ① 같은 (도구, 입력) 10회 연속 ② A↔B 핑퐁 10사이클(20회) 연속
//! ③ 8자 이상 같은 도구 오류 10회 연속 ④ 정규화한 같은 어시스턴트 응답 10회 연속

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const THRESHOLD: usize = 10;
/// ③ 에서 오류로 치는 최소 길이.
pub(crate) const MIN_ERROR_CHARS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Trip {
    SameCall { tool: String },
    PingPong { a: String, b: String },
    SameError { tool: String },
    SameResponse,
}

impl Trip {
    pub(crate) fn message(&self) -> String {
        match self {
            Trip::SameCall { tool } => {
                format!("같은 도구 호출이 {THRESHOLD}회 이어져 멈췄습니다 ({tool})")
            }
            Trip::PingPong { a, b } => {
                format!("두 도구가 {THRESHOLD}사이클 번갈아 반복돼 멈췄습니다 ({a} ↔ {b})")
            }
            Trip::SameError { tool } => {
                format!("같은 도구 오류가 {THRESHOLD}회 이어져 멈췄습니다 ({tool})")
            }
            Trip::SameResponse => format!("같은 응답이 {THRESHOLD}회 이어져 멈췄습니다"),
        }
    }
}

/// 키 순서와 무관한 JSON 문자열.
pub(crate) fn stable_json(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap_or_default(),
                        stable_json(&m[k])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(stable_json).collect::<Vec<_>>().join(",")
        ),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn normalize_response(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LoopGuard {
    /// 최근 호출 시그니처 (최대 2*THRESHOLD).
    calls: VecDeque<(String, String)>,
    err: Option<(String, usize)>,
    resp: Option<(String, usize)>,
}

impl LoopGuard {
    pub(crate) fn on_call(&mut self, scope: &str, tool: &str, input: &Value) -> Option<Trip> {
        let sig = format!("{scope}\u{1f}{tool}\u{1f}{}", stable_json(input));
        self.calls.push_back((sig, tool.to_string()));
        while self.calls.len() > 2 * THRESHOLD {
            self.calls.pop_front();
        }
        let n = self.calls.len();
        let last = &self.calls[n - 1].0;
        let same = self
            .calls
            .iter()
            .rev()
            .take_while(|(s, _)| s == last)
            .count();
        if same >= THRESHOLD {
            return Some(Trip::SameCall {
                tool: tool.to_string(),
            });
        }
        if n == 2 * THRESHOLD {
            let a = &self.calls[0].0;
            let b = &self.calls[1].0;
            if a != b
                && self
                    .calls
                    .iter()
                    .enumerate()
                    .all(|(i, (s, _))| s == if i % 2 == 0 { a } else { b })
            {
                return Some(Trip::PingPong {
                    a: self.calls[0].1.clone(),
                    b: self.calls[1].1.clone(),
                });
            }
        }
        None
    }

    /// 도구 결과 하나. 오류가 아니거나 짧은 오류면 ③ 카운터를 비운다.
    pub(crate) fn on_result(&mut self, tool: &str, is_error: bool, text: &str) -> Option<Trip> {
        let t = text.trim();
        if !is_error || t.chars().count() < MIN_ERROR_CHARS {
            self.err = None;
            return None;
        }
        let sig = format!("{tool}\u{1f}{t}");
        let n = match &self.err {
            Some((s, n)) if *s == sig => n + 1,
            _ => 1,
        };
        self.err = Some((sig, n));
        (n >= THRESHOLD).then(|| Trip::SameError {
            tool: tool.to_string(),
        })
    }

    /// 어시스턴트 응답 하나 (턴·재시작을 걸쳐 센다).
    pub(crate) fn on_response(&mut self, text: &str) -> Option<Trip> {
        let norm = normalize_response(text);
        if norm.is_empty() {
            return None;
        }
        let n = match &self.resp {
            Some((s, n)) if *s == norm => n + 1,
            _ => 1,
        };
        self.resp = Some((norm, n));
        (n >= THRESHOLD).then_some(Trip::SameResponse)
    }

    /// 프로세스가 끊긴 뒤 다시 이어갈 때 — ④ 응답 카운터만 남긴다.
    pub(crate) fn reset_calls(&mut self) {
        self.calls.clear();
        self.err = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn stable_json_ignores_key_order() {
        let a = json!({"b": 1, "a": {"y": [1, {"q": 2, "p": 3}], "x": null}});
        let b = json!({"a": {"x": null, "y": [1, {"p": 3, "q": 2}]}, "b": 1});
        assert_eq!(stable_json(&a), stable_json(&b));
        assert_ne!(stable_json(&json!([1, 2])), stable_json(&json!([2, 1])));
    }

    #[test]
    fn same_call_trips_at_ten_regardless_of_key_order() {
        let mut g = LoopGuard::default();
        for i in 0..9 {
            let input = if i % 2 == 0 {
                json!({"a": 1, "b": 2})
            } else {
                json!({"b": 2, "a": 1})
            };
            assert!(g.on_call("s", "Bash", &input).is_none());
        }
        assert!(matches!(
            g.on_call("s", "Bash", &json!({"a": 1, "b": 2})),
            Some(Trip::SameCall { .. })
        ));
    }

    #[test]
    fn ping_pong_trips_at_twenty() {
        let mut g = LoopGuard::default();
        for i in 0..19 {
            let t = if i % 2 == 0 { "Read" } else { "Edit" };
            assert!(g.on_call("s", t, &json!({"f": t})).is_none(), "{i}");
        }
        assert!(matches!(
            g.on_call("s", "Edit", &json!({"f": "Edit"})),
            Some(Trip::PingPong { .. })
        ));
    }

    #[test]
    fn errors_and_responses() {
        let mut g = LoopGuard::default();
        for _ in 0..9 {
            assert!(g.on_result("Bash", true, "command not found").is_none());
        }
        assert!(g.on_result("Bash", true, "command not found").is_some());
        // 짧은 오류는 세지 않는다
        let mut g = LoopGuard::default();
        for _ in 0..30 {
            assert!(g.on_result("Bash", true, "err").is_none());
        }
        let mut g = LoopGuard::default();
        for _ in 0..9 {
            assert!(g.on_response("  Same   ANSWER ").is_none());
        }
        g.reset_calls(); // 재시작을 걸쳐도 이어 센다
        assert_eq!(g.on_response("same answer"), Some(Trip::SameResponse));
    }

    /// 선언적 판정: 마지막 10개가 같거나, 마지막 20개가 두 값의 교대.
    fn oracle_trips(seq: &[(String, Value)]) -> bool {
        let sig = |p: &(String, Value)| format!("{}{}", p.0, stable_json(&p.1));
        let n = seq.len();
        if n >= THRESHOLD {
            let last: Vec<String> = seq[n - THRESHOLD..].iter().map(sig).collect();
            if last.iter().all(|s| *s == last[0]) {
                return true;
            }
        }
        if n >= 2 * THRESHOLD {
            let w: Vec<String> = seq[n - 2 * THRESHOLD..].iter().map(sig).collect();
            if w[0] != w[1] && w.iter().enumerate().all(|(i, s)| *s == w[i % 2]) {
                return true;
            }
        }
        false
    }

    fn call() -> impl Strategy<Value = (String, Value)> {
        (prop::sample::select(vec!["Bash", "Read", "Edit"]), 0..2i64)
            .prop_map(|(t, v)| (t.to_string(), json!({"v": v, "k": "x"})))
    }

    proptest! {
        /// 판정이 오라클과 정확히 같다 (건전성 + 완전성). 처음 트립에서 멈춘다.
        #[test]
        fn matches_oracle(seq in prop::collection::vec(call(), 0..200)) {
            let mut g = LoopGuard::default();
            for i in 0..seq.len() {
                let tripped = g.on_call("s", &seq[i].0, &seq[i].1).is_some();
                prop_assert_eq!(tripped, oracle_trips(&seq[..=i]), "at {}", i);
                if tripped { break; }
            }
        }

        /// 서로 다른 호출은 몇 번이든 끊지 않는다 (총 호출 수 무제한).
        #[test]
        fn never_limits_distinct_calls(n in 1usize..2000) {
            let mut g = LoopGuard::default();
            for i in 0..n {
                let input = json!({"command": format!("echo {}", i)});
                let a = g.on_call("s", "Bash", &input).is_none();
                let b = g.on_result("Bash", false, "ok").is_none();
                let step = format!("step {}", i);
                let c = g.on_response(&step).is_none();
                prop_assert!(a && b && c);
            }
        }

        /// 키 순서를 섞어도 같은 시그니처.
        #[test]
        fn key_order_invariant(keys in prop::collection::btree_set("[a-z]{1,4}", 1..8)) {
            let fwd: serde_json::Map<String, Value> = keys.iter().map(|k| (k.clone(), json!(k.len()))).collect();
            let rev: serde_json::Map<String, Value> = keys.iter().rev().map(|k| (k.clone(), json!(k.len()))).collect();
            prop_assert_eq!(stable_json(&Value::Object(fwd)), stable_json(&Value::Object(rev)));
        }

        /// 같은 오류도 성공 결과가 한 번 끼면 처음부터 다시 센다.
        #[test]
        fn success_resets_error_streak(k in 1usize..9) {
            let mut g = LoopGuard::default();
            for _ in 0..k { prop_assert!(g.on_result("Bash", true, "boom boom boom").is_none()); }
            g.on_result("Bash", false, "fine");
            for _ in 0..THRESHOLD - 1 { prop_assert!(g.on_result("Bash", true, "boom boom boom").is_none()); }
            prop_assert!(g.on_result("Bash", true, "boom boom boom").is_some());
        }
    }
}
