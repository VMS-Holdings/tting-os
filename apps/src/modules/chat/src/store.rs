//! `chat_sessions` · `chat_messages` (chat 크레이트만 쓴다).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::chat_models::{Engine, engine_of_model};
use tting_os_base::{AppError, AppResult, ids::new_id, refs::to_ref};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Session {
    pub id: String,
    pub kind: String,
    pub claude_session_id: String,
    pub task_id: Option<String>,
    pub date: NaiveDate,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub project: Option<String>,
    pub model: Option<String>,
    pub transcript_path: Option<String>,
    pub started_at: DateTime<Utc>,
    pub last_at: DateTime<Utc>,
    pub turns: i32,
    pub cost_usd: f64,
    pub done_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub engine_started: bool,
    pub carry_over: bool,
    pub merged_sent: Vec<String>,
}

const SESSION_COLS: &str = "id, kind, claude_session_id, task_id, date, title, cwd, project, model, transcript_path, started_at, last_at, turns, cost_usd::float8 AS cost_usd, done_at, deleted_at, engine_started, carry_over, merged_sent";

impl Session {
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

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Message {
    pub session_id: String,
    pub seq: i32,
    pub role: String,
    pub text: Option<String>,
    pub meta: Value,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct NewSession {
    pub kind: String,
    pub task_id: Option<String>,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub project: Option<String>,
    pub model: Option<String>,
}

/// UUID v4 (claude `--session-id`). ULID 난수 128비트에 버전·변형 비트만 세운다.
fn new_uuid() -> String {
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

pub async fn create(pool: &PgPool, s: NewSession) -> AppResult<Session> {
    if !matches!(s.kind.as_str(), "app" | "run" | "terminal") {
        return Err(AppError::invalid(format!(
            "unknown conversation kind: {}",
            s.kind
        )));
    }
    sqlx::query_as::<_, Session>(&format!(
        "INSERT INTO chat_sessions (id, kind, claude_session_id, task_id, date, title, cwd, project, model, started_at, last_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, now(), now()) RETURNING {SESSION_COLS}"
    ))
    .bind(new_id())
    .bind(&s.kind)
    .bind(new_uuid())
    .bind(&s.task_id)
    .bind(tting_os_base::time::today_kst())
    .bind(&s.title)
    .bind(&s.cwd)
    .bind(&s.project)
    .bind(&s.model)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn get(pool: &PgPool, id: &str) -> AppResult<Session> {
    sqlx::query_as::<_, Session>(&format!(
        "SELECT {SESSION_COLS} FROM chat_sessions WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| {
        AppError::not_found(format!("conversation {id}")).keyed(
            "server.error.chat_not_found",
            "session",
            id,
        )
    })
}

/// 할 일의 Task Chat (kind='app', 1:1).
pub async fn task_chat(pool: &PgPool, task_id: &str) -> AppResult<Option<Session>> {
    sqlx::query_as::<_, Session>(&format!(
        "SELECT {SESSION_COLS} FROM chat_sessions WHERE kind = 'app' AND task_id = $1 AND deleted_at IS NULL ORDER BY started_at LIMIT 1"
    ))
    .bind(task_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RoomFilter {
    pub date: Option<NaiveDate>,
    pub task: Option<String>,
    /// 기본 `app`. `all` 이면 종류 무관.
    pub kind: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list(pool: &PgPool, f: &RoomFilter) -> AppResult<Vec<Session>> {
    let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new(format!(
        "SELECT {SESSION_COLS} FROM chat_sessions WHERE deleted_at IS NULL"
    ));
    match f.kind.as_deref() {
        Some("all") => {}
        Some(k) => {
            qb.push(" AND kind = ").push_bind(k.to_string());
        }
        None => {
            qb.push(" AND kind = 'app'");
        }
    }
    if let Some(d) = f.date {
        qb.push(" AND date = ").push_bind(d);
    }
    if let Some(t) = &f.task {
        qb.push(" AND task_id = ")
            .push_bind(tting_os_base::refs::parse_ref(t)?);
    }
    qb.push(" ORDER BY last_at DESC LIMIT ")
        .push_bind(f.limit.unwrap_or(100).clamp(1, 500));
    qb.build_query_as::<Session>()
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// 메시지 하나 저장. 세션별 advisory 잠금으로 `seq` 경합을 막는다.
pub async fn add_message(
    pool: &PgPool,
    session_id: &str,
    role: &str,
    text: Option<&str>,
    meta: Value,
) -> AppResult<i32> {
    let mut tx = pool.begin().await.map_err(db_err)?;
    tting_os_db::advisory_xact_lock(&mut tx, &format!("chat_msg:{session_id}")).await?;
    let (seq,): (i32,) =
        sqlx::query_as("SELECT COALESCE(max(seq), 0) + 1 FROM chat_messages WHERE session_id = $1")
            .bind(session_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;
    sqlx::query("INSERT INTO chat_messages (session_id, seq, role, text, meta, at) VALUES ($1,$2,$3,$4,$5, now())")
        .bind(session_id)
        .bind(seq)
        .bind(role)
        .bind(text.map(tting_os_scrub::scrub))
        .bind(meta)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    sqlx::query("UPDATE chat_sessions SET last_at = now() WHERE id = $1")
        .bind(session_id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(seq)
}

/// 도구 단계의 결과 표시 (`meta.tool.isError` · `background`).
pub async fn mark_tool_result(
    pool: &PgPool,
    session_id: &str,
    tool_id: &str,
    is_error: bool,
    background: Option<bool>,
) -> AppResult<()> {
    let mut patch = json!({"done": true, "isError": is_error});
    if let Some(b) = background {
        patch["background"] = json!(b);
    }
    sqlx::query(
        "UPDATE chat_messages SET meta = jsonb_set(meta, '{tool}', (meta->'tool') || $3::jsonb)
         WHERE session_id = $1 AND role = 'tool' AND meta->'tool'->>'id' = $2",
    )
    .bind(session_id)
    .bind(tool_id)
    .bind(patch)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn messages(
    pool: &PgPool,
    session_id: &str,
    before_seq: Option<i32>,
    limit: i64,
) -> AppResult<Vec<Message>> {
    let mut rows = sqlx::query_as::<_, Message>(
        "SELECT session_id, seq, role, text, meta, at FROM chat_messages
         WHERE session_id = $1 AND ($2::int IS NULL OR seq < $2) ORDER BY seq DESC LIMIT $3",
    )
    .bind(session_id)
    .bind(before_seq)
    .bind(limit.clamp(1, 1000))
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    rows.reverse();
    Ok(rows)
}

/// 턴 하나가 끝났다 (`turns + 1`, 비용 누적).
pub async fn finish_turn(pool: &PgPool, id: &str, cost_delta: f64) -> AppResult<()> {
    sqlx::query(
        "UPDATE chat_sessions SET turns = turns + 1, cost_usd = cost_usd + ($2::float8)::numeric, last_at = now(), engine_started = true WHERE id = $1",
    )
    .bind(id)
    .bind(cost_delta.max(0.0))
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn set_engine_session(pool: &PgPool, id: &str, engine_session_id: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE chat_sessions SET claude_session_id = $2, engine_started = true WHERE id = $1",
    )
    .bind(id)
    .bind(engine_session_id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn set_carry_over(pool: &PgPool, id: &str, on: bool) -> AppResult<()> {
    sqlx::query("UPDATE chat_sessions SET carry_over = $2 WHERE id = $1")
        .bind(id)
        .bind(on)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_model(pool: &PgPool, id: &str, model: &str) -> AppResult<()> {
    sqlx::query("UPDATE chat_sessions SET model = $2 WHERE id = $1")
        .bind(id)
        .bind(model)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 엔진을 갈아탄다 (work_handoff): 새 엔진 세션으로 시작하고 앞 대화를 이월한다.
pub async fn switch_engine(pool: &PgPool, id: &str, model: &str) -> AppResult<()> {
    sqlx::query("UPDATE chat_sessions SET model = $2, claude_session_id = $3, engine_started = false, carry_over = true WHERE id = $1")
        .bind(id)
        .bind(model)
        .bind(new_uuid())
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_done(pool: &PgPool, id: &str, done: bool) -> AppResult<()> {
    sqlx::query(
        "UPDATE chat_sessions SET done_at = CASE WHEN $2 THEN now() ELSE NULL END WHERE id = $1",
    )
    .bind(id)
    .bind(done)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

pub async fn soft_delete(pool: &PgPool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE chat_sessions SET deleted_at = now() WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 자유 대화에서 할 일이 생기면 그 할 일에 귀속시킨다.
pub async fn link_task(pool: &PgPool, id: &str, task_id: &str) -> AppResult<bool> {
    let r = sqlx::query(
        "UPDATE chat_sessions SET task_id = $2 WHERE id = $1 AND task_id IS NULL AND kind = 'app'",
    )
    .bind(id)
    .bind(task_id)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(r.rows_affected() > 0)
}

pub async fn set_title_if_empty(pool: &PgPool, id: &str, title: &str) -> AppResult<()> {
    sqlx::query(
        "UPDATE chat_sessions SET title = $2 WHERE id = $1 AND (title IS NULL OR title = '')",
    )
    .bind(id)
    .bind(title)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 아직 이 방에 넣지 않은 병합 요약. task_merges 는 읽기만 한다.
pub async fn unsent_merged_summaries(
    pool: &PgPool,
    s: &Session,
) -> AppResult<Vec<(String, String, String)>> {
    let Some(task) = &s.task_id else {
        return Ok(vec![]);
    };
    sqlx::query_as::<_, (String, String, String)>(
        "SELECT merged_id, COALESCE(title,''), summary FROM task_merges
         WHERE keep_id = $1 AND state = 'done' AND summary IS NOT NULL AND NOT (merged_id = ANY($2)) ORDER BY merged_at",
    )
    .bind(task)
    .bind(&s.merged_sent)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

pub async fn mark_merged_sent(pool: &PgPool, id: &str, merged: &[String]) -> AppResult<()> {
    sqlx::query("UPDATE chat_sessions SET merged_sent = merged_sent || $2 WHERE id = $1")
        .bind(id)
        .bind(merged)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 대화 전체 텍스트 (병합 요약·이월 기록용). 도구 단계는 한 줄 요약만.
pub async fn transcript_text(
    pool: &PgPool,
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
