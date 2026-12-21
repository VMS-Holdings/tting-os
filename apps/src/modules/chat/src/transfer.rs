//! 대화와 붙인 파일 내보내기 · 가져오기.

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::time::kst_date;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Json, Ms, Op, RowExt, all, exec, outbox, scalar};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_transfer::{Kind, Mode, Outcome, Page, PageBuilder, newer, resolve};

use crate::files::{self, File};
use crate::store::{self, Message, Session};
use crate::topics::{self, Topic};

const CHATS: i64 = 50;
const MESSAGES: i64 = 200;

/// 긴 대화는 같은 `id` 로 여러 레코드에 나눠 낸다. `after` 는 `<행>:<마지막 순번>`.
pub fn page(c: &Connection, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let (mut row, mut seq) = after
        .and_then(|a| a.split_once(':'))
        .and_then(|(r, s)| Some((r.parse::<i64>().ok()?, s.parse::<i64>().ok()?)))
        .unwrap_or((0, 0));
    let mut out = PageBuilder::new(Kind::Chat, budget);
    loop {
        // 순번이 남았으면 그 대화부터 이어 낸다
        let rows: Vec<(i64, String)> = all(
            c,
            "SELECT rowid, id FROM chat_sessions WHERE deleted_at IS NULL AND (rowid > ?1 OR (rowid = ?1 AND ?2 > 0)) ORDER BY rowid LIMIT ?3",
            (row, seq, CHATS),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if rows.is_empty() {
            return Ok(out.finish(None));
        }
        for (n, id) in rows {
            if n != row {
                (row, seq) = (n, 0);
            }
            loop {
                let s = store::get_in(c, &id)?;
                let (messages, last) = messages(c, &id, seq, out.room())?;
                let more = last.is_some();
                let topic = match &s.topic_id {
                    Some(t) => topics::get(c, t)?,
                    None => None,
                };
                let go_on = out.push(record(s, topic, messages));
                seq = last.unwrap_or(0);
                if !go_on {
                    return Ok(out.finish(Some(format!("{row}:{seq}"))));
                }
                if !more {
                    break;
                }
            }
        }
    }
}

/// `after` 뒤 메시지를 `room` 만큼, 첫 메시지와 같은 날 것만. 남은 것이 있으면 마지막 순번도.
fn messages(
    c: &Connection,
    id: &str,
    after: i64,
    room: usize,
) -> AppResult<(Vec<Value>, Option<i64>)> {
    let mut used = 0;
    let mut out = Vec::new();
    let mut last = after;
    let mut first = None;
    loop {
        let rows = store::messages_after(c, id, last, MESSAGES)?;
        if rows.is_empty() {
            return Ok((out, None));
        }
        for m in rows {
            let day = kst_date(m.at);
            let next_day = first.is_some_and(|d| d != day);
            if !out.is_empty() && (used >= room || next_day) {
                return Ok((out, Some(last)));
            }
            first.get_or_insert(day);
            last = m.seq;
            let v =
                json!({"seq": m.seq, "role": m.role, "text": m.text, "at": m.at, "meta": m.meta});
            used += v.to_string().len();
            out.push(v);
        }
    }
}

/// 엔진 세션 id · 폴더 · 기록 파일은 이 컴퓨터의 것이라 내지 않는다. 주제는 이름으로, 그 배치는 칸에 열려 있던 대화에 실어 낸다.
fn record(s: Session, topic: Option<Topic>, messages: Vec<Value>) -> Value {
    let (topic, layout) = topic.map_or((None, None), |t| (Some(t.title), t.layout));
    let layout = layout.filter(|l| l.to_string().contains(&s.id));
    json!({
        "id": s.id, "kind": s.kind, "title": s.title, "task": s.task_id, "workspace": s.workspace,
        "project": s.project, "topic": topic, "topic_layout": layout, "parent": s.parent_session_id, "role": s.role, "model": s.model, "turns": s.turns, "cost_usd": s.cost_usd,
        "started_at": s.started_at, "last_at": s.last_at, "done_at": s.done_at, "messages": messages,
    })
}

#[derive(Deserialize)]
struct In {
    id: String,
    kind: Option<String>,
    title: Option<String>,
    task: Option<String>,
    workspace: Option<String>,
    project: Option<String>,
    topic: Option<String>,
    topic_layout: Option<Value>,
    parent: Option<String>,
    role: Option<String>,
    model: Option<String>,
    turns: Option<i64>,
    cost_usd: Option<f64>,
    started_at: Option<DateTime<Utc>>,
    last_at: Option<DateTime<Utc>>,
    done_at: Option<DateTime<Utc>>,
    #[serde(default)]
    messages: Vec<InMessage>,
}

#[derive(Deserialize)]
struct InMessage {
    seq: Option<i64>,
    role: String,
    text: Option<String>,
    at: Option<DateTime<Utc>>,
    #[serde(default)]
    meta: Value,
}

fn exists(c: &Connection, table: &str, id: &str) -> AppResult<bool> {
    scalar(
        c,
        &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
        [id],
    )
}

fn task_of(tx: &Transaction<'_>, task: Option<&str>) -> AppResult<Option<String>> {
    let Some(t) = task else { return Ok(None) };
    let id = resolve(tx, Kind::Task, t)?;
    if exists(tx, "items", &id)? {
        return Ok(Some(id));
    }
    Err(AppError::invalid(format!("task {t} is not here")))
}

/// 긴 대화가 여러 레코드로 오므로 어느 방식이든 없는 메시지는 더한다. 이미 있는 대화에 더해졌으면 엔진을 새로 열어 앞 대화를 이어 읽게 한다.
pub fn import(tx: &Transaction<'_>, v: &Value, mode: Mode) -> AppResult<Outcome> {
    let s: In = serde_json::from_value(v.clone())?;
    let id = resolve(tx, Kind::Chat, &s.id)?;
    let task = task_of(tx, s.task.as_deref())?;
    let ours = match store::get_in(tx, &id) {
        Ok(o) => Some(o),
        Err(AppError::NotFound(_)) => None,
        Err(e) => return Err(e),
    };
    let first_at = s.messages.iter().filter_map(|m| m.at).min();
    let last_at = s.messages.iter().filter_map(|m| m.at).max();
    let started = s
        .started_at
        .or(first_at)
        .or(s.last_at)
        .unwrap_or_else(Utc::now);
    let last = s.last_at.or(last_at).unwrap_or(started);
    if ours.is_none() {
        let topic = match s.topic.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => Some(topics::named(
                tx,
                t,
                s.workspace.as_deref(),
                s.topic_layout.as_ref(),
            )?),
            None => None,
        };
        let parent = match &s.parent {
            Some(p) => Some(resolve(tx, Kind::Chat, p)?),
            None => None,
        };
        let parent = match parent {
            Some(p) if exists(tx, "chat_sessions", &p)? => Some(p),
            _ => None,
        };
        let answers = s.messages.iter().filter(|m| m.role == "assistant").count() as i64;
        exec(
            tx,
            "INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, title, project, workspace, model, started_at, last_at, done_at, turns, cost_usd, topic_id, parent_session_id, role, reported_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17, CASE WHEN ?16 IS NOT NULL THEN ?11 END)",
            params![
                id,
                s.kind.as_deref().unwrap_or("app"),
                store::new_uuid(),
                task,
                kst_date(started),
                s.title.as_deref().map(tting_task_manager_scrub::scrub),
                s.project,
                s.workspace,
                s.model,
                Ms(started),
                Ms(last),
                s.done_at.map(Ms),
                s.turns.unwrap_or(answers),
                s.cost_usd.unwrap_or(0.0),
                topic,
                parent,
                s.role,
            ],
        )?;
    }
    let (mut added, mut differs) = (0, 0);
    for (i, m) in s.messages.iter().enumerate() {
        let seq = m.seq.unwrap_or(i as i64 + 1);
        let text = m.text.as_deref().map(tting_task_manager_scrub::scrub);
        let have: Option<Message> = store::message(tx, &id, seq)?;
        match have {
            Some(h) if h.text.as_deref().map(tting_task_manager_scrub::scrub) == text => continue,
            Some(_) if mode != Mode::Overwrite => {
                differs += 1;
                continue;
            }
            _ => {}
        }
        exec(
            tx,
            "INSERT OR REPLACE INTO chat_messages (session_id, seq, role, text, meta, at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                id,
                seq,
                m.role,
                text,
                Json(if m.meta.is_object() {
                    tting_task_manager_scrub::scrub_value(&m.meta)
                } else {
                    json!({})
                }),
                Ms(m.at.unwrap_or(last)),
            ],
        )?;
        outbox(
            tx,
            "chat_messages",
            &store::message_key(&id, seq),
            Op::Upsert,
        )?;
        added += 1;
    }
    if added > 0 {
        exec(
            tx,
            "UPDATE chat_sessions SET claude_session_id = ?2, engine_started = 0, carry_over = 1, last_at = max(last_at, ?3) WHERE id = ?1",
            params![id, store::new_uuid(), Ms(last)],
        )?;
    }
    let Some(o) = ours else {
        return Ok(Outcome::Created);
    };
    let edited = (s.title.is_some() && s.title != o.title)
        || (s.model.is_some() && s.model != o.model)
        || s.done_at != o.done_at;
    if edited && newer(mode, Some(last), Some(o.last_at)).is_none() {
        exec(
            tx,
            "UPDATE chat_sessions SET title = COALESCE(?2, title), model = COALESCE(?3, model), done_at = ?4 WHERE id = ?1",
            params![id, s.title, s.model, s.done_at.map(Ms)],
        )?;
        added += 1;
    }
    Ok(if differs > 0 {
        Outcome::Conflict(format!(
            "{differs} messages differ from the ones here at the same place; {added} new ones were added"
        ))
    } else if added > 0 {
        Outcome::Updated
    } else {
        Outcome::Unchanged
    })
}

/// 붙인 파일의 줄. `path` 는 이 컴퓨터의 절대 경로다 (묶음을 만들 때 안쪽 경로로 바꾼다).
pub fn files_page(
    ctx: &Ctx,
    c: &Connection,
    after: Option<&str>,
    budget: usize,
) -> AppResult<Page> {
    let row: i64 = after.and_then(|a| a.parse().ok()).unwrap_or(0);
    let rows = all(
        c,
        &format!(
            "SELECT rowid, created_at, {} FROM files WHERE rowid > ?1 AND (task_id IS NOT NULL OR session_id IS NOT NULL) ORDER BY rowid",
            files::COLS
        ),
        [row],
        |r| {
            Ok((
                r.get::<_, i64>("rowid")?,
                r.time("created_at")?,
                File::from_row(r)?,
            ))
        },
    )?;
    let mut out = PageBuilder::new(Kind::File, budget);
    for (n, at, f) in rows {
        let go_on = out.push(json!({
            "id": f.id, "name": f.name, "mime": f.mime, "size": f.size, "task": f.task_id,
            "chat": f.session_id, "created_at": at, "path": files::path_of(ctx, &f),
        }));
        if !go_on {
            return Ok(out.finish(Some(n.to_string())));
        }
    }
    Ok(out.finish(None))
}

/// `dir` 은 묶음을 푼 폴더. `dry_run` 이면 내용은 읽어 보기만 하고 복사하지 않는다.
pub fn import_file(
    ctx: &Ctx,
    tx: &Transaction<'_>,
    dir: &Path,
    v: &Value,
    dry_run: bool,
) -> AppResult<Outcome> {
    let s = |k: &str| v[k].as_str();
    let id = resolve(tx, Kind::File, s("id").unwrap_or_default())?;
    let chat = match s("chat") {
        Some(c) => {
            let chat = resolve(tx, Kind::Chat, c)?;
            if !exists(tx, "chat_sessions", &chat)? {
                return Err(AppError::invalid(format!("chat {c} is not here")));
            }
            Some(chat)
        }
        None => None,
    };
    let task = task_of(tx, s("task"))?;
    if task.is_none() && chat.is_none() {
        return Err(AppError::invalid("`task` or `chat` is required"));
    }
    // 내용은 바뀌지 않으므로 같은 id 면 같은 파일이다
    if exists(tx, "files", &id)? {
        return Ok(Outcome::Unchanged);
    }
    let bytes = tting_task_manager_transfer::content(dir, v)?;
    let f = File {
        id,
        name: files::safe_name(s("name").unwrap_or_default()),
        mime: s("mime").unwrap_or(files::DEFAULT_MIME).into(),
        size: bytes.len() as i64,
        task_id: task,
        session_id: chat,
    };
    let at: Option<DateTime<Utc>> = s("created_at").and_then(|t| t.parse().ok());
    exec(
        tx,
        "INSERT INTO files (id, name, mime, size, task_id, session_id, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            f.id,
            f.name,
            f.mime,
            f.size,
            f.task_id,
            f.session_id,
            at.map_or_else(Ms::now, Ms)
        ],
    )?;
    if !dry_run {
        let path = files::path_of(ctx, &f);
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(AppError::internal)?;
        }
        std::fs::write(&path, bytes).map_err(AppError::internal)?;
    }
    Ok(Outcome::Created)
}
