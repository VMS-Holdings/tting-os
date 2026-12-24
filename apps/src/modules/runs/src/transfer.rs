//! Run 내보내기와 가져오기. 가져온 Run 은 시작하지 않는다.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params};
use tting_task_manager_db::{Json, Ms, RowExt, all, exec, first, scalar};
use tting_task_manager_transfer::{Kind, Mode, Outcome, Page, PageBuilder, newer, resolve};

use crate::model::{self, COLS, Run};
use crate::rules::LIVE;

const ROWS: i64 = 100;

pub fn page(c: &Connection, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let mut row: i64 = after.and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut out = PageBuilder::new(Kind::Run, budget);
    loop {
        let rows = all(
            c,
            &format!(
                "SELECT rowid, {COLS} FROM runs WHERE rowid > ?1 AND deleted_at IS NULL ORDER BY rowid LIMIT ?2"
            ),
            (row, ROWS),
            |r| Ok((r.get::<_, i64>("rowid")?, Run::from_row(r)?)),
        )?;
        if rows.is_empty() {
            return Ok(out.finish(None));
        }
        for (n, r) in rows {
            row = n;
            if !out.push(record(r)) {
                return Ok(out.finish(Some(row.to_string())));
            }
        }
    }
}

/// 작업 폴더 · 예약 · 되살리기 횟수는 이 컴퓨터에서만 뜻이 있어 내지 않는다.
fn record(r: Run) -> Value {
    json!({
        "id": r.id, "task": r.task_id, "chat": r.session_id, "state": r.state, "origin": r.origin,
        "note": r.note, "name": r.name, "plan": r.plan, "summary": r.summary, "kind": r.kind, "role": r.role,
        "model": r.model, "project": r.project, "branch": r.branch, "pr_url": r.pr_url,
        "prs": r.prs.iter().map(|p| p.url.as_str()).collect::<Vec<_>>(),
        "ticket_ref": r.ticket_ref, "ticket_url": r.ticket_url, "draft_title": r.draft_title,
        "draft_body": r.draft_body, "questions": r.questions, "estimate_minutes": r.estimate_minutes,
        "merged_from": r.merged_from, "last_error": r.last_error, "started_at": r.started_at,
        "updated_at": r.updated_at, "finished_at": r.finished_at,
    })
}

#[derive(Deserialize)]
struct In {
    id: String,
    task: String,
    chat: Option<String>,
    state: String,
    origin: Option<String>,
    note: Option<String>,
    name: Option<String>,
    plan: Option<String>,
    summary: Option<String>,
    kind: Option<String>,
    role: Option<String>,
    model: Option<String>,
    project: Option<String>,
    branch: Option<String>,
    pr_url: Option<String>,
    #[serde(default)]
    prs: Vec<String>,
    ticket_ref: Option<String>,
    ticket_url: Option<String>,
    draft_title: Option<String>,
    draft_body: Option<String>,
    #[serde(default)]
    questions: Value,
    estimate_minutes: Option<i64>,
    merged_from: Option<String>,
    last_error: Option<String>,
    started_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
}

pub fn import(tx: &Transaction<'_>, v: &Value, mode: Mode) -> AppResult<Outcome> {
    let r: In = serde_json::from_value(tting_task_manager_scrub::scrub_value(v))?;
    let id = resolve(tx, Kind::Run, &r.id)?;
    let task = resolve(tx, Kind::Task, &r.task)?;
    let here = |table: &str, id: &str| -> AppResult<bool> {
        scalar(
            tx,
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
            [id],
        )
    };
    if !here("items", &task)? {
        return Err(AppError::invalid(format!("task {} is not here", r.task)));
    }
    let chat = r
        .chat
        .as_deref()
        .map(|c| resolve(tx, Kind::Chat, c))
        .transpose()?;
    let chat = match chat {
        Some(c) if here("chat_sessions", &c)? => Some(c),
        _ => None,
    };
    let live = LIVE.contains(&r.state.as_str());
    let state = if live { "stopped" } else { r.state.as_str() };
    let last_error = r
        .last_error
        .or_else(|| live.then(|| format!("It was {} when the data was exported.", r.state)));
    let at = r
        .updated_at
        .or(r.finished_at)
        .or(r.started_at)
        .unwrap_or_else(Utc::now);
    let ours = match model::get_in(tx, &id) {
        Ok(o) => Some(o),
        Err(AppError::NotFound(_)) => None,
        Err(e) => return Err(e),
    };
    if let Some(o) = &ours {
        // 여기서 돌고 있는 Run 은 들어온 것으로 바꾸지 않는다
        if o.is_live() {
            return Ok(if live {
                Outcome::Unchanged
            } else {
                Outcome::Conflict("this Run is working here".into())
            });
        }
        let same = o.updated_at.timestamp_millis() == at.timestamp_millis() && o.state == state;
        if same {
            return Ok(Outcome::Unchanged);
        }
        if let Some(keep) = newer(mode, r.updated_at, Some(o.updated_at)) {
            return Ok(keep);
        }
    }
    exec(
        tx,
        "INSERT INTO runs (id, task_id, session_id, state, origin, note, model, role, kind, estimate_minutes, plan, project, branch,
           ticket_ref, ticket_url, pr_url, draft_title, draft_body, summary, questions, merged_from, last_error, started_at, updated_at, finished_at, seen_at, name)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?24,?26)
         ON CONFLICT (id) DO UPDATE SET state = excluded.state, note = excluded.note, name = COALESCE(excluded.name, runs.name), model = excluded.model, role = excluded.role,
           kind = excluded.kind, plan = excluded.plan, branch = excluded.branch, ticket_ref = excluded.ticket_ref, ticket_url = excluded.ticket_url,
           pr_url = excluded.pr_url, draft_title = excluded.draft_title, draft_body = excluded.draft_body, summary = excluded.summary,
           questions = excluded.questions, last_error = excluded.last_error, updated_at = excluded.updated_at, finished_at = excluded.finished_at, deleted_at = NULL",
        params![
            id, task, chat, state, r.origin.as_deref().unwrap_or("import"), r.note, r.model, r.role, r.kind,
            r.estimate_minutes, r.plan, r.project, r.branch, r.ticket_ref, r.ticket_url, r.pr_url, r.draft_title,
            r.draft_body, r.summary, Json(if r.questions.is_array() { r.questions } else { json!([]) }), r.merged_from,
            last_error, Ms(r.started_at.unwrap_or(at)), Ms(at), Ms(r.finished_at.unwrap_or(at)), r.name,
        ],
    )?;
    // 옛 내보내기에는 `prs` 가 없다. 마지막 PR 하나는 `pr_url` 에 있다
    for url in r.prs.iter().chain(&r.pr_url) {
        if crate::rules::check_pr_url(url).is_ok() {
            crate::prs::add_in(tx, &id, url)?;
        }
    }
    model::touched(tx, &id)?;
    Ok(if ours.is_some() {
        Outcome::Updated
    } else {
        Outcome::Created
    })
}

/// 결과물 코멘트. 결과물 파일은 이 컴퓨터의 경로라 경로만 낸다.
pub fn comments_page(c: &Connection, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let mut row: i64 = after.and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut out = PageBuilder::new(Kind::PreviewComment, budget);
    loop {
        let rows = all(
            c,
            "SELECT c.rowid AS at, c.*, p.path, p.kind AS file_kind, p.session_id FROM preview_comments c
             LEFT JOIN previews p ON p.id = c.preview_id JOIN items i ON i.id = c.task_id
             WHERE c.rowid > ?1 AND i.invalid_at IS NULL ORDER BY c.rowid LIMIT ?2",
            (row, ROWS),
            |r| Ok((r.get::<_, i64>("at")?, comment(r)?)),
        )?;
        if rows.is_empty() {
            return Ok(out.finish(None));
        }
        for (n, v) in rows {
            row = n;
            if !out.push(v) {
                return Ok(out.finish(Some(row.to_string())));
            }
        }
    }
}

fn comment(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Value> {
    let text = |k: &str| r.get::<_, Option<String>>(k);
    Ok(json!({
        "id": text("id")?, "task": text("task_id")?, "n": r.get::<_, i64>("n")?, "file": text("path")?,
        "file_kind": text("file_kind")?, "run": text("run_id")?, "chat": text("session_id")?,
        "quote": text("quote")?, "anchor": text("anchor")?, "page": r.get::<_, Option<i64>>("page")?,
        "rect": r.json_opt::<Value>("rect")?, "mark": text("mark")?, "body": text("body")?,
        "sent_at": r.time_opt("sent_at")?, "sent_to": text("sent_to")?, "answer_state": text("answer_state")?,
        "answer": text("answer")?, "answered_at": r.time_opt("answered_at")?, "created_at": r.time("created_at")?,
    }))
}

#[derive(Deserialize)]
struct CommentIn {
    id: String,
    task: String,
    n: Option<i64>,
    file: Option<String>,
    file_kind: Option<String>,
    run: Option<String>,
    chat: Option<String>,
    quote: Option<String>,
    anchor: Option<String>,
    page: Option<i64>,
    rect: Option<Vec<f64>>,
    mark: Option<String>,
    body: String,
    sent_at: Option<DateTime<Utc>>,
    sent_to: Option<String>,
    answer_state: Option<String>,
    answer: Option<String>,
    answered_at: Option<DateTime<Utc>>,
    created_at: Option<DateTime<Utc>>,
}

/// 여기 있는 것이면 이 컴퓨터의 id.
fn known(
    tx: &Transaction<'_>,
    kind: Kind,
    table: &str,
    given: Option<&str>,
) -> AppResult<Option<String>> {
    let Some(given) = given else { return Ok(None) };
    let id = resolve(tx, kind, given)?;
    first(
        tx,
        &format!("SELECT id FROM {table} WHERE id = ?1"),
        [id],
        |r| r.get(0),
    )
}

pub fn import_comment(tx: &Transaction<'_>, v: &Value, mode: Mode) -> AppResult<Outcome> {
    let c: CommentIn = serde_json::from_value(tting_task_manager_scrub::scrub_value(v))?;
    let task = known(tx, Kind::Task, "items", Some(&c.task))?
        .ok_or_else(|| AppError::invalid(format!("task {} is not here", c.task)))?;
    let run = known(tx, Kind::Run, "runs", c.run.as_deref())?;
    let chat = known(tx, Kind::Chat, "chat_sessions", c.chat.as_deref())?;
    let id = resolve(tx, Kind::PreviewComment, &c.id)?;
    let created = c.created_at.unwrap_or_else(Utc::now);
    // 코멘트는 보낼 때와 답을 받을 때 바뀐다
    let changed = c.answered_at.or(c.sent_at).unwrap_or(created);
    let ours = first(
        tx,
        "SELECT body, answer_state, answer, COALESCE(answered_at, sent_at, created_at) AS changed FROM preview_comments WHERE id = ?1",
        [&id],
        |r| {
            let text = |k: &str| r.get::<_, Option<String>>(k);
            Ok((
                (text("body")?, text("answer_state")?, text("answer")?),
                r.time("changed")?,
            ))
        },
    )?;
    if let Some((now, at)) = &ours {
        let theirs = (
            Some(c.body.clone()),
            c.answer_state.clone(),
            c.answer.clone(),
        );
        if *now == theirs && at.timestamp_millis() == changed.timestamp_millis() {
            return Ok(Outcome::Unchanged);
        }
        if let Some(keep) = newer(mode, Some(changed), Some(*at)) {
            return Ok(keep);
        }
    }
    let preview = match c.file.as_deref().filter(|p| !p.is_empty()) {
        None => None,
        Some(path) => {
            let kind = c
                .file_kind
                .as_deref()
                .or_else(|| crate::preview::output_kind(std::path::Path::new(path)));
            exec(
                tx,
                "INSERT INTO previews (id, task_id, run_id, session_id, path, kind, origin, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,'handed',?7,?7) ON CONFLICT (task_id, path) DO NOTHING",
                params![
                    tting_task_manager_base::ids::new_id(), task, run, chat, path, kind.unwrap_or("other"), Ms(created)
                ],
            )?;
            first(
                tx,
                "SELECT id FROM previews WHERE task_id = ?1 AND path = ?2",
                [task.as_str(), path],
                |r| r.get::<_, String>(0),
            )?
        }
    };
    let sent_to = match c.sent_to.as_deref().and_then(|t| t.strip_prefix("run:")) {
        Some(r) => Some(format!("run:{}", resolve(tx, Kind::Run, r)?)),
        None => c.sent_to,
    };
    exec(
        tx,
        // 번호가 이미 쓰였으면 다음 번호를 준다
        "INSERT INTO preview_comments (id, task_id, n, preview_id, run_id, anchor, quote, page, rect, mark, body, sent_at, sent_to,
           answer_state, answer, answered_at, created_at)
         VALUES (?1, ?2,
           CASE WHEN ?3 IS NULL OR EXISTS (SELECT 1 FROM preview_comments WHERE task_id = ?2 AND n = ?3 AND id <> ?1)
             THEN (SELECT COALESCE(max(n), 0) + 1 FROM preview_comments WHERE task_id = ?2) ELSE ?3 END,
           ?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
         ON CONFLICT (id) DO UPDATE SET body = excluded.body, sent_at = excluded.sent_at, sent_to = excluded.sent_to,
           answer_state = excluded.answer_state, answer = excluded.answer, answered_at = excluded.answered_at",
        params![
            id, task, c.n, preview, run, c.anchor, c.quote, c.page, c.rect.map(Json), c.mark, c.body,
            c.sent_at.map(Ms), sent_to, c.answer_state, c.answer, c.answered_at.map(Ms), Ms(created),
        ],
    )?;
    Ok(if ours.is_some() {
        Outcome::Updated
    } else {
        Outcome::Created
    })
}
