//! 서버 쪽 문구. 화면(TS)과 **같은 JSON** 을 읽는다.
//!
//! 문법은 ICU MessageFormat 의 쓰는 부분만: `{name}` · `{n, plural, =0 {…} one {…} other {…}}`(`#` = 수) ·
//! `{x, select, a {…} other {…}}` · `'{'` 따옴표. 화면의 `intl-messageformat` 과 같은 결과인지는
//! `locales/_fixtures.json` 을 두 쪽 시험이 함께 확인한다.

mod message;
mod plural;

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use serde_json::Value;

pub use message::{Message, ParseError};
pub use plural::{PluralCategory, categories, plural_category};

mod generated {
    include!(concat!(env!("OUT_DIR"), "/catalog.rs"));
}

pub const BASE: &str = "en";

#[derive(Debug, Clone, Deserialize)]
pub struct Languages {
    pub base: String,
    pub required: Vec<String>,
}

pub fn languages() -> Languages {
    serde_json::from_str(generated::LANGUAGES_JSON).expect("languages.json")
}

/// 7개 언어 코드 (정본 `locales/languages.json`).
pub fn supported() -> Vec<String> {
    languages().required
}

pub fn match_language(tag: &str) -> Option<String> {
    let t = tag.trim().replace('_', "-");
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let supported = supported();
    if let Some(s) = supported.iter().find(|s| s.to_ascii_lowercase() == lower) {
        return Some(s.clone());
    }
    let primary = lower.split('-').next().unwrap_or("");
    let pick = match primary {
        "zh" => "zh-Hans",
        "pt" => "pt-BR",
        other => other,
    };
    supported.into_iter().find(|s| s == pick)
}

/// 언어 결정: 설정 → OS 언어 → `en`.
pub fn resolve_language(configured: Option<&str>, system: Option<&str>) -> String {
    configured
        .and_then(match_language)
        .or_else(|| system.and_then(match_language))
        .unwrap_or_else(|| BASE.to_string())
}

/// 글에 그 언어의 글자가 있는가. 글자로 가릴 수 없는 언어(라틴 문자를 쓰는 언어)는 `None`.
/// 일본어는 가나로 본다(한자만으로는 중국어와 가를 수 없다).
pub fn has_script(code: &str, text: &str) -> Option<bool> {
    let in_range = |ranges: &[(char, char)]| {
        text.chars()
            .any(|c| ranges.iter().any(|(a, b)| (*a..=*b).contains(&c)))
    };
    match code {
        "ko" => Some(in_range(&[('가', '힣'), ('ᄀ', 'ᇿ'), ('ㄱ', 'ㆎ')])),
        "ja" => Some(in_range(&[('ぁ', 'ゟ'), ('゠', 'ヿ')])),
        "zh-Hans" => Some(in_range(&[('一', '鿿')])),
        _ => None,
    }
}

/// 모델에게 알려 줄 언어 이름 (예: Korean (`ko`)). 코드만 주면 덜 따른다.
pub fn language_label(code: &str) -> String {
    let name = match code {
        "ko" => "Korean",
        "ja" => "Japanese",
        "zh-Hans" => "Simplified Chinese",
        "es" => "Spanish",
        "fr" => "French",
        "pt-BR" => "Brazilian Portuguese",
        "en" => "English",
        other => return format!("the language with code `{other}`"),
    };
    format!("{name} (`{code}`)")
}

/// 문구 카탈로그. 키는 `<이름공간>.<점 경로>`.
pub struct Catalog {
    // lang → key → 원문
    by_lang: HashMap<String, HashMap<String, String>>,
}

impl Catalog {
    pub fn embedded() -> Self {
        let mut by_lang: HashMap<String, HashMap<String, String>> = HashMap::new();
        for (lang, ns, text) in generated::FILES {
            let map: BTreeMap<String, Value> =
                serde_json::from_str(text).unwrap_or_else(|e| panic!("{lang}/{ns}.json: {e}"));
            let dst = by_lang.entry((*lang).to_string()).or_default();
            for (k, v) in map {
                if let Value::String(s) = v {
                    dst.insert(format!("{ns}.{k}"), s);
                }
            }
        }
        Self { by_lang }
    }

    pub fn langs(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.by_lang.keys().map(String::as_str).collect();
        v.sort();
        v
    }

    pub fn keys(&self, lang: &str) -> Vec<&str> {
        let mut v: Vec<&str> = self
            .by_lang
            .get(lang)
            .map(|m| m.keys().map(String::as_str).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    pub fn raw(&self, lang: &str, key: &str) -> Option<&str> {
        self.by_lang.get(lang)?.get(key).map(String::as_str)
    }

    /// 번역한다. 그 언어에 없으면 `en`, 그래도 없으면 키 그대로.
    pub fn t(&self, lang: &str, key: &str, vars: &Vars) -> String {
        let (src, used_lang) = match self.raw(lang, key) {
            Some(s) => (s, lang),
            None => match self.raw(BASE, key) {
                Some(s) => (s, BASE),
                None => return key.to_string(),
            },
        };
        match Message::parse(src) {
            Ok(m) => m.format(used_lang, vars),
            Err(_) => src.to_string(),
        }
    }
}

pub type Vars = BTreeMap<String, Value>;

/// `vars!{"count" => 3, "file" => "a.txt"}`
#[macro_export]
macro_rules! vars {
    () => { $crate::Vars::new() };
    ($($k:expr => $v:expr),+ $(,)?) => {{
        let mut m = $crate::Vars::new();
        $( m.insert(($k).to_string(), ::serde_json::json!($v)); )+
        m
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_tell_languages_apart() {
        assert_eq!(has_script("ko", "마감은 D+2"), Some(true));
        assert_eq!(has_script("ko", "The close is D+2"), Some(false));
        assert_eq!(has_script("ja", "締めはD+2とする"), Some(true));
        assert_eq!(has_script("ja", "마감은 D+2"), Some(false));
        assert_eq!(has_script("zh-Hans", "结算"), Some(true));
        assert_eq!(has_script("fr", "La clôture"), None);
        assert_eq!(has_script("en", "마감"), None);
    }

    #[test]
    fn language_matching() {
        assert_eq!(match_language("zh-CN").as_deref(), Some("zh-Hans"));
        assert_eq!(match_language("zh_SG").as_deref(), Some("zh-Hans"));
        assert_eq!(match_language("pt-PT").as_deref(), Some("pt-BR"));
        assert_eq!(match_language("es-MX").as_deref(), Some("es"));
        assert_eq!(match_language("ko-KR").as_deref(), Some("ko"));
        assert_eq!(match_language("de-DE"), None);
        assert_eq!(resolve_language(None, Some("de")), "en");
        assert_eq!(resolve_language(Some("ja"), Some("ko")), "ja");
        assert_eq!(resolve_language(Some(""), Some("fr-CA")), "fr");
    }

    #[test]
    fn every_supported_language_has_a_name() {
        for code in supported() {
            let label = language_label(&code);
            assert!(
                label.ends_with(&format!("(`{code}`)")),
                "{code} has no name: {label}"
            );
        }
        assert_eq!(language_label("ko"), "Korean (`ko`)");
    }

    #[test]
    fn falls_back_to_english_then_key() {
        let c = Catalog::embedded();
        assert_eq!(c.t("ko", "no.such.key", &vars!()), "no.such.key");
    }
}
