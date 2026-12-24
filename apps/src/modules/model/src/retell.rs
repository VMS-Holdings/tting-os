//! 사람이 읽을 글이 앱 언어로 나오지 않았을 때 같은 모델에게 한 번 옮겨 쓰게 하는 요청 · 답 형식.
//! 원문이 다른 언어면 모델이 원문 언어를 따라가곤 한다. 다시 청하는 것은 부르는 쪽이 한 번만 한다.

use std::sync::LazyLock;

use serde_json::{Value, json};

/// 이보다 낱말이 적은 글은 이름 · 코드로 보고 옮겨 쓰라고 청하지 않는다.
const MIN_WORDS: usize = 3;

/// 옮겨 쓴 글 `{texts: [{i, text}]}`.
pub static SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    let text = json!({"type": "object", "properties": {"i": {"type": "integer"}, "text": {"type": "string"}}, "required": ["i", "text"]});
    json!({"type": "object", "properties": {"texts": {"type": "array", "items": text}}, "required": ["texts"]})
});

/// 한 묶음(제목 · 본문 …)을 옮겨 써야 하는가: 앱 언어가 글자로 가려지는 언어인데 묶음 어디에도 그 글자가 없고, 문장이라 할 만큼 낱말이 있다.
/// `#ads-report` · `ctrl-double-press` · `D+2` 처럼 기호 · 숫자가 낀 것은 이름 · 코드로 보고 낱말로 세지 않는다.
pub fn needed(language: &str, texts: &[&str]) -> bool {
    let all = texts.join(" ");
    let words = all
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| c.is_ascii_punctuation() && !"#@_-+/".contains(c)))
        .filter(|w| !w.is_empty() && w.chars().all(char::is_alphabetic))
        .count();
    words >= MIN_WORDS && tting_task_manager_i18n::has_script(language, &all) == Some(false)
}

pub fn request(language: &str, texts: &[String]) -> String {
    let items: Vec<Value> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"i": i, "text": t}))
        .collect();
    json!({"write_in": tting_task_manager_i18n::language_label(language), "texts": items})
        .to_string()
}

/// 답에서 `n` 개 글의 옮겨 쓴 것. 빠졌거나 빈 것은 `None` (원래 글을 그대로 둔다).
pub fn replies(out: &Value, n: usize) -> Vec<Option<String>> {
    let mut got = vec![None; n];
    for t in out
        .get("texts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let i = t.get("i").and_then(Value::as_u64).map(|i| i as usize);
        let text = t.get("text").and_then(Value::as_str).map(str::trim);
        if let (Some(i), Some(text)) = (i.filter(|i| *i < n), text.filter(|t| !t.is_empty())) {
            got[i] = Some(text.to_string());
        }
    }
    got
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sentences_in_another_script_are_asked_again() {
        assert!(needed(
            "ko",
            &["Daily billing close", "The close is D+2 now."]
        ));
        assert!(needed("ja", &["청구 마감", "마감은 집계 이틀 뒤다."]));
        assert!(
            !needed("ko", &["Billing batch", "마감은 D+2 다."]),
            "한 곳이라도 그 글자가 있으면 됐다"
        );
        assert!(!needed("ko", &["Slack #ads-report"]), "이름뿐인 글");
        assert!(!needed("ko", &["ctrl-double-press", "D+2"]), "코드뿐인 글");
        assert!(
            !needed("fr", &["Daily billing close", "The close is D+2 now."]),
            "글자로 가릴 수 없는 언어"
        );
        assert!(!needed("zh-Hans", &["每日结算", "结算在 D+2 进行。"]));
    }

    #[test]
    fn replies_keep_missing_ones_untouched() {
        let texts = vec!["a b c".to_string(), "d e f".to_string()];
        assert!(request("ko", &texts).contains("Korean"));
        let out = json!({"texts": [{"i": 1, "text": " 옮긴 글 "}, {"i": 7, "text": "x"}, {"i": 0, "text": ""}]});
        assert_eq!(replies(&out, 2), vec![None, Some("옮긴 글".to_string())]);
    }
}
