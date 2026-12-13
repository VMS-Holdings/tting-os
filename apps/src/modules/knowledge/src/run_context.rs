//! Run 시작 메시지의 `rules`(고정 선호) · `related`(관련 지식) 슬롯.

use tting_os_base::AppResult;
use tting_os_db::sqlx;
use tting_os_runtime::Ctx;
use tting_os_search::Truth;

use crate::service::{SearchReq, hybrid_search};

/// 프로필 최대 20건 / 2,000자.
const PROFILE_MAX_ITEMS: i64 = 20;
const PROFILE_MAX_CHARS: usize = 2_000;
/// 관련 지식 상위 6건.
const RELATED_LIMIT: usize = 6;

#[derive(Debug, Default, Clone)]
pub struct RunContext {
    pub rules: Option<String>,
    pub related: Option<String>,
}

/// 실패해도 Run 은 떠야 하므로 오류는 빈 칸으로 둔다.
pub async fn run_context(ctx: &Ctx, title: &str) -> RunContext {
    RunContext {
        rules: profile_rules(ctx).await.ok().flatten(),
        related: related(ctx, title).await.ok().flatten(),
    }
}

/// `user/{me}/` 의 고정(pinned) 선호·피드백 + 아직 확정 안 된 선호 후보(`(후보)` 표시).
pub async fn profile_rules(ctx: &Ctx) -> AppResult<Option<String>> {
    let cfg = ctx.config();
    let Some(me) = cfg.me().map(|p| p.handle.clone()) else {
        return Ok(None);
    };
    let mut lines = Vec::new();
    if let Ok(kg) = ctx.kg() {
        let rows: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT title, description FROM nodes
             WHERE kind = 'concept' AND bundle LIKE '%/user' AND path LIKE '%/' || $1 || '/%'
               AND type IN ('preference', 'feedback') AND rank <> 'deprecated'
               AND COALESCE(frontmatter->>'pinned', 'false') = 'true'
             ORDER BY COALESCE(phenomenon_at, result_at) DESC NULLS LAST LIMIT $2",
        )
        .bind(&me)
        .bind(PROFILE_MAX_ITEMS)
        .fetch_all(kg)
        .await
        .map_err(tting_os_db::db_err)?;
        for (t, d) in rows {
            lines.push(line(t.as_deref(), d.as_deref(), false));
        }
    }
    if let Ok(app) = ctx.app() {
        let left = PROFILE_MAX_ITEMS - lines.len() as i64;
        if left > 0 {
            let rows: Vec<(String, String)> = sqlx::query_as(
                "SELECT title, body FROM knowledge_candidates
                 WHERE bundle = 'user' AND status = 'candidate' AND person = $1
                 ORDER BY created_at DESC LIMIT $2",
            )
            .bind(&me)
            .bind(left)
            .fetch_all(app)
            .await
            .map_err(tting_os_db::db_err)?;
            for (t, b) in rows {
                lines.push(line(Some(&t), Some(&b), true));
            }
        }
    }
    Ok(join_capped(lines, PROFILE_MAX_CHARS))
}

/// 제목으로 찾은 확정 지식·후보 기억 상위 6건 (반박·대체된 것 제외).
pub async fn related(ctx: &Ctx, title: &str) -> AppResult<Option<String>> {
    if title.trim().is_empty() {
        return Ok(None);
    }
    let req = SearchReq {
        q: title.to_string(),
        limit: RELATED_LIMIT * 3,
        semantic: true,
        audience: "personal".into(),
        include_app: false,
        surface: "run",
        ..Default::default()
    };
    let out = hybrid_search(ctx, &req).await?;
    let lines: Vec<String> = out
        .items
        .iter()
        .filter(|s| matches!(s.candidate.truth, Truth::Confirmed | Truth::Candidate))
        .take(RELATED_LIMIT)
        .map(|s| {
            let typ = s
                .candidate
                .meta
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("knowledge");
            let mark = if matches!(s.candidate.truth, Truth::Candidate) {
                " (후보)"
            } else {
                ""
            };
            let snip: String = s.candidate.snippet.chars().take(160).collect();
            if snip.is_empty() {
                format!("- [{typ}] {}{mark} ({})", s.candidate.title, s.candidate.id)
            } else {
                format!(
                    "- [{typ}] {}{mark} — {snip} ({})",
                    s.candidate.title, s.candidate.id
                )
            }
        })
        .collect();
    Ok(join_capped(lines, usize::MAX))
}

fn line(title: Option<&str>, body: Option<&str>, candidate: bool) -> String {
    let t = title.unwrap_or("").trim();
    let b: String = body
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect();
    let mark = if candidate { " (후보)" } else { "" };
    if b.is_empty() {
        format!("- {t}{mark}")
    } else {
        format!("- {t}{mark}: {b}")
    }
}

fn join_capped(lines: Vec<String>, max: usize) -> Option<String> {
    let mut out = String::new();
    for l in lines {
        if out.chars().count() + l.chars().count() + 1 > max {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&l);
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_by_chars_and_skips_empty() {
        assert_eq!(join_capped(vec![], 100), None);
        let lines = vec!["a".repeat(10), "b".repeat(10), "c".repeat(10)];
        assert_eq!(join_capped(lines, 21).unwrap().lines().count(), 2);
        assert_eq!(
            line(Some("커밋은 한국어"), Some("  짧게\n쓴다 "), true),
            "- 커밋은 한국어 (후보): 짧게 쓴다"
        );
    }
}
