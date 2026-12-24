//! app DB 작업 상태를 vault `episodic/` 로 거울 복사한다.
//!
//! 정본(작업 상태)은 그대로 app DB 표다. 여기서는 읽어서 파일만 쓴다:
//! 후보 `episodic/candidate/` · 충돌 `episodic/conflict/` · Scrum `episodic/scrum/` ·
//! 주·월·분기 노트 `episodic/notes/` · 끝난 Run `episodic/run/` · 그 Run 의 할 일과 끝낸 할 일 `episodic/task/`.
//! 후보 · 충돌 · Scrum 은 `kg: false` (kg 에는 넣지 않는 거울), 노트 · Run · 할 일은 일화로 kg 에 들어간다.
//! 지식이 「만든 작업」으로 가리키는 것이 Run · 할 일 문서다.

use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::hash::urn_id;
use tting_task_manager_base::refs::to_ref;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::time::kst_date;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Ms, Store, db_err};
use tting_task_manager_vault::kst_iso;

use crate::memory::Candidate;

const RUN_DAYS: i64 = 30;

type CheckRow = (
    String,
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<f64>,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
);
type RunRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    DateTime<Utc>,
);

#[derive(Debug, Clone, Default, Serialize)]
pub struct MirrorReport {
    pub candidates: usize,
    pub conflicts: usize,
    pub scrum: usize,
    pub notes: usize,
    pub runs: usize,
    pub tasks: usize,
    pub written: usize,
}

struct W<'a> {
    root: &'a Path,
    rep: MirrorReport,
}

impl W<'_> {
    fn put(&mut self, vault: &str, rel: &str, front: Value, body: &str) -> AppResult<()> {
        if tting_task_manager_vault::write::upsert_json(self.root, vault, rel, &front, body)? {
            self.rep.written += 1;
        }
        Ok(())
    }
}

/// 거울 한 번. `vaults` = 설정에 있는 vault (후보 vault 가 없으면 기본으로).
pub async fn run(
    app: &Store,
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
    let by = tting_task_manager_vault::generated_by();
    let today = kst_date(now);

    // 후보 (열린 것 + 최근 30일 처리분)
    let since = Ms(now - Duration::days(RUN_DAYS));
    let cands: Vec<Candidate> = app
        .read(move |c| {
            crate::memory::candidates_where(
                c,
                "status IN ('candidate', 'disputed') OR decided_at > ?1 ORDER BY created_at DESC LIMIT 500",
                [since],
            )
        })
        .await?;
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
            "title": clip_line(&c.title, 160), "status": status, "kg": false,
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
    let checks: Vec<CheckRow> = app
        .read(|c| {
            let mut st = c
                .prepare_cached(
                    "SELECT id, a, b, verdict, stage, state, reason, resolution, confidence, created_at, resolved_at FROM knowledge_checks
                      WHERE stage = 3 OR state = 'open' ORDER BY created_at DESC LIMIT 500",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get::<_, Ms>(9)?.0,
                        r.get::<_, Option<Ms>>(10)?.map(|m| m.0),
                    ))
                })
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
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
    let heads = tting_task_manager_app::ScrumHeads::english();
    for kind in ["morning", "evening"] {
        let text =
            match tting_task_manager_app::notes::scrum(app, kind, me, today, None, &heads).await {
                Ok(t) if !t.trim().is_empty() => t,
                Ok(_) => continue,
                Err(e) => {
                    tracing::debug!(error = %e, "scrum mirror skipped");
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
            &format!("{}\n", tting_task_manager_scrub::scrub(text.trim())),
        )?;
        w.rep.scrum += 1;
    }

    // 주 · 월 · 분기 노트 (이번 기간 + 지난 기간)
    for period in tting_task_manager_app::notes::PERIODS {
        let (from, _) = tting_task_manager_app::notes::range(period, today)?;
        for date in [today, from - Duration::days(1)] {
            let n = match tting_task_manager_app::notes::notes(app, period, date, today, None).await
            {
                Ok(n) => n,
                Err(e) => {
                    tracing::debug!(error = %e, "notes mirror skipped");
                    continue;
                }
            };
            if n.sections.iter().all(|s| s.lines.is_empty()) {
                continue;
            }
            let key = crate::rollup::period_key(period, n.from);
            let mut body = format!("# {}\n", n.title);
            for s in &n.sections {
                body.push_str(&format!("\n## {}\n\n", s.heading));
                for l in &s.lines {
                    body.push_str(&format!("- {}\n", tting_task_manager_scrub::scrub(l)));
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

    w.work(app, default_vault, me, now).await?;
    Ok(w.rep)
}

type TaskRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

impl W<'_> {
    /// 끝난 Run 과 그 할 일 · 끝낸 할 일. 지식을 저장한 직후에도 불러, 지식이 가리키는 작업 문서가 바로 있게 한다.
    async fn work(
        &mut self,
        app: &Store,
        default_vault: &str,
        me: Option<&str>,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        let w = self;
        let by = tting_task_manager_vault::generated_by();
        let since = Ms(now - Duration::days(RUN_DAYS));
        let runs: Vec<RunRow> = app
        .read(move |c| {
            let mut st = c
                .prepare_cached(
                    "SELECT r.id, r.task_id, coalesce(r.draft_title, i.title, substr(r.note, 1, 80)), r.summary, r.pr_url, r.project, r.finished_at
                       FROM runs r LEFT JOIN items i ON i.id = r.task_id
                      WHERE r.state = 'done' AND r.deleted_at IS NULL AND r.finished_at > ?1 ORDER BY r.finished_at DESC LIMIT 500",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map(params![since], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get::<_, Ms>(6)?.0,
                    ))
                })
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
        for (id, task, title, summary, pr, repo, fin) in runs {
            let title = clip_line(title.as_deref().unwrap_or("Run"), 160);
            let date = &kst_iso(fin)[..10];
            let front = json!({
                "type": "episode", "id": format!("run-{}", id.to_lowercase()), "urn_id": crate::topics::run_urn(&id),
                "title": title, "description": summary.as_deref().map(|s| clip_line(s, 200)), "status": "stable",
                "run": id, "task": task, "qualifiers": {"repo": repo},
                "relations": [{"rel": "subtask_of", "to": crate::topics::task_urn(&task)}],
                "time": {"phenomenon_at": kst_iso(fin), "result_at": kst_iso(fin)},
                "sources": pr.as_ref().map(|u| vec![json!({"resource": u, "title": "PR"})]),
                "generated": {"by": by, "at": kst_iso(fin)},
            });
            let body = format!(
                "# {title}\n\n{}\n",
                tting_task_manager_scrub::scrub(summary.as_deref().unwrap_or("").trim())
            );
            w.put(
                default_vault,
                &format!("episodic/run/{date}/{}.md", id.to_lowercase()),
                front,
                &body,
            )?;
            w.rep.runs += 1;
        }
        let tasks: Vec<TaskRow> = app
            .read(move |c| {
                let mut st = c
                    .prepare_cached(
                        "SELECT i.id, i.title, i.body, i.status, i.project, coalesce(i.created_at, i.updated_at), i.done_at FROM items i
                          WHERE i.kind = 'task' AND i.invalid_at IS NULL
                            AND (i.done_at > ?1 OR i.id IN (SELECT task_id FROM runs WHERE state = 'done' AND deleted_at IS NULL AND finished_at > ?1))
                          ORDER BY i.id LIMIT 500",
                    )
                    .map_err(db_err)?;
                let rows = st
                    .query_map(params![since], |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get::<_, Option<Ms>>(5)?.map(|m| m.0),
                            r.get::<_, Option<Ms>>(6)?.map(|m| m.0),
                        ))
                    })
                    .map_err(db_err)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
            })
            .await?;
        let owner = me
            .map(tting_task_manager_vault::write::slugify)
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "me".into());
        for (id, title, body, status, project, created, done) in tasks {
            let created = created.or(done).unwrap_or(now);
            let title = clip_line(title.as_deref().unwrap_or("Task"), 160);
            let described = body
                .as_deref()
                .map(|b| clip_line(&tting_task_manager_scrub::scrub(b), 200))
                .filter(|b| !b.is_empty());
            let front = json!({
                "type": "work_item", "id": format!("task-{}", id.to_lowercase()), "urn_id": crate::topics::task_urn(&id),
                "title": title, "description": described, "status": "stable",
                "task": id, "task_ref": to_ref(&id), "state": status, "qualifiers": {"repo": project},
                "time": {"phenomenon_at": kst_iso(created), "result_at": kst_iso(done.unwrap_or(created))},
                "generated": {"by": by, "at": kst_iso(created)},
            });
            let text = format!("# {title}\n\n{}\n", described.as_deref().unwrap_or(""));
            w.put(
                default_vault,
                &format!("episodic/task/{owner}/{}.md", id.to_lowercase()),
                front,
                &text,
            )?;
            w.rep.tasks += 1;
        }
        Ok(())
    }
}

/// Run · 할 일 문서만 맞춘다.
pub async fn work(
    app: &Store,
    vault_root: &Path,
    default_vault: &str,
    me: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<MirrorReport> {
    let mut w = W {
        root: vault_root,
        rep: MirrorReport::default(),
    };
    w.work(app, default_vault, me, now).await?;
    Ok(w.rep)
}
