//! `chat_sessions` · `chat_messages` (chat 크레이트만 쓴다).

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::chat_models::{Engine, engine_of_model};
use tting_task_manager_base::{AppError, AppResult, ids::new_id, refs::to_ref};
use tting_task_manager_db::rusqlite::types::Value as SqlValue;
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params, params_from_iter};
use tting_task_manager_db::{Json, Ms, Op, RowExt, Store, all, exec, first, outbox, scalar};

use crate::tokens::{Context, Counted, Spent};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub kind: String,
    pub claude_session_id: String,
    pub task_id: Option<String>,
    /// 할 일 방의 이름 · 상태는 저장해 두지 않고 그 할 일에서 읽는다.
    pub task_title: Option<String>,
    pub task_status: Option<String>,
    pub date: NaiveDate,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub project: Option<String>,
    /// 자유 대화가 속한 workspace (할 일 방은 할 일의 workspace).
    pub workspace: Option<String>,
    pub model: Option<String>,
    pub transcript_path: Option<String>,
    pub started_at: DateTime<Utc>,
    pub last_at: DateTime<Utc>,
    pub turns: i64,
    pub cost_usd: f64,
    pub done_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub engine_started: bool,
    pub carry_over: bool,
    pub merged_sent: Vec<String>,
    /// 일반 대화로 시작했다가 할 일에 붙은 대화. 할 일 방이면서 일반 대화 목록에도 남는다.
    pub from_free: bool,
    /// AI 비서가 연 대화. 답한 쪽의 이름을 비서 이름으로 보인다.
    pub assistant: bool,
    pub topic_id: Option<String>,
    pub parent_session_id: Option<String>,
    pub role: Option<String>,
    /// 앱이 꺼져 답이 끊긴 때. 다시 답하거나 그대로 두면 빈다
    pub interrupted_at: Option<DateTime<Utc>>,
    /// 안 읽은 답이 있다 (`UNSEEN`). 할 일 대화를 숨긴 화면이 새 답을 알린다
    pub unread: bool,
    pub tokens: Spent,
    /// 쓴 토큰을 엔진의 기록에 맞춘 적이 있다
    #[serde(skip)]
    pub tokens_settled: bool,
    pub context: Option<Context>,
}

const SESSION_COLS: &str = "id, kind, claude_session_id, task_id, date, title, cwd, project, workspace, model, transcript_path, started_at, last_at, turns, cost_usd, done_at, deleted_at, engine_started, carry_over, merged_sent, from_free, topic_id, parent_session_id, role, interrupted_at,
 tokens_input, tokens_output, tokens_cache_write, tokens_cache_read, cli_tokens_input IS NOT NULL AS tokens_settled,
 context_tokens, context_max, context_parts,
 EXISTS (SELECT 1 FROM assistant_sessions a WHERE a.session_id = chat_sessions.id) AS assistant,
 (SELECT i.title FROM items i WHERE i.id = chat_sessions.task_id) AS task_title,
 (SELECT i.status FROM items i WHERE i.id = chat_sessions.task_id) AS task_status,
 (answered_at IS NOT NULL AND (seen_at IS NULL OR seen_at < answered_at)) AS unread";

impl Session {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            kind: r.get("kind")?,
            claude_session_id: r.get("claude_session_id")?,
            task_id: r.get("task_id")?,
            task_title: r.get("task_title")?,
            task_status: r.get("task_status")?,
            date: r.get("date")?,
            title: r.get("title")?,
            cwd: r.get("cwd")?,
            project: r.get("project")?,
            workspace: r.get("workspace")?,
            model: r.get("model")?,
            transcript_path: r.get("transcript_path")?,
            started_at: r.time("started_at")?,
            last_at: r.time("last_at")?,
            turns: r.get("turns")?,
            cost_usd: r.get("cost_usd")?,
            done_at: r.time_opt("done_at")?,
            deleted_at: r.time_opt("deleted_at")?,
            engine_started: r.get("engine_started")?,
            carry_over: r.get("carry_over")?,
            merged_sent: r.json("merged_sent")?,
            from_free: r.get("from_free")?,
            assistant: r.get("assistant")?,
            topic_id: r.get("topic_id")?,
            parent_session_id: r.get("parent_session_id")?,
            role: r.get("role")?,
            interrupted_at: r.time_opt("interrupted_at")?,
            unread: r.get("unread")?,
            tokens: Spent {
                input: r.get("tokens_input")?,
                output: r.get("tokens_output")?,
                cache_write: r.get("tokens_cache_write")?,
                cache_read: r.get("tokens_cache_read")?,
            },
            tokens_settled: r.get("tokens_settled")?,
            context: match r.get::<_, Option<i64>>("context_tokens")? {
                Some(tokens) => Some(Context {
                    tokens,
                    max: r.get("context_max")?,
                    parts: r.json_opt("context_parts")?,
                }),
                None => None,
            },
        })
    }

    pub fn engine(&self) -> Engine {
        engine_of_model(self.model.as_deref().unwrap_or(""))
    }

    /// 화면용 JSON (`task_ref` · `engine` 포함).
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(m) = &mut v {
            m.insert(
                "task_ref".into(),
                json!(self.task_id.as_deref().map(to_ref)),
            );
            m.insert("engine".into(), json!(self.engine()));
        }
        v
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub session_id: String,
    pub seq: i64,
    pub role: String,
    pub text: Option<String>,
    pub meta: Value,
    pub at: DateTime<Utc>,
}

impl Message {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            session_id: r.get("session_id")?,
            seq: r.get("seq")?,
            role: r.get("role")?,
            text: r.get("text")?,
            meta: r.json("meta")?,
            at: r.time("at")?,
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewSession {
    pub kind: String,
    pub task_id: Option<String>,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub project: Option<String>,
    pub workspace: Option<String>,
    pub model: Option<String>,
    pub topic_id: Option<String>,
    pub parent_session_id: Option<String>,
    pub role: Option<String>,
}

/// UUID v4 (claude `--session-id`). ULID 난수 128비트에 버전·변형 비트만 세운다.
pub(crate) fn new_uuid() -> String {
    let mut b = ulid::Ulid::new().0.to_be_bytes();
    // 앞 48비트는 시간이라 섞는다
    let r = ulid::Ulid::new().0.to_be_bytes();
    for i in 0..6 {
        b[i] ^= r[15 - i];
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

fn not_found(id: &str) -> AppError {
    AppError::not_found(format!("conversation {id}")).keyed(
        "server.error.chat_not_found",
        "session",
        id,
    )
}

/// 세션 한 행을 바꾸는 UPDATE 한 번.
async fn update<P>(db: &Store, sql: &'static str, args: P) -> AppResult<usize>
where
    P: tting_task_manager_db::rusqlite::Params + Send + 'static,
{
    db.write(move |tx| exec(tx, sql, args)).await
}

/// 맡긴 일은 만들 때부터 일하는 중이다: 첫 말이 닿기 전에 끝난 형제가 이 일까지 끝난 것으로 보지 않는다.
pub fn insert(tx: &Transaction<'_>, s: &NewSession) -> AppResult<Session> {
    if !matches!(s.kind.as_str(), "app" | "run" | "terminal") {
        return Err(AppError::invalid(format!(
            "unknown conversation kind: {}",
            s.kind
        )));
    }
    first(
        tx,
        &format!(
            "INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, title, cwd, project, model, started_at, last_at, workspace, topic_id, parent_session_id, role, turn_started_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10,?11,?12,?13,?14, CASE WHEN ?13 IS NOT NULL THEN ?10 END) RETURNING {SESSION_COLS}"
        ),
        params![
            new_id(),
            s.kind,
            new_uuid(),
            s.task_id,
            tting_task_manager_base::time::today_kst(),
            s.title,
            s.cwd,
            s.project,
            s.model,
            Ms::now(),
            s.workspace,
            s.topic_id,
            s.parent_session_id,
            s.role,
        ],
        Session::from_row,
    )?
    .ok_or_else(|| AppError::internal("insert returned no row"))
}

pub(crate) fn task_deleted_in(c: &Connection, task: Option<&str>) -> AppResult<bool> {
    scalar(
        c,
        "SELECT EXISTS (SELECT 1 FROM items WHERE id = ?1 AND invalid_at IS NOT NULL)",
        [task],
    )
}

pub async fn create(db: &Store, s: NewSession) -> AppResult<Session> {
    db.write(move |tx| insert(tx, &s)).await
}

pub fn get_in(c: &Connection, id: &str) -> AppResult<Session> {
    first(
        c,
        &format!("SELECT {SESSION_COLS} FROM chat_sessions WHERE id = ?1"),
        [id],
        Session::from_row,
    )?
    .ok_or_else(|| not_found(id))
}

pub async fn get(db: &Store, id: &str) -> AppResult<Session> {
    let id = id.to_owned();
    db.read(move |c| get_in(c, &id)).await
}

/// 할 일의 Task Chat (kind='app', 1:1).
pub async fn task_chat(db: &Store, task_id: &str) -> AppResult<Option<Session>> {
    let task_id = task_id.to_owned();
    db.read(move |c| {
        first(
            c,
            &format!(
                "SELECT {SESSION_COLS} FROM chat_sessions WHERE kind = 'app' AND task_id = ?1 AND deleted_at IS NULL ORDER BY started_at LIMIT 1"
            ),
            [&task_id],
            Session::from_row,
        )
    })
    .await
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RoomFilter {
    pub date: Option<NaiveDate>,
    pub task: Option<String>,
    /// 기본 `app`. `all` 이면 종류 무관, `task` 는 할 일 방만, `free` 는 할 일 없는 대화 · 할 일에 붙은 일반 대화 · 터미널 세션.
    pub kind: Option<String>,
    pub limit: Option<i64>,
    /// `(workspace, 기본 workspace)`: 할 일 방은 할 일의 workspace, 자유 대화는 자기 workspace(없으면 기본)로 거른다.
    #[serde(skip)]
    pub workspace: Option<(String, String)>,
}

const TOPIC_ROOMS_MAX: i64 = 2_000;

pub fn list_in(c: &Connection, f: &RoomFilter) -> AppResult<Vec<Session>> {
    let mut sql = format!("SELECT {SESSION_COLS} FROM chat_sessions WHERE deleted_at IS NULL");
    let mut args: Vec<SqlValue> = Vec::new();
    match f.kind.as_deref() {
        Some("all") => {}
        Some("task") => sql.push_str(" AND kind = 'app' AND task_id IS NOT NULL"),
        Some("free") => sql.push_str(
            " AND (kind = 'terminal' OR (kind = 'app' AND (task_id IS NULL OR from_free = 1)))",
        ),
        Some(k) => {
            sql.push_str(" AND kind = ?");
            args.push(k.to_string().into());
        }
        None => sql.push_str(" AND kind = 'app'"),
    }
    if let Some(d) = f.date {
        sql.push_str(" AND date = ?");
        args.push(d.to_string().into());
    }
    if let Some(t) = &f.task {
        sql.push_str(" AND task_id = ?");
        args.push(tting_task_manager_base::refs::parse_ref(t)?.into());
    }
    if let Some((ws, default)) = &f.workspace {
        sql.push_str(
            " AND COALESCE((SELECT i.workspace FROM items i WHERE i.id = chat_sessions.task_id), workspace, ?) = ?",
        );
        args.push(default.clone().into());
        args.push(ws.clone().into());
    }
    let limit = f.limit.unwrap_or(100).clamp(1, 500);
    if f.kind.as_deref() == Some("free") {
        // 주제에 든 대화는 오래돼도 빠지지 않는다: 저장한 패인 배치가 가리킨다
        sql = format!(
            "SELECT * FROM (SELECT *, row_number() OVER (ORDER BY last_at DESC) AS nth FROM ({sql}))
             WHERE topic_id IS NOT NULL OR nth <= ? ORDER BY last_at DESC LIMIT {TOPIC_ROOMS_MAX}"
        );
    } else {
        sql.push_str(" ORDER BY last_at DESC LIMIT ?");
    }
    args.push(limit.into());
    all(c, &sql, params_from_iter(args), Session::from_row)
}

/// 그날 시작한 대화의 `(모델, 종류, 쓴 금액)`.
pub async fn spend_on(db: &Store, day: NaiveDate) -> AppResult<Vec<(Option<String>, String, f64)>> {
    db.read(move |c| {
        all(
            c,
            "SELECT model, kind, cost_usd FROM chat_sessions WHERE date = ?1 AND deleted_at IS NULL",
            [day.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    })
    .await
}

pub async fn list(db: &Store, f: &RoomFilter) -> AppResult<Vec<Session>> {
    let f = f.clone();
    db.read(move |c| list_in(c, &f)).await
}

/// CLI 출력의 한 자리: 어느 CLI 의 몇 번째인가.
#[derive(Debug, Clone)]
pub(crate) struct At {
    pub launch: String,
    pub pos: i64,
}

/// `at` 까지 저장했다고 적는다. 이미 저장한 자리면 `false`: 그 일을 다시 하지 않는다.
fn advance(tx: &Transaction<'_>, id: &str, at: &At) -> AppResult<bool> {
    let n = exec(
        tx,
        "UPDATE chat_sessions SET cli_launch = ?2, cli_pos = ?3
         WHERE id = ?1 AND NOT (cli_launch IS ?2 AND COALESCE(cli_pos, -1) >= ?3)",
        params![id, at.launch, at.pos],
    )?;
    Ok(n > 0)
}

/// 이 CLI 의 출력에서 마지막으로 저장한 자리.
pub(crate) async fn saved_pos(db: &Store, id: &str, launch: &str) -> AppResult<i64> {
    let (id, launch) = (id.to_owned(), launch.to_owned());
    let pos = db
        .read(move |c| {
            first(
                c,
                "SELECT cli_pos FROM chat_sessions WHERE id = ?1 AND cli_launch = ?2",
                (&id, &launch),
                |r| r.get::<_, Option<i64>>(0),
            )
        })
        .await?;
    Ok(pos.flatten().unwrap_or(-1))
}

/// `seq` 뒤에 사용자 쪽에서 한 말 (순번, 글, meta).
pub(crate) async fn said_after(
    db: &Store,
    id: &str,
    seq: i64,
) -> AppResult<Vec<(i64, String, Value)>> {
    let id = id.to_owned();
    db.read(move |c| {
        all(
            c,
            "SELECT seq, COALESCE(text, ''), meta FROM chat_messages
             WHERE session_id = ?1 AND role = 'user' AND seq > ?2 ORDER BY seq",
            params![id, seq],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Json<Value>>(2)?.0)),
        )
    })
    .await
}

/// 답이 끝나지 않은 것으로 적혀 있는가.
pub(crate) async fn is_open(db: &Store, id: &str) -> AppResult<bool> {
    let id = id.to_owned();
    db.read(move |c| {
        scalar(
            c,
            "SELECT turn_started_at IS NOT NULL FROM chat_sessions WHERE id = ?1",
            [&id],
        )
    })
    .await
}

/// 메시지 하나 저장. `BEGIN IMMEDIATE` 로 파일 쓰기 잠금을 잡은 뒤 순번을 매기므로 `seq` 가 엇갈리지 않는다.
pub async fn add_message(
    db: &Store,
    session_id: &str,
    role: &str,
    text: Option<&str>,
    meta: Value,
) -> AppResult<i64> {
    let seq = insert_message(db, session_id, role, text, meta, None).await?;
    seq.ok_or_else(|| AppError::internal("message not saved"))
}

/// CLI 의 출력에서 나온 메시지. 그 자리를 이미 저장했으면 아무 일도 하지 않는다.
pub(crate) async fn add_message_at(
    db: &Store,
    session_id: &str,
    role: &str,
    text: &str,
    meta: Value,
    at: At,
) -> AppResult<()> {
    insert_message(db, session_id, role, Some(text), meta, Some(at)).await?;
    Ok(())
}

async fn insert_message(
    db: &Store,
    session_id: &str,
    role: &str,
    text: Option<&str>,
    meta: Value,
    at: Option<At>,
) -> AppResult<Option<i64>> {
    let (session_id, role, text) = (
        session_id.to_owned(),
        role.to_owned(),
        text.map(tting_task_manager_scrub::scrub),
    );
    db.write(move |tx| {
        if let Some(at) = &at
            && !advance(tx, &session_id, at)?
        {
            return Ok(None);
        }
        let seq: i64 = scalar(
            tx,
            "SELECT COALESCE(max(seq), 0) + 1 FROM chat_messages WHERE session_id = ?1",
            [&session_id],
        )?;
        let now = Ms::now();
        exec(
            tx,
            "INSERT INTO chat_messages (session_id, seq, role, text, meta, at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![session_id, seq, role, text, Json(&meta), now],
        )?;
        exec(
            tx,
            "UPDATE chat_sessions SET last_at = ?2 WHERE id = ?1",
            params![session_id, now],
        )?;
        outbox(tx, "chat_messages", &message_key(&session_id, seq), Op::Upsert)?;
        Ok(Some(seq))
    })
    .await
}

/// 검색 색인 변경 기록의 `chat_messages` 키.
pub fn message_key(session_id: &str, seq: i64) -> String {
    format!("{session_id}/{seq}")
}

/// 도구 단계의 결과 표시 (`meta.tool.isError` · `background` · 새 파일을 만들었으면 `created`).
pub async fn mark_tool_result(
    db: &Store,
    session_id: &str,
    tool_id: &str,
    is_error: bool,
    background: Option<bool>,
    created: bool,
) -> AppResult<()> {
    let mut patch = json!({"done": true, "isError": is_error});
    if created {
        patch["created"] = json!(true);
    }
    if let Some(b) = background {
        patch["background"] = json!(b);
    }
    update(
        db,
        "UPDATE chat_messages SET meta = json_set(meta, '$.tool', json_patch(COALESCE(meta -> '$.tool', '{}'), ?3))
         WHERE session_id = ?1 AND role = 'tool' AND meta ->> '$.tool.id' = ?2",
        (session_id.to_owned(), tool_id.to_owned(), Json(patch)),
    )
    .await?;
    Ok(())
}

pub async fn messages(
    db: &Store,
    session_id: &str,
    before_seq: Option<i64>,
    limit: i64,
) -> AppResult<Vec<Message>> {
    let session_id = session_id.to_owned();
    let mut rows = db
        .read(move |c| {
            all(
                c,
                "SELECT session_id, seq, role, text, meta, at FROM chat_messages
                 WHERE session_id = ?1 AND (?2 IS NULL OR seq < ?2) ORDER BY seq DESC LIMIT ?3",
                params![session_id, before_seq, limit.clamp(1, 1000)],
                Message::from_row,
            )
        })
        .await?;
    rows.reverse();
    Ok(rows)
}

/// `after` 뒤의 메시지를 순번대로.
pub(crate) fn messages_after(
    c: &Connection,
    session_id: &str,
    after: i64,
    limit: i64,
) -> AppResult<Vec<Message>> {
    all(
        c,
        "SELECT session_id, seq, role, text, meta, at FROM chat_messages WHERE session_id = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3",
        (session_id, after, limit),
        Message::from_row,
    )
}

pub(crate) fn message(c: &Connection, session_id: &str, seq: i64) -> AppResult<Option<Message>> {
    first(
        c,
        "SELECT session_id, seq, role, text, meta, at FROM chat_messages WHERE session_id = ?1 AND seq = ?2",
        (session_id, seq),
        Message::from_row,
    )
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Cost {
    pub turn: Option<f64>,
    /// 앞 CLI 들의 것까지 이은 누적
    pub total: f64,
}

/// 턴 하나가 끝났다 (`turns + 1`, 비용 누적). `open` 이면 배경 작업이나 기다리는 말이 남아 답이 이어진다.
pub async fn finish_turn(db: &Store, id: &str, cost: f64, open: bool) -> AppResult<()> {
    let cost = Cost {
        turn: Some(cost),
        total: 0.0,
    };
    finish_turn_at(db, id, cost, Spent::default(), open, None)
        .await
        .map(drop)
}

/// 더한 비용을 돌려준다. `at` 이 이미 저장한 자리면 턴을 두 번 세지 않는다.
pub(crate) async fn finish_turn_at(
    db: &Store,
    id: &str,
    cost: Cost,
    tokens: Spent,
    open: bool,
    at: Option<At>,
) -> AppResult<f64> {
    let id = id.to_owned();
    db.write(move |tx| {
        if let Some(at) = &at
            && !advance(tx, &id, at)?
        {
            return Ok(0.0);
        }
        let counted: Option<f64> = scalar(
            tx,
            "SELECT cli_cost_usd FROM chat_sessions WHERE id = ?1",
            [&id],
        )?;
        let counted = counted.unwrap_or(0.0);
        let spent = cost.turn.unwrap_or(cost.total - counted).max(0.0);
        exec(
            tx,
            "UPDATE chat_sessions SET turns = turns + 1, cost_usd = cost_usd + ?2, cli_cost_usd = ?5, last_at = ?3, engine_started = 1,
               turn_started_at = CASE WHEN ?4 THEN turn_started_at END, turn_seq = NULL, draft = NULL, resumes = 0 WHERE id = ?1",
            (&id, spent, Ms::now(), open, cost.total.max(counted)),
        )?;
        add_tokens_in(tx, &id, tokens)?;
        Ok(spent)
    })
    .await
}

/// 누적 비용 `total` 가운데 아직 더하지 않은 것을 더한다. 어디까지 더했는지 모르는 대화는 지금부터 센다.
pub(crate) async fn settle_cost(db: &Store, id: &str, total: f64) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET cost_usd = cost_usd + max(?2 - COALESCE(cli_cost_usd, ?2), 0.0), cli_cost_usd = ?2 WHERE id = ?1",
        (id.to_owned(), total),
    )
    .await?;
    Ok(())
}

pub(crate) async fn set_context(db: &Store, id: &str, c: Context) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET context_tokens = ?2, context_max = ?3, context_parts = ?4 WHERE id = ?1",
        (id.to_owned(), c.tokens, c.max, c.parts.map(Json)),
    )
    .await?;
    Ok(())
}

fn add_tokens_in(tx: &Transaction<'_>, id: &str, t: Spent) -> AppResult<()> {
    exec(
        tx,
        "UPDATE chat_sessions SET tokens_input = tokens_input + ?2, tokens_output = tokens_output + ?3,
           tokens_cache_write = tokens_cache_write + ?4, tokens_cache_read = tokens_cache_read + ?5,
           cli_tokens_input = COALESCE(cli_tokens_input, 0) + ?2, cli_tokens_output = COALESCE(cli_tokens_output, 0) + ?3,
           cli_tokens_cache_write = COALESCE(cli_tokens_cache_write, 0) + ?4, cli_tokens_cache_read = COALESCE(cli_tokens_cache_read, 0) + ?5
         WHERE id = ?1",
        (id, t.input, t.output, t.cache_write, t.cache_read),
    )?;
    Ok(())
}

/// 끊은 턴이 그때까지 쓴 토큰을 더한다. 더한 데까지 적으므로 그 뒤 기록 파일로 맞출 때 다시 더하지 않는다.
pub(crate) async fn add_tokens(db: &Store, id: &str, t: Spent) -> AppResult<()> {
    let id = id.to_owned();
    db.write(move |tx| add_tokens_in(tx, &id, t)).await
}

const TOKENS_SUM: &str = "SELECT tokens_input + tokens_output + tokens_cache_write + tokens_cache_read FROM chat_sessions WHERE id = ?1";

/// 이 대화의 Claude 기록에 쌓인 토큰 `c.spent` 가운데 아직 더하지 않은 것을 더한다. 더한 것이 있으면 `true`.
/// 비용과 달리 한 번도 맞추지 않은 대화는 처음부터 센다. 문맥은 엔진이 알려 준 적이 없을 때만 채운다.
pub(crate) async fn settle_tokens(db: &Store, id: &str, c: Counted) -> AppResult<bool> {
    let (id, t) = (id.to_owned(), c.spent);
    db.write(move |tx| {
        let before: i64 = scalar(tx, TOKENS_SUM, [&id])?;
        exec(
            tx,
            "UPDATE chat_sessions SET
               tokens_input = tokens_input + max(?2 - COALESCE(cli_tokens_input, 0), 0),
               tokens_output = tokens_output + max(?3 - COALESCE(cli_tokens_output, 0), 0),
               tokens_cache_write = tokens_cache_write + max(?4 - COALESCE(cli_tokens_cache_write, 0), 0),
               tokens_cache_read = tokens_cache_read + max(?5 - COALESCE(cli_tokens_cache_read, 0), 0),
               cli_tokens_input = max(?2, COALESCE(cli_tokens_input, 0)),
               cli_tokens_output = max(?3, COALESCE(cli_tokens_output, 0)),
               cli_tokens_cache_write = max(?4, COALESCE(cli_tokens_cache_write, 0)),
               cli_tokens_cache_read = max(?5, COALESCE(cli_tokens_cache_read, 0)),
               context_tokens = COALESCE(context_tokens, ?6)
             WHERE id = ?1",
            (&id, t.input, t.output, t.cache_write, t.cache_read, c.context),
        )?;
        Ok(scalar::<i64, _>(tx, TOKENS_SUM, [&id])? > before)
    })
    .await
}

/// Run 카드에 적는, 세션마다 마지막으로 잰 문맥의 크기와 한도.
pub async fn context_sizes(db: &Store, ids: Vec<String>) -> AppResult<HashMap<String, (i64, i64)>> {
    db.read(move |c| {
        let rows: Vec<(String, i64, i64)> = all(
            c,
            "SELECT id, context_tokens, context_max FROM chat_sessions
             WHERE id IN (SELECT value FROM json_each(?1)) AND context_tokens IS NOT NULL AND context_max > 0",
            [Json(ids)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(rows.into_iter().map(|(id, t, m)| (id, (t, m))).collect())
    })
    .await
}

/// `seq` 의 말에 답하기 시작했다. 켤 때 `turn_started_at` 이 남아 있으면 앱이 꺼져 끊긴 답이다.
/// 답하는 중이면 그 턴의 순번을 지킨다: `seq` 는 차례를 기다린다.
pub(crate) async fn begin_turn(db: &Store, id: &str, seq: i64) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET turn_started_at = ?2, interrupted_at = NULL,
           turn_seq = CASE WHEN turn_started_at IS NULL THEN ?3 ELSE COALESCE(turn_seq, ?3) END WHERE id = ?1",
        (id.to_owned(), Ms::now(), seq),
    )
    .await?;
    Ok(())
}

/// 답을 다 쓰지 않고 턴이 끝났다 (멈춤 · 엔진 오류).
pub(crate) async fn end_turn(db: &Store, id: &str) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET turn_started_at = NULL, draft = NULL WHERE id = ?1",
        (id.to_owned(),),
    )
    .await?;
    Ok(())
}

/// 아직 메시지로 남지 않은, 쓰고 있는 문단.
pub(crate) async fn save_draft(db: &Store, id: &str, text: Option<&str>) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET draft = ?2 WHERE id = ?1 AND turn_started_at IS NOT NULL",
        (id.to_owned(), text.map(tting_task_manager_scrub::scrub)),
    )
    .await?;
    Ok(())
}

/// 답을 쓰다 앱이 꺼진 대화와 지금까지 이어 간 횟수 (Run 의 대화는 Run 이 이어 간다).
pub(crate) async fn cut_off(db: &Store) -> AppResult<Vec<(String, i64)>> {
    db.read(|c| {
        all(
            c,
            "SELECT id, resumes FROM chat_sessions
             WHERE kind = 'app' AND turn_started_at IS NOT NULL AND deleted_at IS NULL ORDER BY turn_started_at",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
    .await
}

/// 끊긴 답을 기록으로 남긴다: 쓰던 문단은 끊긴 표시가 붙은 메시지가 되고, 대화는 끊긴 상태가 된다 (답하던 말의 순번은 남는다).
pub(crate) async fn settle_cut_off(db: &Store, id: &str) -> AppResult<()> {
    let key = id.to_owned();
    let draft: Option<String> = db
        .read(move |c| {
            Ok(first(
                c,
                "SELECT draft FROM chat_sessions WHERE id = ?1",
                [&key],
                |r| r.get::<_, Option<String>>(0),
            )?
            .flatten())
        })
        .await?;
    if let Some(d) = draft.filter(|d| !d.trim().is_empty()) {
        add_message(db, id, "assistant", Some(&d), json!({"interrupted": true})).await?;
    }
    update(
        db,
        "UPDATE chat_sessions SET interrupted_at = COALESCE(turn_started_at, ?2), turn_started_at = NULL, draft = NULL WHERE id = ?1",
        (id.to_owned(), Ms::now()),
    )
    .await?;
    Ok(())
}

/// 끊긴 답을 이어 가겠다고 잡는다. 그새 다른 곳에서 이어 갔거나 새 말을 했으면 `false`.
pub(crate) async fn claim_resume(db: &Store, id: &str) -> AppResult<bool> {
    let n = update(
        db,
        "UPDATE chat_sessions SET resumes = resumes + 1, interrupted_at = NULL, turn_started_at = ?2
         WHERE id = ?1 AND interrupted_at IS NOT NULL AND deleted_at IS NULL",
        (id.to_owned(), Ms::now()),
    )
    .await?;
    Ok(n > 0)
}

/// 끊긴 답을 그대로 둔다: 표시만 지운다.
pub(crate) async fn leave_cut_off(db: &Store, id: &str) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET interrupted_at = NULL, resumes = 0 WHERE id = ?1",
        (id.to_owned(),),
    )
    .await?;
    Ok(())
}

/// 아직 답을 다 받지 못한 말과 그 `meta`: 끊긴 턴의 물음과, 뒤에서 차례를 기다리던 말 · 맡긴 일의 답.
pub(crate) async fn unanswered(db: &Store, id: &str) -> AppResult<Vec<(String, Value)>> {
    let id = id.to_owned();
    db.read(move |c| {
        all(
            c,
            "SELECT text, meta FROM chat_messages
             WHERE session_id = ?1 AND role = 'user' AND text IS NOT NULL
               AND COALESCE(meta ->> '$.auto', '') NOT IN ('resume', 'authorize', 'account_switch')
               AND seq >= (SELECT turn_seq FROM chat_sessions WHERE id = ?1)
             ORDER BY seq",
            [&id],
            |r| Ok((r.get(0)?, r.json("meta")?)),
        )
    })
    .await
}

/// 그 턴에서 쓰다 끊긴 글. 엔진의 기록에는 없어 이어 갈 때 앱이 건넨다.
pub(crate) async fn cut_text(db: &Store, id: &str) -> AppResult<String> {
    let id = id.to_owned();
    let parts: Vec<String> = db
        .read(move |c| {
            all(
                c,
                "SELECT text FROM chat_messages
                 WHERE session_id = ?1 AND role = 'assistant' AND text IS NOT NULL AND meta ->> '$.interrupted' = 1
                   AND seq > (SELECT turn_seq FROM chat_sessions WHERE id = ?1)
                 ORDER BY seq",
                [&id],
                |r| r.get(0),
            )
        })
        .await?;
    Ok(parts.join("\n"))
}

/// 답을 아직 부모에게 전하지 않은 맡긴 일.
pub(crate) struct Child {
    pub id: String,
    pub title: Option<String>,
    pub role: Option<String>,
    /// 답을 쓰고 있거나, 다시 맡긴 일의 답을 기다린다
    pub working: bool,
    pub interrupted: bool,
}

pub(crate) async fn open_children(db: &Store, parent: &str) -> AppResult<Vec<Child>> {
    let parent = parent.to_owned();
    db.read(move |c| {
        all(
            c,
            "SELECT id, title, role, interrupted_at IS NOT NULL AS interrupted,
               turn_started_at IS NOT NULL OR EXISTS (
                 SELECT 1 FROM chat_sessions g WHERE g.parent_session_id = s.id
                   AND g.reported_at IS NULL AND g.interrupted_at IS NULL AND g.deleted_at IS NULL) AS working
             FROM chat_sessions s
             WHERE parent_session_id = ?1 AND reported_at IS NULL AND deleted_at IS NULL ORDER BY started_at, id",
            [&parent],
            |r| {
                Ok(Child {
                    id: r.get("id")?,
                    title: r.get("title")?,
                    role: r.get("role")?,
                    working: r.get("working")?,
                    interrupted: r.get("interrupted")?,
                })
            },
        )
    })
    .await
}

/// 답을 못 전한 채 남은 맡긴 일이 있고 모두 멈춰 있는 대화마다, 그 맡긴 일 하나 (켤 때 다시 전한다).
pub(crate) async fn unreported(db: &Store) -> AppResult<Vec<String>> {
    db.read(|c| {
        all(
            c,
            "SELECT min(id) FROM chat_sessions
             WHERE parent_session_id IS NOT NULL AND reported_at IS NULL AND interrupted_at IS NULL AND deleted_at IS NULL
             GROUP BY parent_session_id",
            [],
            |r| r.get(0),
        )
    })
    .await
}

/// 맡긴 일의 답을 `parent` 에 전했다. `parent` 도 맡은 일이면 이 답으로 다시 쓸 자기 답을 위로 새로 전해야 한다.
pub(crate) async fn mark_reported(db: &Store, parent: &str, ids: &[String]) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET reported_at = CASE WHEN id <> ?3 THEN ?2 END
         WHERE id = ?3 OR id IN (SELECT value FROM json_each(?1))",
        (Json(ids.to_vec()), Ms::now(), parent.to_owned()),
    )
    .await?;
    Ok(())
}

pub(crate) async fn last_answer(db: &Store, id: &str) -> AppResult<Option<String>> {
    let id = id.to_owned();
    db.read(move |c| {
        first(
            c,
            "SELECT text FROM chat_messages WHERE session_id = ?1 AND role = 'assistant' AND text IS NOT NULL ORDER BY seq DESC LIMIT 1",
            [&id],
            |r| r.get(0),
        )
    })
    .await
}

/// 앱이 꺼져 끊긴 채로 있는 대화와 그때 (`runs.live` 의 「끊김」).
pub fn interrupted_rooms(c: &Connection) -> AppResult<Vec<(String, DateTime<Utc>)>> {
    all(
        c,
        "SELECT id, interrupted_at FROM chat_sessions
         WHERE kind = 'app' AND interrupted_at IS NOT NULL AND deleted_at IS NULL
           AND (task_id IS NULL OR EXISTS (SELECT 1 FROM items i WHERE i.id = chat_sessions.task_id AND i.invalid_at IS NULL))",
        [],
        |r| Ok((r.get(0)?, r.time("interrupted_at")?)),
    )
}

/// 엔진이 이 세션을 만들었다. 첫 턴이 끝나기 전에 끊겨도 다음 실행은 `--resume` 으로 잇는다.
pub async fn mark_engine_started(db: &Store, id: &str, engine_session_id: &str) -> AppResult<bool> {
    let n = update(
        db,
        "UPDATE chat_sessions SET engine_started = 1 WHERE id = ?1 AND claude_session_id = ?2 AND engine_started = 0",
        (id.to_owned(), engine_session_id.to_owned()),
    )
    .await?;
    Ok(n > 0)
}

/// 안 읽은 답: AI 의 마지막 답이 끝난 때(`answered_at`)가 내가 그 방을 마지막으로 연 때(`seen_at`)보다 뒤다.
/// 이 열이 생기기 전에 끝난 답은 `answered_at` 이 비어 있어 읽은 것이다.
const UNSEEN: &str = "answered_at IS NOT NULL AND (seen_at IS NULL OR seen_at < answered_at)";

/// 답이 스스로 끝났다 (멈춘 턴은 아니다). 그 뒤로 방을 열지 않았으면 안 읽은 답이다.
pub async fn mark_answered(db: &Store, id: &str, failed: bool) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET answered_at = ?2, answer_failed = ?3 WHERE id = ?1",
        (id.to_owned(), Ms::now(), failed),
    )
    .await?;
    Ok(())
}

/// 방을 열었다 (`chat.seen`): 지금까지 온 답은 읽은 것이 된다. 안 읽은 답이 있었으면 `true`.
pub async fn mark_seen(db: &Store, id: &str) -> AppResult<bool> {
    let id = id.to_owned();
    db.write(move |tx| {
        let unseen: bool = first(
            tx,
            &format!("SELECT {UNSEEN} FROM chat_sessions WHERE id = ?1"),
            [&id],
            |r| r.get(0),
        )?
        .ok_or_else(|| not_found(&id))?;
        exec(
            tx,
            "UPDATE chat_sessions SET seen_at = ?2 WHERE id = ?1",
            params![id, Ms::now()],
        )?;
        Ok(unseen)
    })
    .await
}

/// 안 읽은 답이 있는 대화와 그 답이 끝난 때 (`runs.live` 의 「답 옴」). 지운 대화 · 지운 할 일은 뺀다.
pub fn unseen_answers(c: &Connection) -> AppResult<Vec<(String, DateTime<Utc>)>> {
    all(
        c,
        &format!(
            "SELECT id, answered_at FROM chat_sessions
             WHERE kind = 'app' AND deleted_at IS NULL AND {UNSEEN}
               AND (task_id IS NULL OR EXISTS (SELECT 1 FROM items i WHERE i.id = chat_sessions.task_id AND i.invalid_at IS NULL))"
        ),
        [],
        |r| Ok((r.get(0)?, r.time("answered_at")?)),
    )
}

/// 끝난 답 하나. 오류로 끝났으면 `error` 에 마지막 글이 있다.
pub struct EndedAnswer {
    pub session: String,
    pub at: DateTime<Utc>,
    pub seen: bool,
    pub failed: bool,
    pub error: Option<String>,
}

/// `since` 뒤에 끝난 답과, 그 전에 끝났어도 아직 읽지 않은 답.
pub fn answers_since(c: &Connection, since: DateTime<Utc>) -> AppResult<Vec<EndedAnswer>> {
    all(
        c,
        &format!(
            "SELECT id, answered_at, NOT ({UNSEEN}) AS seen, answer_failed,
                    CASE WHEN answer_failed THEN (
                      SELECT m.text FROM chat_messages m WHERE m.session_id = chat_sessions.id AND m.role <> 'user' AND m.text IS NOT NULL
                      ORDER BY m.seq DESC LIMIT 1) END AS error
             FROM chat_sessions
             WHERE kind = 'app' AND deleted_at IS NULL AND (({UNSEEN}) OR answered_at >= ?1)
               AND (task_id IS NULL OR EXISTS (SELECT 1 FROM items i WHERE i.id = chat_sessions.task_id AND i.invalid_at IS NULL))"
        ),
        [Ms(since)],
        |r| {
            Ok(EndedAnswer {
                session: r.get("id")?,
                at: r.time("answered_at")?,
                seen: r.get("seen")?,
                failed: r.get("answer_failed")?,
                error: r.get("error")?,
            })
        },
    )
}

/// 대화마다 마지막 도구 줄 (작업 현황의 「지금」).
pub fn last_steps(c: &Connection, ids: &[String]) -> AppResult<HashMap<String, String>> {
    let rows: Vec<(String, String)> = all(
        c,
        "SELECT m.session_id, m.text FROM chat_messages m
         JOIN (SELECT session_id, max(seq) AS seq FROM chat_messages
               WHERE role = 'tool' AND session_id IN (SELECT value FROM json_each(?1)) GROUP BY session_id) l
           ON l.session_id = m.session_id AND l.seq = m.seq
         WHERE m.text IS NOT NULL",
        [Json(ids)],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(rows.into_iter().collect())
}

pub async fn set_engine_session(db: &Store, id: &str, engine_session_id: &str) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET claude_session_id = ?2, engine_started = 1 WHERE id = ?1",
        (id.to_owned(), engine_session_id.to_owned()),
    )
    .await?;
    Ok(())
}

pub async fn set_carry_over(db: &Store, id: &str, on: bool) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET carry_over = ?2 WHERE id = ?1",
        (id.to_owned(), on),
    )
    .await?;
    Ok(())
}

/// 다음 메시지 앞에 한 번 붙일 글을 적는다. 다시 적으면 앞의 것을 바꾼다.
pub async fn set_tell_next(db: &Store, id: &str, text: Option<&str>) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET tell_next = ?2 WHERE id = ?1",
        (id.to_owned(), text.map(str::to_owned)),
    )
    .await?;
    Ok(())
}

/// 적어 둔 글을 꺼내고 지운다.
pub(crate) async fn take_tell_next(db: &Store, id: &str) -> AppResult<Option<String>> {
    let id = id.to_owned();
    db.write(move |tx| {
        let text: Option<String> = scalar(
            tx,
            "SELECT (SELECT tell_next FROM chat_sessions WHERE id = ?1)",
            [&id],
        )?;
        if text.is_some() {
            exec(
                tx,
                "UPDATE chat_sessions SET tell_next = NULL WHERE id = ?1",
                [&id],
            )?;
        }
        Ok(text)
    })
    .await
}

pub async fn set_model(db: &Store, id: &str, model: &str) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET model = ?2 WHERE id = ?1",
        (id.to_owned(), model.to_owned()),
    )
    .await?;
    Ok(())
}

/// 엔진을 갈아탄다 (work_handoff): 새 엔진 세션으로 시작하고 앞 대화를 이월한다.
pub async fn switch_engine(db: &Store, id: &str, model: &str) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET model = ?2, claude_session_id = ?3, engine_started = 0, carry_over = 1,
           cli_tokens_input = NULL, cli_tokens_output = NULL, cli_tokens_cache_write = NULL, cli_tokens_cache_read = NULL WHERE id = ?1",
        (id.to_owned(), model.to_owned(), new_uuid()),
    )
    .await?;
    Ok(())
}

pub async fn set_done(db: &Store, id: &str, done: bool) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET done_at = CASE WHEN ?2 THEN ?3 ELSE NULL END WHERE id = ?1",
        (id.to_owned(), done, Ms::now()),
    )
    .await?;
    Ok(())
}

/// `?1` 과 그 아래 맡긴 일 모두 (여러 단계). 맡긴 일이 할 일이 됐으면 그 할 일의 것이라 뺀다.
pub(crate) const TREE: &str = "WITH RECURSIVE tree (id) AS (SELECT ?1 UNION SELECT s.id FROM chat_sessions s JOIN tree t ON s.parent_session_id = t.id WHERE s.task_id IS NULL)";

/// 대화와 그 아래 맡긴 일(여러 단계)에 지움 표시를 하고, 이번에 지운 것을 돌려준다.
/// 답을 못 전한 맡긴 일은 전한 것으로 친다: 되살린 뒤 앱을 켤 때 멈춘 일을 다시 시작하지 않는다.
pub fn soft_delete_in(tx: &Transaction<'_>, root: &str, at: Ms) -> AppResult<Vec<String>> {
    all(
        tx,
        &format!(
            "{TREE} UPDATE chat_sessions SET deleted_at = ?2, turn_started_at = NULL, draft = NULL,
               reported_at = CASE WHEN parent_session_id IS NOT NULL THEN COALESCE(reported_at, ?2) END
             WHERE id IN (SELECT id FROM tree) AND deleted_at IS NULL RETURNING id"
        ),
        params![root, at],
        |r| r.get(0),
    )
}

/// `at` 에 함께 지운 것만 되살린다.
pub fn restore_in(tx: &Transaction<'_>, root: &str, at: Ms) -> AppResult<()> {
    exec(
        tx,
        &format!(
            "{TREE} UPDATE chat_sessions SET deleted_at = NULL WHERE id IN (SELECT id FROM tree) AND deleted_at = ?2"
        ),
        params![root, at],
    )?;
    Ok(())
}

pub async fn soft_delete(db: &Store, id: &str) -> AppResult<Vec<String>> {
    let id = id.to_owned();
    db.write(move |tx| soft_delete_in(tx, &id, Ms::now())).await
}

pub async fn deleted_of(db: &Store, ids: Vec<String>) -> AppResult<Vec<String>> {
    db.read(move |c| {
        all(
            c,
            "SELECT id FROM chat_sessions WHERE deleted_at IS NOT NULL AND id IN (SELECT value FROM json_each(?1))",
            [Json(ids)],
            |r| r.get(0),
        )
    })
    .await
}

/// 자유 대화에서 할 일이 생기면 그 할 일에 귀속시킨다. `from_free` 를 세워 일반 대화 목록에도 남긴다.
pub async fn link_task(db: &Store, id: &str, task_id: &str) -> AppResult<bool> {
    let n = update(
        db,
        "UPDATE chat_sessions SET task_id = ?2, from_free = 1 WHERE id = ?1 AND task_id IS NULL AND kind = 'app'",
        (id.to_owned(), task_id.to_owned()),
    )
    .await?;
    Ok(n > 0)
}

pub async fn set_title_if_empty(db: &Store, id: &str, title: &str) -> AppResult<()> {
    update(
        db,
        "UPDATE chat_sessions SET title = ?2 WHERE id = ?1 AND (title IS NULL OR title = '')",
        (id.to_owned(), title.to_owned()),
    )
    .await?;
    Ok(())
}

/// 아직 이 방에 넣지 않은 병합 요약. task_merges 는 읽기만 한다.
pub async fn unsent_merged_summaries(
    db: &Store,
    s: &Session,
) -> AppResult<Vec<(String, String, String)>> {
    let Some(task) = s.task_id.clone() else {
        return Ok(vec![]);
    };
    let sent = Json(s.merged_sent.clone());
    db.read(move |c| {
        all(
            c,
            "SELECT merged_id, COALESCE(title,''), summary FROM task_merges
             WHERE keep_id = ?1 AND state = 'done' AND summary IS NOT NULL
               AND merged_id NOT IN (SELECT value FROM json_each(?2)) ORDER BY merged_at",
            params![task, sent],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    })
    .await
}

pub async fn mark_merged_sent(db: &Store, id: &str, merged: &[String]) -> AppResult<()> {
    let (id, merged) = (id.to_owned(), merged.to_vec());
    db.write(move |tx| {
        let mut sent: Vec<String> = first(
            tx,
            "SELECT merged_sent FROM chat_sessions WHERE id = ?1",
            [&id],
            |r| r.json("merged_sent"),
        )?
        .ok_or_else(|| not_found(&id))?;
        sent.extend(merged);
        exec(
            tx,
            "UPDATE chat_sessions SET merged_sent = ?2 WHERE id = ?1",
            params![id, Json(sent)],
        )?;
        Ok(())
    })
    .await
}

/// 대화 전체 텍스트 (병합 요약·이월 기록용). 도구 단계는 한 줄 요약만.
pub async fn transcript_text(
    pool: &Store,
    session_id: &str,
    max_chars: usize,
) -> AppResult<String> {
    let rows = messages(pool, session_id, None, 1000).await?;
    Ok(render_transcript(&rows, max_chars))
}

/// 메시지 → 이월 기록. 첫 사용자 메시지(Run 시작 명세)는 늘 남기고,
/// 넘치면 가운데를 버리고 최근 것을 남긴다.
pub fn render_transcript(rows: &[Message], max_chars: usize) -> String {
    let line = |m: &Message| -> String {
        let t = m.text.as_deref().unwrap_or("");
        match m.role.as_str() {
            "user" => format!("[User]\n{t}"),
            "assistant" => format!("[Assistant]\n{t}"),
            "tool" => {
                let err = m
                    .meta
                    .pointer("/tool/isError")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                format!("[Tool] {t}{}", if err { " (error)" } else { "" })
            }
            _ => format!("[{}] {t}", m.role),
        }
    };
    let all: Vec<String> = rows.iter().map(line).collect();
    if all.is_empty() {
        return String::new();
    }
    let first = all[0].clone();
    let mut tail: Vec<String> = Vec::new();
    let mut used = first.chars().count();
    for l in all[1..].iter().rev() {
        let n = l.chars().count() + 2;
        if used + n > max_chars {
            break;
        }
        used += n;
        tail.push(l.clone());
    }
    tail.reverse();
    let skipped = all.len() - 1 - tail.len();
    let mut out = vec![first];
    if skipped > 0 {
        out.push(format!("… ({skipped} earlier messages omitted)"));
    }
    out.extend(tail);
    out.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 같은 자리의 출력은 몇 번을 다시 보아도 한 번만 저장되고, 새로 띄운 CLI 의 출력은 처음부터 저장된다.
    #[tokio::test]
    async fn output_seen_again_is_saved_once() {
        let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
        let s = NewSession {
            kind: "app".into(),
            ..Default::default()
        };
        let id = create(&db, s).await.unwrap().id;
        let at = |launch: &str, pos| At {
            launch: launch.into(),
            pos,
        };
        for _ in 0..3 {
            for (pos, text) in [(16, "a"), (32, "b")] {
                add_message_at(&db, &id, "assistant", text, json!({}), at("L1", pos))
                    .await
                    .unwrap();
            }
            let cost = Cost {
                turn: None,
                total: 0.5,
            };
            finish_turn_at(&db, &id, cost, SPENT, false, Some(at("L1", 48)))
                .await
                .unwrap();
        }
        assert_eq!(saved_pos(&db, &id, "L1").await.unwrap(), 48);
        assert_eq!(saved_pos(&db, &id, "L2").await.unwrap(), -1);
        add_message_at(&db, &id, "assistant", "c", json!({}), at("L2", 16))
            .await
            .unwrap();
        let texts: Vec<_> = messages(&db, &id, None, 10)
            .await
            .unwrap()
            .into_iter()
            .filter_map(|m| m.text)
            .collect();
        assert_eq!(texts, ["a", "b", "c"]);
        let s = get(&db, &id).await.unwrap();
        assert_eq!((s.turns, s.cost_usd), (1, 0.5));
        assert_eq!(s.tokens, SPENT);
    }

    const SPENT: Spent = Spent {
        input: 4,
        output: 174,
        cache_write: 19_321,
        cache_read: 43_165,
    };

    fn plus(a: Spent, b: Spent) -> Spent {
        Spent {
            input: a.input + b.input,
            output: a.output + b.output,
            cache_write: a.cache_write + b.cache_write,
            cache_read: a.cache_read + b.cache_read,
        }
    }

    /// 끝난 턴은 그 턴의 몫을 더하고, 턴 중간에 끝난 CLI 의 것은 기록에 쌓인 누적에서 아직 더하지 않은 만큼만 더한다.
    #[tokio::test]
    async fn tokens_are_counted_once_over_finished_and_cut_turns() {
        let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
        let s = NewSession {
            kind: "app".into(),
            ..Default::default()
        };
        let id = create(&db, s).await.unwrap().id;
        let fresh = get(&db, &id).await.unwrap();
        assert_eq!((fresh.tokens, fresh.context), (Spent::default(), None));
        assert!(!fresh.tokens_settled);
        let turn = || finish_turn_at(&db, &id, Cost::default(), SPENT, false, None);
        let tokens = async || get(&db, &id).await.unwrap().tokens;

        turn().await.unwrap();
        turn().await.unwrap();
        let two = plus(SPENT, SPENT);
        assert_eq!(tokens().await, two);
        let cut = Spent {
            input: 2,
            output: 60,
            cache_write: 500,
            cache_read: 50_000,
        };
        let recorded = |spent| Counted {
            spent,
            context: Some(31_348),
        };
        let three = plus(two, cut);
        assert!(settle_tokens(&db, &id, recorded(three)).await.unwrap());
        assert_eq!(tokens().await, three);
        assert!(!settle_tokens(&db, &id, recorded(three)).await.unwrap());
        assert!(!settle_tokens(&db, &id, recorded(two)).await.unwrap());
        assert_eq!(tokens().await, three);
        turn().await.unwrap();
        assert_eq!(tokens().await, plus(three, SPENT));
        assert!(
            !settle_tokens(&db, &id, recorded(plus(three, SPENT)))
                .await
                .unwrap()
        );

        let s = get(&db, &id).await.unwrap();
        let only_size = Context {
            tokens: 31_348,
            max: None,
            parts: None,
        };
        assert_eq!(s.context, Some(only_size));
        let parts = crate::tokens::ContextParts {
            buffer: 33_000,
            free: 935_612,
            ..Default::default()
        };
        let measured = Context {
            tokens: 31_388,
            max: Some(1_000_000),
            parts: Some(parts),
        };
        set_context(&db, &id, measured.clone()).await.unwrap();
        let later = Counted {
            spent: plus(three, plus(SPENT, cut)),
            context: Some(99),
        };
        assert!(settle_tokens(&db, &id, later).await.unwrap());
        let s = get(&db, &id).await.unwrap();
        assert_eq!(
            (s.tokens, s.context.as_ref()),
            (later.spent, Some(&measured))
        );
        let sizes = context_sizes(&db, vec![id.clone(), "none".into()])
            .await
            .unwrap();
        assert_eq!(sizes.get(&id), Some(&(31_388, 1_000_000)));
        assert_eq!(sizes.len(), 1);
        let shown = s.to_json();
        assert_eq!(shown["tokens"]["cache_read"], later.spent.cache_read);
        assert_eq!(shown["context"]["parts"]["buffer"], 33_000);
        assert!(shown.get("tokens_settled").is_none());

        // 끊은 턴은 CLI 가 알린 몫을 바로 더한다 (Windows). 그 뒤 기록에 같은 만큼 쌓여 있어도 또 더하지 않는다
        add_tokens(&db, &id, cut).await.unwrap();
        let with_cut = plus(later.spent, cut);
        assert_eq!(tokens().await, with_cut);
        assert!(!settle_tokens(&db, &id, recorded(with_cut)).await.unwrap());
        assert_eq!(tokens().await, with_cut);

        // 엔진을 갈아타면 새 세션의 기록은 처음부터 쌓인다: 앞 엔진에서 쓴 것 위에 더한다
        switch_engine(&db, &id, "claude-opus-5-5").await.unwrap();
        assert!(!get(&db, &id).await.unwrap().tokens_settled);
        assert!(settle_tokens(&db, &id, recorded(cut)).await.unwrap());
        assert_eq!(tokens().await, plus(with_cut, cut));
    }

    /// 토큰 칸이 생기기 전의 대화 · 앱이 돌리지 않은 대화는 맞춘 적이 없다: 기록에 쌓인 것을 처음부터 센다.
    #[tokio::test]
    async fn tokens_of_a_conversation_never_counted_start_from_its_record() {
        let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
        let s = NewSession {
            kind: "terminal".into(),
            ..Default::default()
        };
        let id = create(&db, s).await.unwrap().id;
        let recorded = Counted {
            spent: SPENT,
            context: None,
        };
        assert!(settle_tokens(&db, &id, recorded).await.unwrap());
        let s = get(&db, &id).await.unwrap();
        assert_eq!((s.tokens, s.context, s.tokens_settled), (SPENT, None, true));
        let none = create(
            &db,
            NewSession {
                kind: "terminal".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .id;
        assert!(!settle_tokens(&db, &none, Counted::default()).await.unwrap());
        assert!(get(&db, &none).await.unwrap().tokens_settled);
    }

    /// 실제 CLI 로 잰 순서: 이어 띄운 CLI 는 앞 누적에서 세고, 턴 중간에 끝나면 `result` 없이 기록 파일에만 남긴다.
    #[tokio::test]
    async fn cost_is_counted_once_over_every_cli_of_a_conversation() {
        let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
        let s = NewSession {
            kind: "run".into(),
            ..Default::default()
        };
        let id = create(&db, s).await.unwrap().id;
        let cost = |want: f64| {
            let (db, id) = (db.clone(), id.clone());
            async move {
                let got = get(&db, &id).await.unwrap().cost_usd;
                assert!((got - want).abs() < 1e-9, "{got} != {want}");
            }
        };
        let turn = |turn, total| {
            finish_turn_at(
                &db,
                &id,
                Cost { turn, total },
                Spent::default(),
                false,
                None,
            )
        };

        settle_cost(&db, &id, 0.0).await.unwrap();
        turn(Some(1.0), 1.0).await.unwrap();
        settle_cost(&db, &id, 4.0).await.unwrap(); // 다음 턴 중간에 끊겼다
        cost(4.0).await;
        settle_cost(&db, &id, 4.0).await.unwrap(); // 다시 띄운다
        assert_eq!(turn(Some(0.5), 4.5).await.unwrap(), 0.5);
        assert_eq!(turn(None, 5.0).await.unwrap(), 0.5, "턴 몫을 안 싣는 CLI");
        cost(5.0).await;
        settle_cost(&db, &id, 4.0).await.unwrap(); // 갑자기 죽어 누적을 남기지 못했다
        turn(Some(0.25), 4.25).await.unwrap();
        cost(5.25).await;
        turn(Some(0.0), 0.0).await.unwrap(); // 잇지 못한 CLI 의 오류 답
        settle_cost(&db, &id, 4.25).await.unwrap();
        cost(5.25).await;
    }

    /// 이 칸이 생기기 전의 대화는 지난 누적을 다시 더하지 않고 지금부터 센다.
    #[tokio::test]
    async fn cost_of_an_older_conversation_is_counted_from_now() {
        let db = tting_task_manager_testkit::sqlite(tting_task_manager_db::DbFile::App).await;
        let s = NewSession {
            kind: "app".into(),
            ..Default::default()
        };
        let id = create(&db, s).await.unwrap().id;
        settle_cost(&db, &id, 7.0).await.unwrap();
        assert_eq!(get(&db, &id).await.unwrap().cost_usd, 0.0);
        settle_cost(&db, &id, 7.5).await.unwrap();
        assert_eq!(get(&db, &id).await.unwrap().cost_usd, 0.5);
    }

    #[test]
    fn uuid_shape() {
        let u = new_uuid();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"));
        assert_ne!(new_uuid(), new_uuid());
    }

    #[test]
    fn transcript_keeps_first_and_tail() {
        let mk = |seq, role: &str, text: &str| Message {
            session_id: "s".into(),
            seq,
            role: role.into(),
            text: Some(text.into()),
            meta: json!({}),
            at: Utc::now(),
        };
        let mut rows = vec![mk(1, "user", "명세: 목표 X")];
        for i in 2..50 {
            rows.push(mk(i, "tool", &format!("Bash: echo {i}")));
        }
        let t = render_transcript(&rows, 200);
        assert!(t.starts_with("[User]\n명세: 목표 X"));
        assert!(t.contains("omitted"));
        assert!(t.contains("echo 49"));
    }
}
