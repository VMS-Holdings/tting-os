//! Run 시작 메시지의 `rules`(고정 선호) · `related`(관련 지식) 슬롯.

use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_db::db_err;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_search::Truth;

use crate::service::{SearchReq, hybrid_search};

/// 프로필 최대 20건 / 2,000자.
const PROFILE_MAX_ITEMS: i64 = 20;
const PROFILE_MAX_CHARS: usize = 2_000;
/// 관련 지식 상위 6건.
const RELATED_LIMIT: usize = 6;
/// 읽는 법을 적어 둔 스킬 (`## related`).
const RELATED_SKILL: &str = "delegated-runs/run-start-message";
/// 지식 한 줄에 싣는 지금 하는 말의 길이. 한두 문장이 잘리지 않게 한다 (잘리면 읽는 쪽이 값을 끝까지 못 본다).
const NOW_CHARS: usize = 400;
/// 지식 한 건 아래에 보이는 지난 말의 수와 길이.
const WAS_SHOWN: usize = 3;
const WAS_CHARS: usize = 160;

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
    if let Ok(kg) = crate::service::index(ctx) {
        let mut rows: Vec<crate::nodes::KgNode> = crate::nodes::of_kind(&kg.graph, "concept")?
            .into_iter()
            .filter(|n| n.bundle.as_deref().is_some_and(|b| b.ends_with("/user")))
            .filter(|n| {
                n.path
                    .as_deref()
                    .is_some_and(|p| p.contains(&format!("/{me}/")))
            })
            .filter(|n| matches!(n.typ.as_deref(), Some("preference" | "feedback")))
            .filter(|n| n.rank != "deprecated")
            .filter(|n| n.pinned)
            .collect();
        rows.sort_by_key(|n| std::cmp::Reverse(n.ts()));
        for n in rows.into_iter().take(PROFILE_MAX_ITEMS as usize) {
            lines.push(line(n.title.as_deref(), n.description.as_deref(), false));
        }
    }
    if let Ok(app) = ctx.app_sqlite() {
        let left = PROFILE_MAX_ITEMS - lines.len() as i64;
        if left > 0 {
            let me = me.clone();
            let rows: Vec<(String, String)> = app
                .read(move |c| {
                    let mut st = c
                        .prepare_cached(
                            "SELECT title, body FROM knowledge_candidates
                              WHERE bundle = 'user' AND status = 'candidate' AND person = ?1
                              ORDER BY created_at DESC LIMIT ?2",
                        )
                        .map_err(db_err)?;
                    let rows = st
                        .query_map(tting_task_manager_db::rusqlite::params![me, left], |r| {
                            Ok((r.get(0)?, r.get(1)?))
                        })
                        .map_err(db_err)?;
                    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
                })
                .await?;
            for (t, b) in rows {
                lines.push(line(Some(&t), Some(&b), true));
            }
        }
    }
    Ok(join_capped(lines, PROFILE_MAX_CHARS))
}

/// 제목으로 찾은 확정 지식·후보 기억 상위 6건 (반박·대체된 것 제외).
/// 지식마다 그것이 대체한 앞의 말을 `was:` 로 달고, 아직 정리되지 않은 충돌을 따로 적는다.
/// 읽는 법은 스킬 `run-start-message` 의 `related` 에 있다.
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
    let idx = crate::service::index(ctx).ok();
    let mut lines = Vec::new();
    let mut keys = Vec::new();
    for s in out
        .items
        .iter()
        .filter(|s| matches!(s.candidate.truth, Truth::Confirmed | Truth::Candidate))
        .take(RELATED_LIMIT)
    {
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
        let snip = now_text(ctx, s);
        lines.push(knowledge_line(
            typ,
            &s.candidate.title,
            &snip,
            mark,
            &s.candidate.id,
        ));
        if let Some(idx) = &idx {
            lines.extend(was_line(&crate::queries::earlier(idx, &s.candidate.id)?));
        }
        keys.push(s.candidate.id.clone());
    }
    let Some(items) = join_capped(lines, usize::MAX) else {
        return Ok(None);
    };
    let disputed = disputed(ctx, &keys).await?;
    ctx.skills
        .get()
        .render(
            RELATED_SKILL,
            "related",
            &tting_task_manager_skills::slots! {"items" => items, "disputed" => disputed},
        )
        .map(Some)
}

/// 지식 한 줄: `- [종류] 제목 — 지금 하는 말 (키)`. 옛 한 줄 지식은 제목이 곧 본문이라 같은 말을 두 번 싣지 않는다.
fn knowledge_line(typ: &str, title: &str, now: &str, mark: &str, key: &str) -> String {
    if now.is_empty() {
        format!("- [{typ}] {title}{mark} ({key})")
    } else if now.starts_with(title.trim_end_matches('…')) {
        format!("- [{typ}] {now}{mark} ({key})")
    } else {
        format!("- [{typ}] {title}{mark} — {now} ({key})")
    }
}

/// 지식이 지금 하는 말. 색인의 설명은 200자에서 잘려 있어 vault 파일의 본문을 읽는다 (없으면 설명).
fn now_text(ctx: &Ctx, s: &tting_task_manager_search::Scored) -> String {
    let body = s
        .candidate
        .meta
        .get("path")
        .and_then(|v| v.as_str())
        .and_then(|p| std::fs::read_to_string(ctx.paths.vault_root().join(p)).ok())
        .map(|t| tting_task_manager_vault::fm::split(&t).1.trim().to_string())
        .filter(|b| !b.is_empty() && !b.starts_with('#'));
    match body {
        Some(b) => clip_line(&b, NOW_CHARS),
        None => clip(&s.candidate.snippet, NOW_CHARS),
    }
}

/// 대체당한 앞의 말을 한 줄로: `    was: <말> (날짜) ← <그 앞의 말> (날짜)`.
fn was_line(earlier: &[(Option<chrono::DateTime<chrono::Utc>>, String)]) -> Option<String> {
    let said: Vec<String> = earlier
        .iter()
        .take(WAS_SHOWN)
        .map(|(at, text)| {
            let text = clip_line(text, WAS_CHARS);
            match at {
                Some(at) => format!("{text} ({})", at.format("%Y-%m-%d")),
                None => text,
            }
        })
        .collect();
    (!said.is_empty()).then(|| format!("    was: {}", said.join(" ← ")))
}

/// 이 지식들에 어긋나는 새 말이 들어와 사람의 판단을 기다리는 것: `「저장된 것」 ↔ 「새로 들어온 말」`.
async fn disputed(ctx: &Ctx, keys: &[String]) -> AppResult<Option<String>> {
    let (Ok(app), Ok(idx)) = (ctx.app_sqlite(), crate::service::index(ctx)) else {
        return Ok(None);
    };
    let asked = serde_json::to_string(keys)?;
    let rows: Vec<(String, String)> = app
        .read(move |c| {
            let mut st = c
                .prepare_cached(
                    "SELECT k.b, CASE WHEN c.body = '' THEN c.title ELSE c.body END
                       FROM knowledge_checks k
                       JOIN knowledge_candidates c ON k.a = 'cand:' || c.id
                      WHERE k.state = 'open' AND k.verdict = 'contradict' AND k.b IN (SELECT value FROM json_each(?1))
                      ORDER BY k.created_at",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map([asked], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    let mut pairs = Vec::new();
    for (key, new) in rows {
        let saved = crate::nodes::get(&idx.graph, &key)?
            .and_then(|n| n.description.filter(|d| !d.trim().is_empty()).or(n.title))
            .unwrap_or(key);
        pairs.push(format!(
            "「{}」 ↔ 「{}」",
            clip_line(&saved, WAS_CHARS),
            clip_line(&new, WAS_CHARS)
        ));
    }
    Ok((!pairs.is_empty()).then(|| pairs.join(" · ")))
}

fn line(title: Option<&str>, body: Option<&str>, candidate: bool) -> String {
    let t = title.unwrap_or("").trim();
    let b = clip_line(body.unwrap_or(""), 200);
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
        assert_eq!(
            knowledge_line(
                "decision",
                "보고 채널",
                "보고는 #ads-daily 에 올린다.",
                "",
                "k1"
            ),
            "- [decision] 보고 채널 — 보고는 #ads-daily 에 올린다. (k1)"
        );
        // 제목이 본문의 앞부분이면(120자에서 잘린 옛 한 줄 지식) 본문만 싣는다
        assert_eq!(
            knowledge_line(
                "rule",
                "배포는 화요일에…",
                "배포는 화요일에만 한다.",
                " (후보)",
                "k2"
            ),
            "- [rule] 배포는 화요일에만 한다. (후보) (k2)"
        );
        assert_eq!(
            knowledge_line("fact", "제목", "", "", "k3"),
            "- [fact] 제목 (k3)"
        );
        assert_eq!(
            was_line(&[
                (
                    "2026-12-02T01:00:00Z".parse().ok(),
                    "[proposal] 옮기자는 안".to_string()
                ),
                (None, "앞의 말".to_string())
            ])
            .as_deref(),
            Some("    was: [proposal] 옮기자는 안 (2026-12-02) ← 앞의 말")
        );
        assert_eq!(was_line(&[]), None);
    }
}
