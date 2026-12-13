//! app DB 작업 상태를 vault `episodic/` 로 거울 복사한다.
//!
//! 정본(작업 상태)은 그대로 app DB 표다. 여기서는 읽어서 파일만 쓴다:
//! 후보 `episodic/candidate/` · 충돌 `episodic/conflict/` · Scrum `episodic/scrum/` ·
//! 주·월·분기 노트 `episodic/notes/` · 끝난 Run `episodic/run/`.
//! 후보 · 충돌 · Scrum 은 `kg: false` (kg 에는 넣지 않는 거울), 노트 · Run 은 일화로 kg 에 들어간다.

use std::path::Path;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_base::hash::urn_id;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_vault::{fm, kst_iso};

use crate::memory::Candidate;

const RUN_DAYS: i64 = 30;

#[derive(Debug, Clone, Default, Serialize)]
pub struct MirrorReport {
    pub candidates: usize,
    pub conflicts: usize,
    pub scrum: usize,
    pub notes: usize,
    pub runs: usize,
    pub written: usize,
}

fn one(s: &str, n: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    t.chars().take(n).collect()
}

struct W<'a> {
    root: &'a Path,
    rep: MirrorReport,
}

impl W<'_> {
    fn put(&mut self, vault: &str, rel: &str, front: Value, body: &str) -> AppResult<()> {
        let (_, changed) =
            tting_os_vault::write::upsert_doc(self.root, vault, rel, &fm::from_json(&front), body)?;
        if changed {
            self.rep.written += 1;
        }
        Ok(())
    }
}

fn period_key(period: &str, from: NaiveDate) -> String {
    match period {
        "weekly" => {
            let w = from.iso_week();
            format!("{}-W{:02}", w.year(), w.week())
        }
        "monthly" => format!("{}-{:02}", from.year(), from.month()),
        _ => format!("{}-Q{}", from.year(), (from.month() - 1) / 3 + 1),
    }
}

/// 거울 한 번. `vaults` = 설정에 있는 vault (후보 vault 가 없으면 기본으로).
#[allow(clippy::type_complexity)]
pub async fn run(
    app: &PgPool,
    vault_root: &Path,
    default_vault: &str,
    vaults: &[String],
    me: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<MirrorReport> {
    let mut w = W {
        root: vault_root,
        rep: MirrorReport::default(),
    };
    let by = tting_os_vault::generated_by();
    let today = (now + Duration::hours(9)).date_naive();

    // 후보 (열린 것 + 최근 30일 처리분)
    let cands: Vec<Candidate> = sqlx::query_as(&format!(
        "SELECT {} FROM knowledge_candidates WHERE status IN ('candidate','disputed') OR decided_at > $1 ORDER BY created_at DESC LIMIT 500",
        crate::memory::CAND_COLS
    ))
    .bind(now - Duration::days(30))
    .fetch_all(app)
    .await
    .map_err(db_err)?;
    for c in &cands {
        let vault = if vaults.contains(&c.vault) {
            c.vault.as_str()
        } else {
            default_vault
        };
        let status = match c.status.as_str() {
            "confirmed" => "stable",
            "rejected" | "deprecated" => "deprecated",
            _ => "draft",
        };
        let sources: Vec<Value> = c
            .sources
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let r = s.get("resource").and_then(Value::as_str)?;
                Some(json!({"resource": r, "quote": s.get("quote")}))
            })
            .collect();
        let front = json!({
            "type": c.typ, "id": format!("cand-{}", c.id.to_lowercase()), "urn_id": c.urn_id.clone().unwrap_or_else(|| urn_id(&c.typ, &c.id)),
            "title": one(&c.title, 160), "status": status, "kg": false,
            "truth": c.status, "tier": c.tier, "origin": c.origin, "fact_key": c.fact_key, "value": c.value,
            "qualifiers": c.qualifiers, "file_path": c.file_path, "expires_at": c.expires_at.map(kst_iso),
            "time": {"phenomenon_at": c.phenomenon_at.map(kst_iso), "result_at": kst_iso(c.decided_at.unwrap_or(c.created_at))},
            "sources": sources,
            "generated": {"by": by, "at": kst_iso(c.created_at)},
        });
        w.put(
            vault,
            &format!("episodic/candidate/{}.md", c.id.to_lowercase()),
            front,
            &format!("{}\n", c.body.trim()),
        )?;
        w.rep.candidates += 1;
    }

    // 충돌 (사람 판정 + 열린 것)
    let checks: Vec<(String, String, String, String, i32, String, Option<String>, Option<String>, Option<f32>, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, a, b, verdict, stage, state, reason, resolution, confidence, created_at, resolved_at FROM knowledge_checks
         WHERE stage = 3 OR state = 'open' ORDER BY created_at DESC LIMIT 500",
    )
    .fetch_all(app)
    .await
    .map_err(db_err)?;
    for (id, a, b, verdict, stage, state, reason, resolution, conf, created, resolved) in checks {
        let front = json!({
            "type": "analysis", "id": format!("conflict-{}", id.to_lowercase()), "title": format!("충돌: {a} ↔ {b}"),
            "status": if state == "open" { "draft" } else { "stable" }, "kg": false,
            "verdict": verdict, "stage": stage, "state": state, "a": a, "b": b, "confidence": conf, "resolution": resolution,
            "time": {"phenomenon_at": kst_iso(created), "result_at": kst_iso(resolved.unwrap_or(created))},
            "generated": {"by": by, "at": kst_iso(created)},
        });
        let body = format!(
            "- a: `{a}`\n- b: `{b}`\n- 판정: {verdict} (단계 {stage}, {state})\n{}",
            reason.map(|r| format!("\n{r}\n")).unwrap_or_default()
        );
        w.put(
            default_vault,
            &format!("episodic/conflict/{}.md", id.to_lowercase()),
            front,
            &body,
        )?;
        w.rep.conflicts += 1;
    }

    // Scrum (오늘 아침 · 저녁)
    for kind in ["morning", "evening"] {
        let text = match tting_os_app::notes::scrum(app, kind, me, today).await {
            Ok(t) if !t.trim().is_empty() => t,
            Ok(_) => continue,
            Err(e) => {
                tracing::debug!(error = %e, "scrum 거울 건너뜀");
                continue;
            }
        };
        let front = json!({
            "type": "episode", "id": format!("scrum-{today}-{kind}"), "title": format!("{today} Scrum ({kind})"),
            "status": "stable", "kg": false,
            "time": {"phenomenon_at": format!("{today}T{}:00+09:00", if kind == "morning" { "09:00" } else { "18:00" })},
            "generated": {"by": by, "at": format!("{today}T00:00:00+09:00")},
        });
        w.put(
            default_vault,
            &format!("episodic/scrum/{today}-{kind}.md"),
            front,
            &format!("{}\n", tting_os_scrub::scrub(text.trim())),
        )?;
        w.rep.scrum += 1;
    }

    // 주 · 월 · 분기 노트 (이번 기간 + 지난 기간)
    for period in tting_os_app::notes::PERIODS {
        let (from, _) = tting_os_app::notes::range(period, today)?;
        for date in [today, from - Duration::days(1)] {
            let n = match tting_os_app::notes::notes(app, period, date, today).await {
                Ok(n) => n,
                Err(e) => {
                    tracing::debug!(error = %e, "노트 거울 건너뜀");
                    continue;
                }
            };
            if n.sections.iter().all(|s| s.lines.is_empty()) {
                continue;
            }
            let key = period_key(period, n.from);
            let mut body = format!("# {}\n", n.title);
            for s in &n.sections {
                body.push_str(&format!("\n## {}\n\n", s.heading));
                for l in &s.lines {
                    body.push_str(&format!("- {}\n", tting_os_scrub::scrub(l)));
                }
            }
            let front = json!({
                "type": "episode", "id": format!("notes-{period}-{key}"), "urn_id": urn_id("episode", &format!("notes:{period}:{key}")),
                "title": n.title, "status": "stable",
                "description": format!("{period} 노트 {} ~ {}", n.from, n.to),
                "time": {"phenomenon_at": format!("{}T00:00:00+09:00", n.from), "result_at": format!("{}T23:59:59+09:00", n.to)},
                "generated": {"by": by, "at": format!("{}T00:00:00+09:00", n.from)},
            });
            w.put(
                default_vault,
                &format!("episodic/notes/{period}/{key}.md"),
                front,
                &body,
            )?;
            w.rep.notes += 1;
        }
    }

    // 끝난 Run
    let runs: Vec<(String, String, Option<String>, Option<String>, Option<String>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT r.id, r.task_id, COALESCE(r.draft_title, i.title, left(r.note, 80)), r.summary, r.pr_url, r.project, r.finished_at
         FROM runs r LEFT JOIN items i ON i.id = r.task_id
         WHERE r.state = 'done' AND r.finished_at > $1 ORDER BY r.finished_at DESC LIMIT 500",
    )
    .bind(now - Duration::days(RUN_DAYS))
    .fetch_all(app)
    .await
    .unwrap_or_else(|e| {
        tracing::debug!(error = %e, "Run 거울 건너뜀");
        Vec::new()
    });
    for (id, task, title, summary, pr, repo, fin) in runs {
        let title = one(title.as_deref().unwrap_or("Run"), 160);
        let date = &kst_iso(fin)[..10];
        let front = json!({
            "type": "episode", "id": format!("run-{}", id.to_lowercase()), "urn_id": urn_id("episode", &format!("run:{id}")),
            "title": title, "description": summary.as_deref().map(|s| one(s, 200)), "status": "stable",
            "task": task, "qualifiers": {"repo": repo},
            "time": {"phenomenon_at": kst_iso(fin), "result_at": kst_iso(fin)},
            "sources": pr.as_ref().map(|u| vec![json!({"resource": u, "title": "PR"})]),
            "generated": {"by": by, "at": kst_iso(fin)},
        });
        let body = format!(
            "# {title}\n\n{}\n",
            tting_os_scrub::scrub(summary.as_deref().unwrap_or("").trim())
        );
        w.put(
            default_vault,
            &format!("episodic/run/{date}/{}.md", id.to_lowercase()),
            front,
            &body,
        )?;
        w.rep.runs += 1;
    }
    Ok(w.rep)
}
