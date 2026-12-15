//! 플러그인 자기 문구 `locales/<lang>.json`. 매니페스트의 `$t:<키>` 를 이것으로 푼다.

use std::path::Path;

use serde_json::{Map, Value};

const T_PREFIX: &str = "$t:";

/// `$t:키` 의 키. 접두사가 없으면 그대로.
pub(crate) fn strip_t(s: &str) -> &str {
    s.strip_prefix(T_PREFIX).unwrap_or(s)
}

pub struct Messages(Value);

impl Messages {
    pub fn load(dir: &Path, lang: &str) -> Self {
        let read = |l: &str| -> Option<Value> {
            let t = std::fs::read_to_string(dir.join("locales").join(format!("{l}.json"))).ok()?;
            serde_json::from_str(&t).ok()
        };
        let mut v = read("en").unwrap_or(Value::Object(Map::new()));
        if lang != "en"
            && let Some(own) = read(lang)
        {
            merge(&mut v, own);
        }
        Self(v)
    }

    pub fn from_value(v: Value) -> Self {
        Self(v)
    }

    pub fn raw(&self) -> &Value {
        &self.0
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        if let Some(s) = self.0.get(key).and_then(Value::as_str) {
            return Some(s);
        }
        self.0
            .pointer(&format!("/{}", key.replace('.', "/")))
            .and_then(Value::as_str)
    }

    /// `$t:키` 면 번역, 아니면 그대로.
    pub fn text(&self, s: &str) -> String {
        match s.strip_prefix(T_PREFIX) {
            Some(k) => self.get(k).unwrap_or(k).to_string(),
            None => s.to_string(),
        }
    }

    /// `{name}` 자리표만 채운다 (플러그인 알림 문구).
    pub fn format(&self, key: &str, vars: &Map<String, Value>) -> String {
        let mut out = self.get(key).unwrap_or(key).to_string();
        for (k, v) in vars {
            let val = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            out = out.replace(&format!("{{{k}}}"), &val);
        }
        out
    }

    /// 설정 정의의 `label` · `description` · `optionLabels` 를 푼 사본.
    pub fn setting(&self, s: &Value) -> Value {
        let mut out = s.clone();
        for f in ["label", "description", "placeholder"] {
            if let Some(t) = s[f].as_str() {
                out[f] = Value::from(self.text(t));
            }
        }
        if let Some(a) = s["optionLabels"].as_array() {
            out["optionLabels"] = a
                .iter()
                .map(|x| Value::from(self.text(x.as_str().unwrap_or_default())))
                .collect();
        }
        out
    }
}

fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) if slot.is_object() && v.is_object() => merge(slot, v),
                    _ => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nested_keys_fall_back_to_en() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("locales")).unwrap();
        std::fs::write(
            d.path().join("locales/en.json"),
            r#"{"name":"Hello","settings":{"loud":"Shout","only_en":"E"},"notice":{"x":"Hi {text}"}}"#,
        )
        .unwrap();
        std::fs::write(
            d.path().join("locales/ko.json"),
            r#"{"name":"헬로","settings":{"loud":"크게"}}"#,
        )
        .unwrap();
        let m = Messages::load(d.path(), "ko");
        assert_eq!(m.text("$t:name"), "헬로");
        assert_eq!(m.text("$t:settings.loud"), "크게");
        assert_eq!(m.text("$t:settings.only_en"), "E");
        assert_eq!(m.text("plain"), "plain");
        let vars = json!({"text": "A"}).as_object().unwrap().clone();
        assert_eq!(m.format("notice.x", &vars), "Hi A");
    }
}
