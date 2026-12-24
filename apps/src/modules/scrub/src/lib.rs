//! 비밀 정보 제거. 외부 원문·Run 단계 로그·트랜스크립트를 저장하거나 보여 주기 전에 반드시 거친다.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

pub const MASK: &str = "[REDACTED]";

static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"xox[abprs]-[A-Za-z0-9-]{10,}",
        r"gh[pousr]_[A-Za-z0-9]{30,}",
        r"github_pat_[A-Za-z0-9_]{40,}",
        r"lin_(?:api|oauth)_[A-Za-z0-9]{20,}",
        r"secret_[A-Za-z0-9]{40,}",
        r"ntn_[A-Za-z0-9]{40,}",
        r"figd_[A-Za-z0-9_-]{30,}",
        r"sk-ant-[A-Za-z0-9_-]{20,}",
        r"sk-[A-Za-z0-9_-]{32,}",
        r"AKIA[0-9A-Z]{16}",
        r"ASIA[0-9A-Z]{16}",
        r"AIza[0-9A-Za-z_-]{35}",
        r"ya29\.[0-9A-Za-z_-]{20,}",
        r"eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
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

/// JSON 안의 문자열 값을 모두 [`scrub`].
pub fn scrub_value(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(scrub(s)),
        Value::Array(a) => Value::Array(a.iter().map(scrub_value).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, x)| (k.clone(), scrub_value(x))).collect())
        }
        o => o.clone(),
    }
}

pub fn has_secret(text: &str) -> bool {
    scrub(text) != text
}

/// 메일 주소를 가린 자리.
pub const EMAIL_MASK: &str = "[email]";

static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}")
        .expect("email pattern")
});

/// [`scrub`] 에 더해 메일 주소와 홈 폴더 경로(사용자 이름이 들어 있다)도 가린다. 로그를 다른 곳에 옮겨 적을 때 쓴다.
pub fn scrub_personal(text: &str, home: &str) -> String {
    let mut out = EMAIL.replace_all(&scrub(text), EMAIL_MASK).into_owned();
    if home.len() > 1 {
        out = out.replace(home, "~");
    }
    out
}

/// 한 줄 요약 (Run 단계 로그 저장용). 비밀을 가린 뒤 자른다.
pub fn scrubbed_line(text: &str, max: usize) -> String {
    tting_task_manager_base::text::clip_line(&scrub(text), max)
}

/// 인증번호를 가린 자리.
pub const CODE_MASK: &str = "[hidden code]";

/// 인증번호를 보내는 글에 쓰는 말.
static CODE_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)인증\s*(?:번호|코드)|(?:확인|보안|승인|로그인)\s*(?:번호|코드)|일회용|임시\s*비밀번호|\bOTP\b|one[- ]?time|passcode|(?:verification|security|confirmation|authentication|access|login|sign[- ]?in|2FA)\s+(?:code|pin)|\bcode\s+is\b|\bis\s+your\b.{0,40}\bcode\b|認証(?:番号|コード)|確認(?:番号|コード)|ワンタイム|验证码|驗證碼|动态密码|c[oó]digo|code\s+(?:de\s+)?(?:v[ée]rification|s[ée]curit[ée]|confirmation|connexion)",
    )
    .expect("code words")
});

/// 숫자 묶음 하나나 가운데를 띄운 둘(`123 456`). 앞에 글자가 붙은 것(`G-123456`)도.
static DIGITS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?P<head>[A-Z]{1,3}-)?(?P<a>\d+)(?:(?P<gap>[ -])(?P<b>\d+))?").expect("digits")
});

/// 문자로 온 인증번호(4~8자리)를 가린다. 인증번호를 보내는 글로 보이지 않으면 그대로 둔다.
pub fn hide_codes(text: &str) -> String {
    if !CODE_WORDS.is_match(text) {
        return text.to_string();
    }
    let hide = |c: &regex::Captures<'_>| {
        let part = |k: &str| c.name(k).map_or("", |m| m.as_str());
        let (head, a, gap, b) = (part("head"), part("a"), part("gap"), part("b"));
        let half = |s: &str| (3..=4).contains(&s.len());
        if half(a) && half(b) {
            return CODE_MASK.to_string();
        }
        let one = |head: &str, s: &str| match s.len() {
            4..=8 => CODE_MASK.to_string(),
            _ => format!("{head}{s}"),
        };
        format!("{}{gap}{}", one(head, a), one("", b))
    };
    DIGITS.replace_all(text, hide).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_codes_only_in_messages_that_send_one() {
        for (text, want) in [
            (
                "[Acme] 인증번호 482913 을 입력해 주세요",
                "[Acme] 인증번호 [hidden code] 을 입력해 주세요",
            ),
            (
                "인증번호는 482913입니다.",
                "인증번호는 [hidden code]입니다.",
            ),
            (
                "Your verification code is 482 913.",
                "Your verification code is [hidden code].",
            ),
            (
                "G-482913 is your Acme verification code.",
                "[hidden code] is your Acme verification code.",
            ),
            ("認証コード：4829", "認証コード：[hidden code]"),
            (
                "【Acme】验证码482913，5分钟内有效",
                "【Acme】验证码[hidden code]，5分钟内有效",
            ),
            (
                "인증번호 482913 10분 안에 입력",
                "인증번호 [hidden code] 10분 안에 입력",
            ),
            ("Tu código es 4829", "Tu código es [hidden code]"),
        ] {
            assert_eq!(hide_codes(text), want);
        }
        for same in [
            "내일 2026년 12월 22일 1200호에서 봐요",
            "Order 48291355 has shipped",
            "점심 1200원",
        ] {
            assert_eq!(hide_codes(same), same);
        }
    }

    #[test]
    fn hides_mail_addresses_and_the_home_folder() {
        // 가짜 토큰은 레포 비밀 검사에 걸리지 않게 실행 중에 조립한다.
        let token = "abcdef".repeat(2);
        assert_eq!(
            scrub_personal(
                &format!(
                    "account=mina@brightmart.example path=/Users/mina/.tting/logs token={token}"
                ),
                "/Users/mina"
            ),
            "account=[email] path=~/.tting/logs token=[REDACTED]"
        );
        assert_eq!(scrub_personal("/var/log 1/2", "/"), "/var/log 1/2");
    }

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
