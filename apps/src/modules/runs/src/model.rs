//! `runs` 표 (runs 크레이트만 쓴다).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult, ids::new_id, refs::to_ref};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Run {
    pub id: String,
    pub task_id: String,
    pub session_id: Option<String>,
    pub state: String,
    pub origin: String,
    pub start_after: Option<DateTime<Utc>>,
    pub schedule_id: Option<String>,
    pub waiting_for: Option<String>,
    pub prev_status: Option<String>,
    pub note: Option<String>,
    pub model: Option<String>,
    pub role: Option<String>,
    pub kind: Option<String>,
    pub estimate_minutes: Option<i32>,
    pub plan: Option<String>,
    pub project: Option<String>,
    pub branch: Option<String>,
    pub worktree: Option<String>,
    pub ticket_ref: Option<String>,
    pub ticket_url: Option<String>,
    pub pr_url: Option<String>,
    pub draft_title: Option<String>,
    pub draft_body: Option<String>,
    pub preview: Option<String>,
    pub summary: Option<String>,
    pub questions: Value,
    pub nudges: i32,
    pub resumes: i32,
    pub pending_result: bool,
    pub merged_from: Option<String>,
    pub last_error: Option<String>,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub seen_at: Option<DateTime<Utc>>,
}

pub const COLS: &str = "id, task_id, session_id, state, origin, start_after, schedule_id, waiting_for, prev_status, note, model, role, kind,
  estimate_minutes, plan, project, branch, worktree, ticket_ref, ticket_url, pr_url, draft_title, draft_body, preview, summary, questions,
  nudges, resumes, pending_result, merged_from, last_error, started_at, updated_at, finished_at, seen_at";

impl Run {
    pub fn is_live(&self) -> bool {
        crate::rules::LIVE.contains(&self.state.as_str())
    }
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        v["task_ref"] = json!(to_ref(&self.task_id));
        v
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewRun {
    pub task_id: String,
    pub note: String,
    pub role: Option<String>,
    pub model: Option<String>,
    pub origin: String,
    pub schedule_id: Option<String>,
    pub start_after: Option<DateTime<Utc>>,
}

pub async fn insert(pool: &PgPool, n: &NewRun) -> AppResult<Run> {
    sqlx::query_as::<_, Run>(&format!(
        "INSERT INTO runs (id, task_id, state, origin, start_after, schedule_id, note, model, role, started_at, updated_at)
         VALUES ($1,$2,'queued',$3,$4,$5,$6,$7,$8, now(), now()) RETURNING {COLS}"
    ))
    .bind(new_id())
    .bind(&n.task_id)
    .bind(&n.origin)
    .bind(n.start_after)
    .bind(&n.schedule_id)
    .bind(tting_os_scrub::scrub(&n.note))
    .bind(n.model.as_deref().filter(|m| !m.is_empty()))
    .bind(&n.role)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

pub async fn get(pool: &PgPool, id: &str) -> AppResult<Run> {
    sqlx::query_as::<_, Run>(&format!("SELECT {COLS} FROM runs WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| {
            AppError::not_found(format!("run {id}")).keyed("server.error.run_not_found", "run", id)
        })
}

pub async fn by_session(pool: &PgPool, session_id: &str) -> AppResult<Option<Run>> {
    sqlx::query_as::<_, Run>(&format!(
        "SELECT {COLS} FROM runs WHERE session_id = $1 ORDER BY started_at DESC LIMIT 1"
    ))
    .bind(session_id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListFilter {
    pub task: Option<String>,
    /// 상태 하나 또는 `live`.
    pub state: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list(pool: &PgPool, f: &ListFilter) -> AppResult<Vec<Run>> {
    let mut qb =
        sqlx::QueryBuilder::<sqlx::Postgres>::new(format!("SELECT {COLS} FROM runs WHERE true"));
    if let Some(t) = f.task.as_deref().filter(|t| !t.is_empty()) {
        qb.push(" AND task_id = ")
            .push_bind(tting_os_base::refs::parse_ref(t)?);
    }
    match f.state.as_deref() {
        None | Some("") | Some("all") => {}
        Some("live") => {
            qb.push(" AND state IN ('queued','planning','working','waiting')");
        }
        Some(s) if crate::rules::STATES.contains(&s) => {
            qb.push(" AND state = ").push_bind(s.to_string());
        }
        Some(s) => return Err(AppError::invalid(format!("unknown status: {s}"))),
    }
    qb.push(" ORDER BY started_at DESC LIMIT ")
        .push_bind(f.limit.unwrap_or(50).clamp(1, 500));
    qb.build_query_as::<Run>()
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// 같은 할 일에 이 Run 말고 살아 있는 Run 수.
pub async fn other_live(pool: &PgPool, task_id: &str, except: &str) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM runs WHERE task_id = $1 AND id <> $2 AND state IN ('queued','planning','working','waiting')",
    )
    .bind(task_id)
    .bind(except)
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(n)
}

/// 30분 넘게 시작하지 못한 queued Run 수 (진단).
pub async fn stuck_queued(pool: &PgPool) -> AppResult<i64> {
    sqlx::query_scalar(
        "SELECT count(*)::bigint FROM runs WHERE state = 'queued' AND COALESCE(start_after, now()) < now() - interval '30 minutes'",
    )
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

/// 시작할 차례인 queued Run.
pub async fn due_queued(pool: &PgPool) -> AppResult<Vec<Run>> {
    sqlx::query_as::<_, Run>(&format!(
        "SELECT {COLS} FROM runs WHERE state = 'queued' AND (start_after IS NULL OR start_after <= now()) ORDER BY started_at LIMIT 20"
    ))
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 서버 재시작 때 이어 갈 Run.
pub async fn interrupted(pool: &PgPool) -> AppResult<Vec<Run>> {
    sqlx::query_as::<_, Run>(&format!("SELECT {COLS} FROM runs WHERE state IN ('planning','working') AND session_id IS NOT NULL ORDER BY started_at"))
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// 상태 바꾸기 (+ 대기 사유). 끝난 상태면 `finished_at` 을 찍는다.
pub async fn set_state(
    pool: &PgPool,
    id: &str,
    state: &str,
    waiting_for: Option<&str>,
) -> AppResult<Run> {
    sqlx::query_as::<_, Run>(&format!(
        "UPDATE runs SET state = $2, waiting_for = $3, updated_at = now(),
           finished_at = CASE WHEN $2 IN ('done','failed','stopped') THEN now() ELSE NULL END
         WHERE id = $1 RETURNING {COLS}"
    ))
    .bind(id)
    .bind(state)
    .bind(waiting_for)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| {
        AppError::not_found(format!("run {id}")).keyed("server.error.run_not_found", "run", id)
    })
}

/// 필드 몇 개를 한 번에 고친다 (`patch` 의 키 = 열 이름, 허용 목록만).
pub async fn patch(pool: &PgPool, id: &str, patch: &Value) -> AppResult<Run> {
    const ALLOWED: [&str; 22] = [
        "session_id",
        "kind",
        "estimate_minutes",
        "plan",
        "project",
        "branch",
        "worktree",
        "ticket_ref",
        "ticket_url",
        "pr_url",
        "draft_title",
        "draft_body",
        "preview",
        "summary",
        "questions",
        "nudges",
        "resumes",
        "pending_result",
        "last_error",
        "prev_status",
        "seen_at",
        "start_after",
    ];
    let obj = patch
        .as_object()
        .ok_or_else(|| AppError::internal("patch must be an object"))?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new("UPDATE runs SET updated_at = now()");
    for (k, v) in obj {
        if !ALLOWED.contains(&k.as_str()) {
            return Err(AppError::internal(format!("runs.{k} cannot be changed")));
        }
        qb.push(format!(", {k} = "));
        match (k.as_str(), v) {
            ("questions", v) => qb.push_bind(v.clone()),
            ("estimate_minutes" | "nudges" | "resumes", v) => {
                qb.push_bind(v.as_i64().map(|n| n as i32))
            }
            ("pending_result", v) => qb.push_bind(v.as_bool().unwrap_or(false)),
            ("seen_at" | "start_after", Value::Null) => qb.push("NULL"),
            ("seen_at" | "start_after", v) => qb
                .push_bind(v.as_str().map(String::from))
                .push("::timestamptz"),
            (_, Value::Null) => qb.push_bind(None::<String>),
            (_, v) => qb.push_bind(
                v.as_str()
                    .map(tting_os_scrub::scrub)
                    .unwrap_or_else(|| v.to_string()),
            ),
        };
    }
    qb.push(" WHERE id = ").push_bind(id.to_string());
    qb.push(format!(" RETURNING {COLS}"));
    qb.build_query_as::<Run>()
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| {
            AppError::not_found(format!("run {id}")).keyed("server.error.run_not_found", "run", id)
        })
}

/// 같은 할 일의 끝난 Run 들의 `pending_result` 를 내린다 (마지막 Run 이 끝났을 때).
pub async fn clear_pending(pool: &PgPool, task_id: &str) -> AppResult<()> {
    sqlx::query("UPDATE runs SET pending_result = false WHERE task_id = $1 AND pending_result")
        .bind(task_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 지난 회차 (같은 schedule 또는 제목 비슷한 끝난 Run). 같은 작업을 되풀이하지 않게 시작 메시지에 넣는다.
pub async fn past(
    pool: &PgPool,
    run: &Run,
    title: &str,
) -> AppResult<Vec<(Option<String>, Option<String>, DateTime<Utc>)>> {
    sqlx::query_as(
        "SELECT r.summary, r.pr_url, COALESCE(r.finished_at, r.updated_at) FROM runs r JOIN items i ON i.id = r.task_id
         WHERE r.id <> $1 AND r.state = 'done' AND r.summary IS NOT NULL
           AND (($2::text IS NOT NULL AND r.schedule_id = $2) OR ($2::text IS NULL AND similarity(COALESCE(i.title,''), $3) > 0.5))
         ORDER BY r.finished_at DESC NULLS LAST LIMIT $4",
    )
    .bind(&run.id)
    .bind(&run.schedule_id)
    .bind(title)
    .bind(crate::rules::PAST_LIMIT)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}
