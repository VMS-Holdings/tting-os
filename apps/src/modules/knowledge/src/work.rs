//! 끝난 작업에서 지식 근거 만들기 — 결과를 낸 Run 과 끝낸 할 일을 읽어 후보로 넣는다.
//!
//! Run 에서 나온 후보는 그 Run 을 받아들일 때까지 저장하지 않고, Run 을 버리면 함께 버린다.
//! 어느 결과까지 읽었는지는 `runtime/work-extracted.json` 에 둔다 (지워지면 최근 것만 다시 읽는다).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::refs::to_ref;
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{OptionalExtension, params};
use tting_task_manager_db::{Json, Ms, Store, db_err};
use tting_task_manager_runtime::Ctx;

use crate::facts::{Extract, From};
use crate::memory::{self, Candidate};
use crate::{nodes, service};

/// 이보다 오래전에 끝난 작업은 읽지 않는다.
const WINDOW_DAYS: i64 = 3;
const SEEN_KEEP_DAYS: i64 = 14;
const ASKED_MAX: usize = 1500;
const RESULT_MAX: usize = 4000;
const TURN_MAX: usize = 600;
const TURNS: usize = 8;
const LINE_MAX: usize = 200;

/// Run 을 받아들였는가: 끝났고, 결과 확인을 기다리지 않는다.
const ACCEPTED: &str = "r.state = 'done' AND r.deleted_at IS NULL AND r.pending_result = 0
   AND coalesce(json_extract(i.meta, '$.finish_ask.run'), '') <> r.id";
const FROM_RUN: &str = "origin = 'run' AND origin_ref LIKE 'run:%'";

/// 저장해도 되는 후보를 고르는 SQL 조건: Run 에서 나온 것은 그 Run 을 받아들인 뒤에만.
pub(crate) fn released() -> String {
    format!(
        "(NOT ({FROM_RUN}) OR EXISTS (SELECT 1 FROM runs r JOIN items i ON i.id = r.task_id
           WHERE r.id = substr(knowledge_candidates.origin_ref, 5) AND {ACCEPTED}))"
    )
}

#[derive(Default, Serialize, Deserialize)]
struct Seen {
    /// `run:<id>` · `task:<id>` → (읽은 결과의 지문, 읽은 때).
    read: BTreeMap<String, (String, DateTime<Utc>)>,
}

fn seen_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("work-extracted.json")
}

fn load_seen(runtime_dir: &Path) -> Seen {
    std::fs::read_to_string(seen_path(runtime_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn mark_seen(runtime_dir: &Path, key: &str, stamp: &str, now: DateTime<Utc>) -> AppResult<()> {
    let mut seen = load_seen(runtime_dir);
    seen.read
        .retain(|_, (_, at)| *at > now - Duration::days(SEEN_KEEP_DAYS));
    seen.read.insert(key.into(), (stamp.into(), now));
    std::fs::create_dir_all(runtime_dir).map_err(AppError::internal)?;
    std::fs::write(seen_path(runtime_dir), serde_json::to_string(&seen)?)
        .map_err(AppError::internal)
}

struct DoneRun {
    id: String,
    title: String,
    note: Option<String>,
    summary: Option<String>,
    draft: Option<String>,
    questions: Value,
    pr_url: Option<String>,
    project: Option<String>,
    session_id: Option<String>,
    finished_at: DateTime<Utc>,
    task_title: Option<String>,
}

impl DoneRun {
    fn stamp(&self) -> String {
        sha256_hex(format!(
            "{}|{}|{}",
            self.summary.as_deref().unwrap_or(""),
            self.draft.as_deref().unwrap_or(""),
            self.questions
        ))[..12]
            .to_string()
    }

    fn key(&self) -> String {
        format!("run:{}", self.id)
    }
}

const RUN_COLS: &str = "r.id, r.task_id, coalesce(r.draft_title, substr(r.note, 1, 200), 'Run'), r.note, r.summary, r.draft_body, r.questions,
   r.pr_url, coalesce(r.project, i.project), r.session_id, r.finished_at, i.title";

fn run_row(
    r: &tting_task_manager_db::rusqlite::Row<'_>,
) -> tting_task_manager_db::rusqlite::Result<DoneRun> {
    Ok(DoneRun {
        id: r.get(0)?,
        title: r.get(2)?,
        note: r.get(3)?,
        summary: r.get(4)?,
        draft: r.get(5)?,
        questions: r.get::<_, Json<Value>>(6)?.0,
        pr_url: r.get(7)?,
        project: r.get(8)?,
        session_id: r.get(9)?,
        finished_at: r.get::<_, Ms>(10)?.0,
        task_title: r.get(11)?,
    })
}

async fn done_runs(app: &Store, where_sql: &'static str, arg: String) -> AppResult<Vec<DoneRun>> {
    app.read(move |c| {
        let sql = format!(
            "SELECT {RUN_COLS} FROM runs r JOIN items i ON i.id = r.task_id
              WHERE r.state = 'done' AND r.deleted_at IS NULL AND (coalesce(r.summary, '') <> '' OR coalesce(r.draft_body, '') <> '')
                AND {where_sql} ORDER BY r.finished_at LIMIT 50"
        );
        let mut st = c.prepare_cached(&sql).map_err(db_err)?;
        let rows = st.query_map([arg], run_row).map_err(db_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
    })
    .await
}

/// 대화에서 사람이 한 말과 AI 의 마지막 답 (오래된 것부터, 최근 [`TURNS`] 개).
async fn turns(app: &Store, session: Option<&str>, roles: &[&str]) -> Vec<Value> {
    let Some(s) = session else {
        return Vec::new();
    };
    let Ok(rows) = tting_task_manager_chat::store::messages(app, s, None, 200).await else {
        return Vec::new();
    };
    let mut out: Vec<Value> = rows
        .iter()
        .filter(|m| roles.contains(&m.role.as_str()))
        .filter_map(|m| {
            let t = m.text.as_deref()?.trim();
            (!t.is_empty()).then(|| json!({"role": m.role, "text": clip(t, TURN_MAX)}))
        })
        .collect();
    let skip = out.len().saturating_sub(TURNS);
    out.drain(..skip);
    out
}

async fn drop_unsaved(app: &Store, origin_ref: String) -> AppResult<()> {
    app.write(move |tx| {
        tx.execute(
            "UPDATE knowledge_candidates SET status = 'deprecated', decided_at = CAST(unixepoch('subsec') * 1000 AS INTEGER), decided_by = 'auto'
              WHERE origin_ref = ?1 AND status IN ('candidate', 'disputed')",
            [origin_ref],
        )
        .map_err(db_err)
        .map(drop)
    })
    .await
}

fn work_relations(key: &str, project: Option<&str>) -> Vec<Value> {
    let mut rels = vec![json!({"rel": "produced_by", "to": key})];
    if let Some(p) = project {
        rels.push(json!({"rel": "about", "to": format!("project:{p}")}));
    }
    rels
}

/// 결과를 낸 Run 가운데 아직 읽지 않은 것에서 후보를 뽑는다. 다시 낸 결과면 앞의 후보를 물리고 다시 뽑는다. 뽑은 수.
pub(crate) async fn extract_runs(x: &Extract<'_>, max: usize) -> AppResult<usize> {
    let app = x.ctx.app_sqlite()?;
    let runtime = x.ctx.paths.runtime_dir();
    let seen = load_seen(&runtime);
    let since = (x.now - Duration::days(WINDOW_DAYS)).timestamp_millis();
    let fresh: Vec<DoneRun> = done_runs(
        app,
        "r.finished_at > CAST(?1 AS INTEGER)",
        since.to_string(),
    )
    .await?
    .into_iter()
    .filter(|r| seen.read.get(&r.key()).map(|s| s.0.as_str()) != Some(r.stamp().as_str()))
    .take(max)
    .collect();
    let mut n = 0;
    for r in fresh {
        let key = r.key();
        let from = From {
            origin: "run",
            origin_ref: key.clone(),
            sources: r.pr_url.iter().map(|u| json!({"resource": u})).collect(),
            relations: work_relations(&key, r.project.as_deref()),
            ..Default::default()
        };
        let result = r.summary.as_deref().or(r.draft.as_deref()).unwrap_or("");
        let source = json!({
            "kind": "run", "task": r.task_title, "project": r.project,
            "asked": r.note.as_deref().map(|t| clip(t, ASKED_MAX)),
            "result": clip(result, RESULT_MAX),
            "pr": r.pr_url,
            "questions": r.questions,
            "replies": turns(app, r.session_id.as_deref(), &["user"]).await,
            "at": r.finished_at,
        });
        drop_unsaved(app, key.clone()).await?;
        n += x
            .run(source, &format!("{} {result}", r.title), &from)
            .await?
            .len();
        mark_seen(&runtime, &key, &r.stamp(), x.now)?;
    }
    Ok(n)
}

/// 끝낸 할 일의 설명 · 할 일 대화 · 딸린 Run 에서 후보를 뽑는다. Run 에서 이미 나온 것은 다시 만들지 않는다. 뽑은 수.
pub(crate) async fn extract_tasks(x: &Extract<'_>, max: usize) -> AppResult<usize> {
    type TaskRow = (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        DateTime<Utc>,
    );
    let app = x.ctx.app_sqlite()?;
    let runtime = x.ctx.paths.runtime_dir();
    let seen = load_seen(&runtime);
    let since = Ms(x.now - Duration::days(WINDOW_DAYS));
    let done: Vec<TaskRow> = app
        .read(move |c| {
            let mut st = c
                .prepare_cached(
                    "SELECT id, title, body, project, done_at FROM items
                      WHERE kind = 'task' AND status = 'done' AND invalid_at IS NULL AND done_at > ?1 ORDER BY done_at LIMIT 50",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map(params![since], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, Ms>(4)?.0))
                })
                .map_err(db_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
        })
        .await?;
    let mut n = 0;
    for (id, title, body, project, done_at) in done
        .into_iter()
        .filter(|t| {
            let stamp = t.4.timestamp_millis().to_string();
            seen.read
                .get(&format!("task:{}", t.0))
                .map(|s| s.0.as_str())
                != Some(stamp.as_str())
        })
        .take(max)
    {
        let key = format!("task:{id}");
        let runs = done_runs(app, "r.task_id = ?1", id.clone()).await?;
        let refs = serde_json::to_string(&runs.iter().map(DoneRun::key).collect::<Vec<_>>())?;
        let already: Vec<Candidate> = app
            .read(move |c| {
                memory::candidates_where(
                    c,
                    "origin_ref IN (SELECT value FROM json_each(?1)) AND status IN ('candidate', 'disputed', 'confirmed')",
                    [&refs],
                )
            })
            .await?;
        let chat = tting_task_manager_chat::store::task_chat(app, &id).await?;
        let title = title.unwrap_or_default();
        let from = From {
            origin: "task",
            origin_ref: key.clone(),
            relations: work_relations(&key, project.as_deref()),
            already: already
                .iter()
                .map(|c| (c.title.clone(), c.fact_key.clone()))
                .collect(),
            ..Default::default()
        };
        let source = json!({
            "kind": "task", "title": title, "project": project,
            "description": body.as_deref().map(|b| clip(b, RESULT_MAX)),
            "conversation": turns(app, chat.as_ref().map(|s| s.id.as_str()), &["user", "assistant"]).await,
            "runs": runs.iter().map(|r| json!({"title": clip_line(&r.title, LINE_MAX), "result": r.summary.as_deref().map(|s| clip(s, ASKED_MAX)), "pr": r.pr_url})).collect::<Vec<_>>(),
            "already_extracted": already.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(),
            "at": done_at,
        });
        let query = format!("{title} {}", body.as_deref().unwrap_or(""));
        n += x.run(source, &query, &from).await?.len();
        mark_seen(
            &runtime,
            &key,
            &done_at.timestamp_millis().to_string(),
            x.now,
        )?;
    }
    Ok(n)
}

/// 버린 Run(멈춤 · 실패 · 지움)에서 나온, 아직 저장하지 않은 후보를 버린다. 버린 수.
pub(crate) async fn drop_discarded(app: &Store) -> AppResult<usize> {
    app.write(|tx| {
        tx.execute(
            &format!("UPDATE knowledge_candidates SET status = 'rejected', decided_at = CAST(unixepoch('subsec') * 1000 AS INTEGER), decided_by = 'auto'
               WHERE {FROM_RUN} AND status IN ('candidate', 'disputed')
                 AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.id = substr(knowledge_candidates.origin_ref, 5)
                                   AND r.deleted_at IS NULL AND r.state NOT IN ('stopped', 'failed'))"),
            [],
        )
        .map_err(db_err)
    })
    .await
}

fn node_key(c: &Candidate) -> Option<String> {
    let inner = c
        .file_path
        .as_deref()?
        .strip_prefix(&format!("{}/", c.bundle))?;
    Some(format!("{}/{}:{inner}", c.vault, c.bundle))
}

/// Run 화면의 「이 Run 의 지식」: 그 Run 에서 나온 후보와, 받아들인 뒤 저장된 지식.
pub(crate) async fn of_run(ctx: &Ctx, run: &str) -> AppResult<Value> {
    let app = ctx.app_sqlite()?;
    let (origin_ref, id) = (format!("run:{run}"), run.to_string());
    let (cands, accepted): (Vec<Candidate>, bool) = app
        .read(move |c| {
            let cands = memory::candidates_where(
                c,
                "origin = 'run' AND origin_ref = ?1 AND status IN ('candidate', 'disputed', 'confirmed') ORDER BY created_at, rowid",
                [&origin_ref],
            )?;
            let accepted = c
                .query_row(
                    &format!("SELECT 1 FROM runs r JOIN items i ON i.id = r.task_id WHERE r.id = ?1 AND {ACCEPTED}"),
                    [&id],
                    |_| Ok(()),
                )
                .optional()
                .map_err(db_err)?
                .is_some();
            Ok((cands, accepted))
        })
        .await?;
    let idx = service::index(ctx).ok();
    let mut items = Vec::new();
    for c in &cands {
        let target = match (&c.supersedes, &idx) {
            (Some(k), Some(idx)) => nodes::get(&idx.graph, k)?,
            _ => None,
        };
        let saved = (c.status == "confirmed")
            .then(|| {
                target
                    .as_ref()
                    .map(|n| n.key.clone())
                    .or_else(|| node_key(c))
            })
            .flatten();
        items.push(json!({
            "id": c.id,
            "change": if c.supersedes.is_some() { "update" } else { "new" },
            "title": target.as_ref().and_then(|n| n.title.clone()).unwrap_or_else(|| c.title.clone()),
            "text": clip_line(&c.body, LINE_MAX * 2),
            "key": saved,
        }));
    }
    Ok(json!({"held": !accepted, "items": items}))
}

/// 지식 한 건의 「만든 작업」에 지금 상태를 채운다: Run 은 상태 · PR · 이름표 글자, 할 일은 상태.
pub(crate) async fn describe(app: &Store, works: &mut [Value]) -> AppResult<()> {
    for w in works.iter_mut() {
        let run = w.get("run").and_then(Value::as_str).map(str::to_string);
        let task = w
            .get("task")
            .and_then(Value::as_str)
            .map(|t| t.trim_start_matches('#').to_string());
        let found: Option<(Option<String>, Option<String>, Option<String>, Option<i64>)> = app
            .read(move |c| match (run, task) {
                (Some(run), _) => c
                    .query_row(
                        "SELECT r.state, r.pr_url, r.task_id,
                                (SELECT count(*) FROM runs o WHERE o.task_id = r.task_id AND o.deleted_at IS NULL AND o.started_at < r.started_at)
                           FROM runs r WHERE r.id = ?1 AND r.deleted_at IS NULL",
                        [run],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(db_err),
                (None, Some(task)) => c
                    .query_row(
                        "SELECT status, NULL, id, NULL FROM items WHERE id = ?1 AND invalid_at IS NULL",
                        [task],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .map_err(db_err),
                _ => Ok(None),
            })
            .await?;
        let Some((state, pr, task_id, order)) = found else {
            continue;
        };
        w["state"] = json!(state);
        w["pr"] = json!(pr);
        w["task"] = json!(task_id.as_deref().map(to_ref));
        w["letter"] = json!(order.map(letter));
    }
    Ok(())
}

/// 할 일 안 순번으로 A, B, C … (26 을 넘으면 숫자).
fn letter(order: i64) -> String {
    match u8::try_from(order) {
        Ok(i) if i < 26 => char::from(b'A' + i).to_string(),
        _ => (order + 1).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_follow_the_screen() {
        assert_eq!(letter(0), "A");
        assert_eq!(letter(25), "Z");
        assert_eq!(letter(26), "27");
    }

    #[test]
    fn seen_marks_survive_and_expire() {
        let d = tempfile::tempdir().unwrap();
        let now: DateTime<Utc> = "2026-12-24T00:00:00Z".parse().unwrap();
        mark_seen(
            d.path(),
            "run:OLD",
            "a",
            now - Duration::days(SEEN_KEEP_DAYS + 1),
        )
        .unwrap();
        mark_seen(d.path(), "run:R1", "b", now).unwrap();
        let seen = load_seen(d.path());
        assert_eq!(seen.read.get("run:R1").map(|s| s.0.as_str()), Some("b"));
        assert!(!seen.read.contains_key("run:OLD"));
    }
}
