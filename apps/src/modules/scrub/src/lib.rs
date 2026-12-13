//! 비밀 정보 제거. 외부 원문·Run 단계 로그·트랜스크립트를 저장하거나 보여 주기 전에 반드시 거친다.

use std::sync::LazyLock;

use regex::Regex;

pub const MASK: &str = "[REDACTED]";

static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // Slack
        r"xox[abprs]-[A-Za-z0-9-]{10,}",
        // GitHub
        r"gh[pousr]_[A-Za-z0-9]{30,}",
        r"github_pat_[A-Za-z0-9_]{40,}",
        // Linear / Notion / OpenAI / Anthropic
        r"lin_(?:api|oauth)_[A-Za-z0-9]{20,}",
        r"secret_[A-Za-z0-9]{40,}",
        r"ntn_[A-Za-z0-9]{40,}",
        r"sk-ant-[A-Za-z0-9_-]{20,}",
        r"sk-[A-Za-z0-9_-]{32,}",
        // AWS
        r"AKIA[0-9A-Z]{16}",
        r"ASIA[0-9A-Z]{16}",
        // Google
        r"AIza[0-9A-Za-z_-]{35}",
        r"ya29\.[0-9A-Za-z_-]{20,}",
        // JWT
        r"eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
        // PEM
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("scrub pattern"))
    .collect()
});

/// `KEY=value` · `"password": "..."` 형태의 값만 가린다.
static ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?:api[_-]?key|secret|token|password|passwd|client[_-]?secret|authorization)\s*["']?\s*[:=]\s*["']?)([^\s"',]{6,})"#)
        .expect("assign pattern")
});

static BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(bearer\s+)[A-Za-z0-9._~+/=-]{12,}").expect("bearer pattern")
});

pub fn scrub(text: &str) -> String {
    let mut out = text.to_string();
    for re in PATTERNS.iter() {
        out = re.replace_all(&out, MASK).into_owned();
    }
    out = BEARER
        .replace_all(&out, format!("${{1}}{MASK}"))
        .into_owned();
    out = ASSIGN
        .replace_all(&out, format!("${{1}}{MASK}"))
        .into_owned();
    out
}

pub fn has_secret(text: &str) -> bool {
    scrub(text) != text
}

/// 한 줄 요약 (Run 단계 로그 저장용). 비밀을 가린 뒤 자른다.
pub fn scrubbed_line(text: &str, max: usize) -> String {
    let s = scrub(text);
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    tting_os_base::text::clip(&one, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_known_tokens() {
        // 시험용 가짜 토큰은 레포 비밀 검사에 걸리지 않게 실행 중에 조립한다.
        let s = format!(
            "slack {}-1234567890-abcdefghij and gh {}_{}",
            "xoxb", "ghp", "abcdefghijklmnopqrstuvwxyz0123456789"
        );
        let out = scrub(&s);
        assert!(!out.contains("xoxb-"));
        assert!(!out.contains("ghp_"));
        assert_eq!(out.matches(MASK).count(), 2);
    }

    #[test]
    fn masks_assignments_keeps_key() {
        let out = scrub(&format!(
            "APP_CLIENT_{}=abcdef123456 and password: hunter2hunter2",
            "SECRET"
        ));
        assert!(out.contains("APP_CLIENT_SECRET=[REDACTED]"));
        assert!(out.contains("password: [REDACTED]"));
    }

    #[test]
    fn idempotent() {
        let s = format!(
            "Authorization: Bearer abcdefghijklmnop.qrstuv {}ABCDEFGHIJKLMNOP",
            "AKIA"
        );
        let once = scrub(&s);
        assert_eq!(scrub(&once), once);
    }

    #[test]
    fn plain_text_untouched() {
        let s = "오늘 회의에서 캐시 TTL 을 5분으로 정했다.";
        assert_eq!(scrub(s), s);
    }
}
