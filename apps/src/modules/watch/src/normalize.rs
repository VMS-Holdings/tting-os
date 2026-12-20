//! 무비용 변화 감지 — 비본질 값(스크립트·스타일·시각·반응 수)을 지운 뒤 SHA-256.

use std::sync::LazyLock;

use regex::Regex;

static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(script|style|noscript|template)\b.*?</(script|style|noscript|template)\s*>")
        .unwrap()
});
static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)</?(p|div|br|li|tr|h[1-6]|section|article|pre|table|ul|ol)\b[^>]*>").unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
static TIMESTAMPS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // ISO 시각 · 날짜+시각
        r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:?\d{2})?",
        // 시:분(:초)
        r"\b\d{1,2}:\d{2}(:\d{2})?\s*(AM|PM|am|pm)?\b",
        // 상대 시각
        r"(?i)\b\d+\s*(seconds?|secs?|minutes?|mins?|hours?|hrs?|days?|weeks?|months?|years?)\s+ago\b",
        r"\d+\s*(초|분|시간|일|주|개월|년)\s*전",
        r"(?i)\b(just now|yesterday|today)\b|방금|어제",
        // 유닉스 시각 (10~13자리) · Slack ts
        r"\b\d{10}(\.\d{3,6}|\d{3})?\b",
        // 반응 수 · 조회수
        r"(?i)\b\d+\s*(reactions?|views?|likes?|comments?)\b",
        r"\d+\s*(명이 봄|회 조회|개의 반응)",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\u{a0}]+").unwrap());

/// 본문 상한 (저장·비교).
pub const MAX_CHARS: usize = 200_000;

/// HTML → 텍스트 (스크립트·스타일 제거).
pub fn html_text(html: &str) -> String {
    let s = SCRIPT.replace_all(html, " ");
    let s = COMMENT.replace_all(&s, " ");
    let s = BLOCK.replace_all(&s, "\n");
    let s = TAG.replace_all(&s, " ");
    decode_entities(&s)
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// 종류별 정규화. web 은 HTML 로 보고 태그를 걷어 낸다. 나머지는 읽기 API 가 만든 텍스트.
pub fn normalize(kind: &str, raw: &str) -> String {
    let text = if kind == "web" {
        html_text(raw)
    } else {
        raw.to_string()
    };
    let mut s = text;
    for re in TIMESTAMPS.iter() {
        s = re.replace_all(&s, " ").into_owned();
    }
    let lines: Vec<String> = s
        .lines()
        .map(|l| SPACES.replace_all(l.trim(), " ").into_owned())
        .filter(|l| !l.is_empty())
        .collect();
    let mut out = lines.join("\n");
    if out.len() > MAX_CHARS {
        let mut cut = MAX_CHARS;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
    }
    out
}

#[cfg(test)]
fn checksum(kind: &str, raw: &str) -> String {
    tting_task_manager_base::hash::sha256_hex(normalize(kind, raw))
}

/// 정규화 텍스트 사이 줄 단위 차이 (사라진 줄 `- `, 새 줄 `+ `). 상한 글자 수.
pub fn line_diff(old: &str, new: &str, max: usize) -> String {
    use std::collections::HashSet;
    let o: HashSet<&str> = old.lines().collect();
    let n: HashSet<&str> = new.lines().collect();
    let mut out = String::new();
    for l in old.lines().filter(|l| !n.contains(l)) {
        out.push_str("- ");
        out.push_str(l);
        out.push('\n');
    }
    for l in new.lines().filter(|l| !o.contains(l)) {
        out.push_str("+ ");
        out.push_str(l);
        out.push('\n');
    }
    if out.len() > max {
        let mut cut = max;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("\n…");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn web_strips_noise() {
        let a = "<html><script>var t=1</script><style>.a{}</style><p>배포 일정</p><span>2026-12-12T10:00:00Z</span><p>3 minutes ago</p></html>";
        let b = "<html><script>var t=2; track()</script><p>배포  일정</p><span>2026-12-13T11:11:11Z</span><p>5 minutes ago</p></html>";
        assert_eq!(checksum("web", a), checksum("web", b));
        assert_ne!(checksum("web", a), checksum("web", "<p>배포 연기</p>"));
        assert_eq!(normalize("web", a), "배포 일정");
    }

    #[test]
    fn diff_lines() {
        let d = line_diff("a\nb\nc", "a\nc\nd", 1000);
        assert_eq!(d, "- b\n+ d\n");
    }

    proptest! {
        // 정규화는 멱등.
        #[test]
        fn idempotent(s in "[a-z가-힣0-9 :<>/\\-\n]{0,200}") {
            let n = normalize("slack", &s);
            prop_assert_eq!(normalize("slack", &n), n);
        }

        // 시각·공백·스크립트만 다르면 체크섬이 같다.
        #[test]
        fn ignores_noise(words in prop::collection::vec("[a-z가-힣]{1,8}", 1..20), h in 0u32..24, m in 0u32..60, js in "[a-z=;() ]{0,40}", pad in 1usize..5) {
            let body = words.join(" ");
            let a = format!("<p>{body}</p><script>{js}</script><i>{h:02}:{m:02}</i>");
            let b = format!("<p>{}</p><i>2026-01-02 03:04</i>", words.join(&" ".repeat(pad)));
            prop_assert_eq!(checksum("web", &a), checksum("web", &b));
        }

        // 본문 단어가 바뀌면 체크섬도 바뀐다.
        #[test]
        fn detects_change(words in prop::collection::vec("[a-z]{3,8}", 1..10), extra in "[a-z]{3,8}") {
            let a = words.join(" ");
            let b = format!("{a} {extra}x");
            prop_assert_ne!(checksum("linear", &a), checksum("linear", &b));
        }
    }
}
