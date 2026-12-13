//! 본문 속 URL 뽑기 (`meta.links` — watch 가 자동 감시에 쓴다).

use std::sync::LazyLock;

use regex::Regex;

static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"https?://[^\s<>()\[\]{}"'`|]+"#).expect("url regex"));

/// 나온 순서대로, 겹침 없이. 끝 문장부호는 뗀다.
pub fn extract(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in URL.find_iter(text) {
        let u = m
            .as_str()
            .trim_end_matches(['.', ',', ';', ':', '!', '?', '>', '*', '_']);
        if u.len() > "https://".len() && !out.iter().any(|x| x == u) {
            out.push(u.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_dedups() {
        let t = "봐 주세요 https://linear.app/x/issue/AD-1. 그리고 (https://github.com/a/b/pull/3), https://linear.app/x/issue/AD-1";
        assert_eq!(
            extract(t),
            vec![
                "https://linear.app/x/issue/AD-1",
                "https://github.com/a/b/pull/3"
            ]
        );
        assert!(extract("링크 없음 http://").is_empty());
        assert_eq!(
            extract("<https://a.slack.com/archives/C1/p1|스레드>"),
            vec!["https://a.slack.com/archives/C1/p1"]
        );
    }
}
