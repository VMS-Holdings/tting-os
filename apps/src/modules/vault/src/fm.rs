//! 마크다운 머리말(`---` YAML) 읽기·쓰기.

use serde_yaml::{Mapping, Value};

/// 머리말 분리 결과.
#[derive(Debug, Clone)]
pub enum Front {
    /// 머리말 없음.
    None,
    Ok(Mapping),
    /// 머리말은 있으나 파싱 실패 (또는 맵이 아님).
    Err(String),
}

impl Front {
    pub fn map(&self) -> Option<&Mapping> {
        match self {
            Front::Ok(m) => Some(m),
            _ => None,
        }
    }
}

/// `(머리말, 본문)` 으로 나눈다.
pub fn split(text: &str) -> (Front, &str) {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = if let Some(r) = t.strip_prefix("---\n") {
        r
    } else if let Some(r) = t.strip_prefix("---\r\n") {
        r
    } else {
        return (Front::None, t);
    };
    let mut pos = 0;
    let mut end = None;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\n', '\r']) == "---" {
            end = Some((pos, pos + line.len()));
            break;
        }
        pos += line.len();
    }
    let Some((yaml_end, body_start)) = end else {
        return (Front::Err("머리말 닫는 `---` 가 없습니다".into()), t);
    };
    let yaml = &rest[..yaml_end];
    let body = &rest[body_start..];
    if yaml.trim().is_empty() {
        return (Front::Ok(Mapping::new()), body);
    }
    match serde_yaml::from_str::<Value>(yaml) {
        Ok(Value::Mapping(m)) => (Front::Ok(m), body),
        Ok(_) => (Front::Err("머리말이 키-값 맵이 아닙니다".into()), body),
        Err(e) => (Front::Err(format!("머리말 YAML 오류: {e}")), body),
    }
}

pub fn get<'a>(m: &'a Mapping, key: &str) -> Option<&'a Value> {
    m.get(Value::String(key.to_string()))
}

/// 문자열 값 (숫자·불리언은 문자열로).
pub fn get_str(m: &Mapping, key: &str) -> Option<String> {
    get(m, key).and_then(scalar_str)
}

pub fn scalar_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// 중첩 경로 문자열 (`time.phenomenon_at`).
pub fn get_path_str(m: &Mapping, path: &[&str]) -> Option<String> {
    let mut cur = get(m, path[0])?;
    for k in &path[1..] {
        cur = cur.as_mapping()?.get(Value::String(k.to_string()))?;
    }
    scalar_str(cur)
}

/// YAML → JSON (모르는 키 무손실 보존용).
pub fn to_json(v: &Value) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
}

/// 머리말 + 본문을 다시 쓴다.
/// JSON 객체 → 머리말 맵 (null · 빈 목록은 뺀다).
pub fn from_json(v: &serde_json::Value) -> Mapping {
    fn strip(v: &serde_json::Value) -> Option<serde_json::Value> {
        match v {
            serde_json::Value::Null => None,
            serde_json::Value::Array(a) if a.is_empty() => None,
            serde_json::Value::Array(a) => Some(serde_json::Value::Array(
                a.iter().filter_map(strip).collect(),
            )),
            serde_json::Value::Object(o) => {
                let m: serde_json::Map<String, serde_json::Value> = o
                    .iter()
                    .filter_map(|(k, x)| strip(x).map(|x| (k.clone(), x)))
                    .collect();
                (!m.is_empty()).then_some(serde_json::Value::Object(m))
            }
            o => Some(o.clone()),
        }
    }
    strip(v)
        .and_then(|x| serde_yaml::to_value(x).ok())
        .and_then(|y| y.as_mapping().cloned())
        .unwrap_or_default()
}

pub fn render(m: &Mapping, body: &str) -> String {
    let yaml = serde_yaml::to_string(&Value::Mapping(m.clone())).unwrap_or_default();
    let yaml = yaml.trim_start_matches("---\n");
    let body = body.trim_start_matches('\n');
    format!("---\n{}---\n\n{}", yaml, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_and_renders() {
        let (f, body) = split("---\ntype: fact\ntitle: x\n---\n\n본문\n");
        let m = f.map().unwrap();
        assert_eq!(get_str(m, "type").as_deref(), Some("fact"));
        assert_eq!(body.trim(), "본문");
        let again = render(m, body);
        let (f2, b2) = split(&again);
        assert_eq!(get_str(f2.map().unwrap(), "title").as_deref(), Some("x"));
        assert_eq!(b2.trim(), "본문");
    }

    #[test]
    fn errors() {
        assert!(matches!(split("no front").0, Front::None));
        assert!(matches!(split("---\ntype: [\n---\n").0, Front::Err(_)));
        assert!(matches!(split("---\ntype: x\n").0, Front::Err(_)));
        assert!(matches!(split("---\n- a\n---\n").0, Front::Err(_)));
    }
}
