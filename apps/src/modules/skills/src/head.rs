//! `SKILL.md` 머리말(`---`) 읽기.

use serde_yaml::Value;

#[derive(Debug, Clone, Default)]
pub struct Head {
    yaml: Option<Value>,
    raw: String,
}

impl Head {
    /// 머리말을 YAML 로 읽고, 따옴표 없는 `:` 처럼 YAML 이 아닌 글이면 줄 단위로 `키:` 를 찾는다.
    pub fn field(&self, key: &str) -> Option<String> {
        let value = match self.yaml.as_ref().and_then(|v| v.get(key)) {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Null) | None => self.raw.lines().find_map(|l| {
                let rest = l.strip_prefix(key)?.strip_prefix(':')?;
                Some(rest.trim().trim_matches(['"', '\'']).to_string())
            }),
            Some(other) => serde_yaml::to_string(other).ok(),
        };
        value
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    /// 쉼표로 나눈 이름들.
    pub fn names(&self, key: &str) -> Vec<String> {
        let text = self.field(key).unwrap_or_default();
        text.split(',')
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect()
    }
}

/// 머리말과 본문. 머리말이 없거나 닫히지 않았으면 글 전체가 본문이다.
pub fn split_head(text: &str) -> (Head, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|l| l.trim_end() == "---") else {
        return (Head::default(), text);
    };
    let mut raw = String::new();
    let mut at = first.len();
    for line in lines {
        at += line.len();
        if line.trim_end() == "---" {
            let yaml = serde_yaml::from_str(&raw).ok();
            return (Head { yaml, raw }, &text[at..]);
        }
        raw.push_str(line);
    }
    (Head::default(), text)
}
