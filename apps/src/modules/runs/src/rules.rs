//! Run 에 서버가 강제하는 규칙. 순수 함수라 시험이 쉽다.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_os_base::{AppError, AppResult};

/// `why` 최소 길이.
pub const MIN_WHY_CHARS: usize = 40;
/// 결과 없는 턴에 이어가기 지시 최대 횟수.
pub const MAX_NUDGES: i32 = 2;
/// 서버 재시작 자동 복구 상한.
pub const MAX_RESUMES: i32 = 3;
/// 티켓 먼저 만드는 기준 (분).
pub const TICKET_MINUTES: i32 = 60;
pub const START_NOTE_CHARS: usize = 4_000;
pub const START_TEXT_CHARS: usize = 8_000;
pub const PAST_RESULT_CHARS: usize = 300;
pub const PAST_LIMIT: i64 = 3;

pub const LIVE: [&str; 4] = ["queued", "planning", "working", "waiting"];
pub const STATES: [&str; 7] = [
    "queued", "planning", "working", "waiting", "done", "failed", "stopped",
];
pub const KINDS: [&str; 4] = ["doc", "code", "reply", "other"];

/// Run 역할: 기본 역할(developer · design · pm) 또는 설정 → 작업 설계의 내 역할
pub fn check_role(cfg: &tting_os_config::Config, role: &str) -> AppResult<()> {
    if cfg.role_known(role) {
        Ok(())
    } else {
        Err(AppError::invalid(format!(
            "unknown role: {role} (developer · design · pm or a custom role)"
        )))
    }
}

static SAFE_BRANCH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._/-]{0,99}$").expect("branch re"));
static PR_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+/pull/\d+/?$").expect("pr re")
});
static SAFE_REPO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$").expect("repo re"));

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Question {
    pub question: String,
    pub why: String,
    pub assumed: String,
}

/// `questions` 검증: 항목마다 `why` 40자 이상.
pub fn check_questions(v: Option<&Value>) -> AppResult<Vec<Question>> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return Ok(vec![]);
    };
    let qs: Vec<Question> = serde_json::from_value(v.clone())
        .map_err(|e| AppError::invalid(format!("questions format: {e}")))?;
    for (i, q) in qs.iter().enumerate() {
        if q.question.trim().is_empty() {
            return Err(AppError::invalid(format!(
                "questions[{i}].question is empty"
            )));
        }
        let n = q.why.trim().chars().count();
        if n < MIN_WHY_CHARS {
            return Err(AppError::invalid(format!(
                "questions[{i}].why has {n} characters; explain why a person must decide in at least {MIN_WHY_CHARS}"
            )));
        }
    }
    Ok(qs)
}

pub fn check_branch(b: &str) -> AppResult<()> {
    let bad = !SAFE_BRANCH.is_match(b)
        || b.contains("..")
        || b.contains("//")
        || b.ends_with('/')
        || b.ends_with(".lock")
        || b.contains("/.");
    if bad {
        Err(
            AppError::invalid(format!("invalid branch name: {b}")).keyed(
                "server.error.invalid_branch",
                "branch",
                b,
            ),
        )
    } else {
        Ok(())
    }
}

/// project 참조 `'{workspace}/{project}'` (09 B1). 두 이름 모두 폴더 이름으로 쓸 수 있어야 한다.
pub fn check_project(r: &str) -> AppResult<()> {
    let ok = tting_os_config::split_project_ref(r).is_some_and(|(w, p)| {
        [w, p]
            .iter()
            .all(|x| SAFE_REPO.is_match(x) && !x.contains(".."))
    });
    if ok {
        Ok(())
    } else {
        Err(
            AppError::invalid(format!("invalid project (expected workspace/project): {r}")).keyed(
                "server.error.invalid_project",
                "project",
                r,
            ),
        )
    }
}

pub fn check_pr_url(u: &str) -> AppResult<()> {
    if PR_URL.is_match(u.trim()) {
        Ok(())
    } else {
        Err(AppError::invalid(format!("not a GitHub PR URL: {u}")))
    }
}

/// 디자인 시안: 절대 경로 + `.html` + 실제 파일.
pub fn check_preview(p: &str) -> AppResult<()> {
    let path = Path::new(p);
    if !path.is_absolute() {
        return Err(AppError::invalid("preview must be an absolute path"));
    }
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("html"))
        != Some(true)
    {
        return Err(AppError::invalid("preview must be an .html file"));
    }
    if !path.is_file() {
        return Err(AppError::invalid(format!("preview file not found: {p}")));
    }
    Ok(())
}

pub fn needs_ticket(estimate: Option<i32>, has_ticket: bool, origin: &str) -> bool {
    estimate.unwrap_or(0) > TICKET_MINUTES
        && !has_ticket
        && !matches!(origin, "schedule" | "trigger")
}

/// 중복 Run 판정용 명세 정규화.
pub fn normalize_note(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// 미리보기 HTML 에서 스크립트를 뺀다 (`<script>` · `on*=` 속성 · `javascript:` URL · `<iframe>`/`<object>`/`<embed>`).
pub fn strip_scripts(html: &str) -> String {
    static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<script\b.*?</script\s*>|<script\b[^>]*/?>").expect("re")
    });
    static EMBED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<iframe\b.*?</iframe\s*>|<object\b.*?</object\s*>|<embed\b.*?</embed\s*>|</?(iframe|object|embed)\b[^>]*>").expect("re")
    });
    static ON_ATTR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).expect("re")
    });
    static JS_URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(href|src|action)\s*=\s*(["']?)\s*javascript:[^"'\s>]*"#).expect("re")
    });
    let s = SCRIPT.replace_all(html, "");
    let s = EMBED.replace_all(&s, "");
    let s = ON_ATTR.replace_all(&s, "");
    JS_URL.replace_all(&s, "$1=$2#").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn questions_need_long_why() {
        let short = json!([{"question": "q", "why": "짧음", "assumed": "a"}]);
        assert!(matches!(
            check_questions(Some(&short)),
            Err(AppError::Invalid(_))
        ));
        let ok = json!([{"question": "q", "why": "이 값은 운영 정책이라 사람이 정해야 하고 잘못 고르면 광고 노출이 바로 바뀐다", "assumed": "a"}]);
        assert_eq!(check_questions(Some(&ok)).unwrap().len(), 1);
        assert!(check_questions(None).unwrap().is_empty());
        assert!(check_questions(Some(&json!("x"))).is_err());
    }

    #[test]
    fn branches_and_urls() {
        for b in ["feat/x", "fix-1.2", "alex/ADS-1_a"] {
            assert!(check_branch(b).is_ok(), "{b}");
        }
        for b in [
            "../x", "-x", "a..b", "a b", "a/", "x.lock", "a//b", "a/.b", "a;rm",
        ] {
            assert!(check_branch(b).is_err(), "{b}");
        }
        assert!(check_pr_url("https://github.com/o/r/pull/12").is_ok());
        assert!(check_pr_url("https://github.com/o/r/issues/12").is_err());
        assert!(check_pr_url("http://github.com/o/r/pull/1").is_err());
        assert!(check_project("acme/ads-api").is_ok());
        assert!(check_project("ads-api").is_err());
        assert!(check_project("acme/../etc").is_err());
        assert!(check_project("../x/y").is_err());
    }

    #[test]
    fn preview_paths() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("p.html");
        std::fs::write(&f, "<html/>").unwrap();
        assert!(check_preview(f.to_str().unwrap()).is_ok());
        assert!(check_preview("rel/p.html").is_err());
        assert!(check_preview(d.path().join("none.html").to_str().unwrap()).is_err());
        let t = d.path().join("p.txt");
        std::fs::write(&t, "x").unwrap();
        assert!(check_preview(t.to_str().unwrap()).is_err());
    }

    #[test]
    fn ticket_rule() {
        assert!(needs_ticket(Some(90), false, "app"));
        assert!(!needs_ticket(Some(90), true, "app"));
        assert!(!needs_ticket(Some(90), false, "schedule"));
        assert!(!needs_ticket(Some(60), false, "app"));
    }

    #[test]
    fn strips_scripts() {
        let h = r#"<div data-anchor="a" onclick="x()">hi<script>alert(1)</script><a href="javascript:evil()">l</a><iframe src="x"></iframe></div>"#;
        let s = strip_scripts(h);
        assert!(!s.contains("script"));
        assert!(!s.contains("onclick"));
        assert!(!s.contains("javascript:"));
        assert!(!s.contains("iframe"));
        assert!(s.contains(r#"data-anchor="a""#));
    }
}
