//! 주간 진화 환류 — 사람 반려 · 검색 실패 · 충돌 · 검증 경고를 모아 TBox 와 추출 스킬의 패치 제안을
//! `data/proposals/<date>.md` 에 쓴다. 제안은 자동 적용하지 않는다 (사람이 읽고 고친다).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Params, Row};
use tting_task_manager_db::{Ms, Store, db_err};
use tting_task_manager_index::Indexes;

use crate::ontology::TBox;

const WINDOW_DAYS: i64 = 7;
/// 같은 타입이 이만큼 반려되면 제외 규칙을 제안한다.
const REJECT_MIN: i64 = 2;
/// HUD 에 세는 제안 파일 유효 기간.
const FRESH_DAYS: i64 = 14;

pub fn proposals_dir(home: &Path) -> PathBuf {
    home.join("data").join("proposals")
}

#[derive(Debug, Clone, Serialize)]
pub struct Proposal {
    /// `tbox` | `skill`
    pub target: String,
    /// 바꿀 파일 (`ontology/memory-schema.yaml` · `skills/...`)
    pub file: String,
    pub title: String,
    pub evidence: Vec<String>,
    /// 사람이 붙일 수 있는 패치 조각 (yaml · markdown)
    pub patch: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FeedbackReport {
    pub path: Option<String>,
    pub proposals: Vec<Proposal>,
    pub inputs: Value,
}

/// 입력 모으기 + 제안 만들기 (파일 쓰기 없음 — 순수에 가깝게).
pub async fn collect(
    app: Option<&Store>,
    kg: Option<&Indexes>,
    tbox: &TBox,
    now: DateTime<Utc>,
) -> AppResult<FeedbackReport> {
    let since = now - Duration::days(WINDOW_DAYS);
    let mut props = Vec::new();
    let mut inputs = json!({});
    if let Some(app) = app {
        // 1) 사람 반려 — 타입별
        let (rejected, decided) = app
            .read(move |c| {
                let rejected: Vec<(String, String, String)> = rows(
                    c,
                    "SELECT type, title, origin FROM knowledge_candidates
                      WHERE status = 'rejected' AND decided_by = 'human' AND decided_at > ?1 ORDER BY decided_at DESC LIMIT 500",
                    [Ms(since)],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                let decided: i64 = c
                    .query_row(
                        "SELECT count(*) FROM knowledge_candidates WHERE decided_by = 'human' AND decided_at > ?1",
                        [Ms(since)],
                        |r| r.get(0),
                    )
                    .map_err(db_err)?;
                Ok((rejected, decided))
            })
            .await?;
        let mut by_type: BTreeMap<&str, Vec<&(String, String, String)>> = BTreeMap::new();
        for r in &rejected {
            by_type.entry(r.0.as_str()).or_default().push(r);
        }
        inputs["rejected"] = json!(rejected.len());
        inputs["human_decided"] = json!(decided);
        for (typ, rows) in &by_type {
            if (rows.len() as i64) < REJECT_MIN {
                continue;
            }
            let samples: Vec<String> = rows
                .iter()
                .take(5)
                .map(|r| format!("[{}] {}", r.2, r.1))
                .collect();
            let mut origins: BTreeMap<&str, usize> = BTreeMap::new();
            for r in rows {
                *origins.entry(r.2.as_str()).or_default() += 1;
            }
            props.push(Proposal {
                target: "tbox".into(),
                file: "ontology/memory-schema.yaml".into(),
                title: format!("`{typ}` 후보가 {}건 반려됨 — 제외 규칙 보강", rows.len()),
                evidence: samples.clone(),
                patch: format!(
                    "exclusion_rules:\n  # 제안: 아래 예와 같은 `{typ}` 는 추출하지 않는다 (출처 {})\n  - \"{}\"\n",
                    origins.iter().map(|(o, n)| format!("{o} {n}")).collect::<Vec<_>>().join(", "),
                    samples.first().map(|s| s.replace('"', "'")).unwrap_or_default()
                ),
            });
            props.push(Proposal {
                target: "skill".into(),
                file: "skills/knowledge/knowledge-extract/SKILL.md".into(),
                title: format!("추출 프롬프트에 `{typ}` 반려 예시 추가"),
                evidence: samples.clone(),
                patch: format!(
                    "## system 에 덧붙일 줄\n\n- 다음과 같은 문장은 `{typ}` 로 뽑지 않는다: {}\n",
                    samples
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" / ")
                ),
            });
        }
        // 2) 검색 실패 (0건)
        let misses = crate::search_log::misses(app, since, 20).await?;
        inputs["search_misses"] = json!(misses.len());
        if !misses.is_empty() {
            let qs: Vec<String> = misses
                .iter()
                .map(|m| format!("\"{}\" ×{} ({})", m.query, m.count, m.surface))
                .collect();
            props.push(Proposal {
                target: "skill".into(),
                file: "skills/app-sessions/app-mcp-instructions/SKILL.md".into(),
                title: format!("검색 0건 질의 {}개 — 별칭 · 용어 사전 보강", misses.len()),
                evidence: qs,
                patch: format!(
                    "# knowledge/dictionary.md (type: glossary) 에 별칭 추가 제안\n{}\n",
                    misses
                        .iter()
                        .take(10)
                        .map(|m| format!("- {} → (대응 개념 이름)", m.query))
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            });
        }
        // 3) 사람에게 올라간 충돌 패턴
        let conflicts: Vec<(String, i64)> = app
            .read(move |c| {
                rows(
                    c,
                    "SELECT verdict, count(*) FROM knowledge_checks WHERE stage = 3 AND created_at > ?1 GROUP BY verdict ORDER BY 2 DESC",
                    [Ms(since)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .await?;
        inputs["stage3_conflicts"] = json!(
            conflicts
                .iter()
                .map(|(v, n)| json!({"verdict": v, "count": n}))
                .collect::<Vec<_>>()
        );
        let total: i64 = conflicts.iter().map(|c| c.1).sum();
        if total >= 3 {
            props.push(Proposal {
                target: "skill".into(),
                file: "skills/knowledge/knowledge-conflict/SKILL.md".into(),
                title: format!("사람 판정으로 올라간 충돌 {total}건 — 판정 기준 보강"),
                evidence: conflicts.iter().map(|(v, n)| format!("{v} {n}")).collect(),
                patch: "## system 에 덧붙일 줄\n\n- qualifiers(env·scope·repo) 가 하나라도 다르면 먼저 `scoped_coexist` 를 검토한다.\n".into(),
            });
        }
    }
    if let Some(kg) = kg {
        // 4) TBox 에 없는 클래스 · 관계 (검증 경고)
        let issues: Vec<(String, String, i64)> = kg.graph.read(|c| {
            rows(
                c,
                "SELECT rule, message, count(*) FROM validation_issues
                  WHERE rule IN ('unknown_class', 'unknown_relation', 'domain_mismatch', 'range_mismatch')
                  GROUP BY rule, message ORDER BY 3 DESC LIMIT 30",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })?;
        inputs["validation"] = json!(issues.len());
        let unknown_class: Vec<&(String, String, i64)> =
            issues.iter().filter(|i| i.0 == "unknown_class").collect();
        if !unknown_class.is_empty() {
            let names: Vec<String> = unknown_class.iter().filter_map(|i| quoted(&i.1)).collect();
            props.push(Proposal {
                target: "tbox".into(),
                file: "ontology/memory-schema.yaml".into(),
                title: format!(
                    "TBox 에 없는 클래스 {}개 (v{})",
                    unknown_class.len(),
                    tbox.version
                ),
                evidence: unknown_class
                    .iter()
                    .map(|i| format!("{} ×{}", i.1, i.2))
                    .collect(),
                patch: format!(
                    "classes:\n{}",
                    names
                        .iter()
                        .map(|n| format!(
                            "  {n}:\n    parent: entity  # 확인 필요\n    description: (설명)\n"
                        ))
                        .collect::<String>()
                ),
            });
        }
        let rel_issues: Vec<&(String, String, i64)> =
            issues.iter().filter(|i| i.0 != "unknown_class").collect();
        if !rel_issues.is_empty() {
            props.push(Proposal {
                target: "tbox".into(),
                file: "ontology/memory-schema.yaml".into(),
                title: format!("관계 어휘 · 도메인 경고 {}건", rel_issues.len()),
                evidence: rel_issues
                    .iter()
                    .map(|i| format!("[{}] {} ×{}", i.0, i.1, i.2))
                    .collect(),
                patch:
                    "relations:\n  # 위 경고를 보고 relation 을 추가하거나 domain/range 를 넓힌다\n"
                        .into(),
            });
        }
    }
    Ok(FeedbackReport {
        path: None,
        proposals: props,
        inputs,
    })
}

fn rows<T, P: Params>(
    c: &Connection,
    sql: &str,
    p: P,
    f: impl FnMut(&Row<'_>) -> tting_task_manager_db::rusqlite::Result<T>,
) -> AppResult<Vec<T>> {
    let mut st = c.prepare_cached(sql).map_err(db_err)?;
    let it = st.query_map(p, f).map_err(db_err)?;
    it.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

fn quoted(msg: &str) -> Option<String> {
    if !msg.contains(['`', '\'']) {
        return msg
            .rsplit(": ")
            .next()
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty());
    }
    let s = msg.find(['`', '\''])?;
    let rest = &msg[s + 1..];
    let e = rest.find(['`', '\''])?;
    Some(rest[..e].to_string())
}

pub fn render(rep: &FeedbackReport, date: &str) -> String {
    let mut s = format!(
        "# 메모리 진화 제안 {date}\n\n> 자동 적용하지 않습니다. 읽고 필요한 것만 직접 고치세요.\n\n입력: `{}`\n",
        rep.inputs
    );
    if rep.proposals.is_empty() {
        s.push_str("\n이번 주 제안 없음.\n");
    }
    for (i, p) in rep.proposals.iter().enumerate() {
        s.push_str(&format!(
            "\n## {}. {}\n\n- 대상: `{}` ({})\n- 근거:\n{}\n\n```\n{}```\n",
            i + 1,
            p.title,
            p.file,
            p.target,
            p.evidence
                .iter()
                .map(|e| format!("  - {e}"))
                .collect::<Vec<_>>()
                .join("\n"),
            p.patch
        ));
    }
    s
}

/// 제안 파일 쓰기 (`<dir>/<date>.md`, 같은 날이면 덮어쓴다).
pub fn write(dir: &Path, date: &str, rep: &mut FeedbackReport) -> AppResult<PathBuf> {
    std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    let p = dir.join(format!("{date}.md"));
    std::fs::write(&p, render(rep, date)).map_err(AppError::internal)?;
    rep.path = Some(p.to_string_lossy().into());
    Ok(p)
}

/// HUD · doctor 용: 최근 제안 파일들 (새것부터) 과 신선한 제안 수.
pub fn list(dir: &Path, today: chrono::NaiveDate) -> Value {
    let mut files: Vec<(String, usize)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let date = n.strip_suffix(".md")?.to_string();
            let t = std::fs::read_to_string(e.path()).ok()?;
            // 제안 제목 줄 `## N. ...` 만 센다 (패치 조각 안의 ## 는 빼고)
            let n = t
                .lines()
                .filter(|l| {
                    l.strip_prefix("## ").is_some_and(|r| {
                        r.split_once(". ")
                            .is_some_and(|(d, _)| d.parse::<u32>().is_ok())
                    })
                })
                .count();
            Some((date, n))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let fresh: usize = files
        .iter()
        .filter(|(d, _)| {
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
                .is_ok_and(|x| (today - x).num_days() <= FRESH_DAYS)
        })
        .take(1)
        .map(|x| x.1)
        .sum();
    json!({
        "count": fresh,
        "dir": dir.to_string_lossy(),
        "files": files.iter().take(12).map(|(d, n)| json!({"date": d, "proposals": n, "path": dir.join(format!("{d}.md")).to_string_lossy()})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_and_list() {
        let d = tempfile::tempdir().unwrap();
        let mut rep = FeedbackReport {
            path: None,
            inputs: json!({"rejected": 3}),
            proposals: vec![Proposal {
                target: "tbox".into(),
                file: "ontology/memory-schema.yaml".into(),
                title: "x".into(),
                evidence: vec!["e".into()],
                patch: "exclusion_rules:\n  - a\n".into(),
            }],
        };
        write(d.path(), "2026-12-07", &mut rep).unwrap();
        let t = std::fs::read_to_string(d.path().join("2026-12-07.md")).unwrap();
        assert!(t.contains("자동 적용하지 않습니다") && t.contains("## 1. x"));
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        assert_eq!(list(d.path(), today)["count"], 1);
        assert_eq!(list(d.path(), today + Duration::days(30))["count"], 0);
        assert_eq!(
            quoted("TBox 에 없는 클래스 `meeting_note`").as_deref(),
            Some("meeting_note")
        );
        assert_eq!(quoted("TBox 에 없는 클래스: memo").as_deref(), Some("memo"));
    }
}
