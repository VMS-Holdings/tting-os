//! 내보내기 한 쪽. 글자 수가 `budget` 을 넘으면 끊고, 이어 읽을 자리를 돌려준다.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Kind;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Page {
    pub records: Vec<Value>,
    /// 다음 쪽의 `after`. 없으면 이 종류를 다 읽었다.
    pub next: Option<String>,
}

pub struct PageBuilder {
    kind: Kind,
    budget: usize,
    used: usize,
    records: Vec<Value>,
}

impl PageBuilder {
    pub fn new(kind: Kind, budget: usize) -> Self {
        Self {
            kind,
            budget,
            used: 0,
            records: Vec::new(),
        }
    }

    /// `record` 를 붙이고 비밀값을 가리고 빈 값을 뺀 뒤 담는다. 더 담아도 되면 `true`.
    pub fn push(&mut self, v: Value) -> bool {
        let mut out = Map::new();
        out.insert("record".into(), json!(self.kind.name()));
        if let Value::Object(m) = clean(&v) {
            out.extend(m);
        }
        let v = Value::Object(out);
        self.used += v.to_string().len();
        self.records.push(v);
        self.used < self.budget
    }

    /// 지금 담은 것 뒤에 더 담을 수 있는 크기.
    pub fn room(&self) -> usize {
        self.budget.saturating_sub(self.used)
    }

    pub fn finish(self, next: Option<String>) -> Page {
        Page {
            records: self.records,
            next,
        }
    }
}

/// 이 이름의 글 값은 모양과 상관없이 가린다.
const SECRET_KEYS: [&str; 9] = [
    "password",
    "passwd",
    "secret",
    "client_secret",
    "api_key",
    "apikey",
    "access_token",
    "refresh_token",
    "authorization",
];

/// 글마다 비밀값을 가리고 `null` · 빈 목록 · 빈 객체를 뺀다.
fn clean(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(tting_task_manager_scrub::scrub(s)),
        Value::Array(a) => Value::Array(a.iter().map(clean).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(_, x)| !is_blank(x))
                .map(|(k, x)| {
                    let hide =
                        x.is_string() && SECRET_KEYS.contains(&k.to_ascii_lowercase().as_str());
                    let x = if hide {
                        json!(tting_task_manager_scrub::MASK)
                    } else {
                        clean(x)
                    };
                    (k.clone(), x)
                })
                .collect(),
        ),
        o => o.clone(),
    }
}

fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_secrets_drops_blanks_and_stops_at_the_budget() {
        let mut p = PageBuilder::new(Kind::Task, 160);
        let token = format!("{}_{}", "ghp", "a".repeat(36));
        assert!(p.push(json!({
            "id": "a", "title": format!("use {token}"), "due": null, "tags": [],
            "meta": {"access_token": "short", "n": 1},
        })));
        assert!(!p.push(json!({"id": "b", "title": "x".repeat(80)})));
        let page = p.finish(Some("2".into()));
        let first = &page.records[0];
        assert_eq!(first["record"], "task");
        assert_eq!(first["title"], "use [REDACTED]");
        assert_eq!(first["meta"], json!({"access_token": "[REDACTED]", "n": 1}));
        assert!(first.get("due").is_none() && first.get("tags").is_none());
    }
}
