//! `runs` 표 (runs 크레이트만 쓴다. 지움 표시는 할 일과 한 트랜잭션이라 app 의 `removal` 이 적는다).
//! 지운 Run 은 여기서 없는 것이다: 늦게 온 도구 호출 · 턴 끝이 지운 Run 을 다시 움직이지 못한다.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::{AppError, AppResult, ids::new_id, refs::to_ref};
use tting_task_manager_db::rusqlite::types::Value as SqlValue;
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params, params_from_iter};
use tting_task_manager_db::{Ms, Op, RowExt, Store, all, first, outbox, scalar};

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// 하는 일을 짧게 적은 이름 (`names`). 아직 짓지 않았거나 짓지 못했으면 없다
    #[serde(default)]
    pub name: Option<String>,
    pub model: Option<String>,
    pub role: Option<String>,
    pub kind: Option<String>,
    pub estimate_minutes: Option<i64>,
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
    pub nudges: i64,
    pub resumes: i64,
    pub pending_result: bool,
    pub merged_from: Option<String>,
    pub last_error: Option<String>,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub seen_at: Option<DateTime<Utc>>,
    /// 결과를 낸 뒤 이어서 말했을 때 돌아갈 자리. 화면에는 내지 않는다
    #[serde(skip)]
    pub before_reply: Option<Value>,
    /// 이 Run 이 낸 PR 모두 (낸 순서). `pr_url` 은 그 가운데 마지막이다
    #[serde(default)]
    pub prs: Vec<crate::prs::RunPr>,
}

pub const COLS: &str = "id, task_id, session_id, state, origin, start_after, schedule_id, waiting_for, prev_status, note, name, model, role, kind,
  estimate_minutes, plan, project, branch, worktree, ticket_ref, ticket_url, pr_url, draft_title, draft_body, preview, summary, questions,
  nudges, resumes, pending_result, merged_from, last_error, started_at, updated_at, finished_at, seen_at, before_reply,
  (SELECT json_group_array(json_object('url', url, 'state', state))
     FROM (SELECT url, state FROM run_prs WHERE run_id = runs.id ORDER BY created_at, rowid)) AS prs";

impl Run {
    pub fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            task_id: r.get("task_id")?,
            session_id: r.get("session_id")?,
            state: r.get("state")?,
            origin: r.get("origin")?,
            start_after: r.time_opt("start_after")?,
            schedule_id: r.get("schedule_id")?,
            waiting_for: r.get("waiting_for")?,
            prev_status: r.get("prev_status")?,
            note: r.get("note")?,
            name: r.get("name")?,
            model: r.get("model")?,
            role: r.get("role")?,
            kind: r.get("kind")?,
            estimate_minutes: r.get("estimate_minutes")?,
            plan: r.get("plan")?,
            project: r.get("project")?,
            branch: r.get("branch")?,
            worktree: r.get("worktree")?,
            ticket_ref: r.get("ticket_ref")?,
            ticket_url: r.get("ticket_url")?,
            pr_url: r.get("pr_url")?,
            draft_title: r.get("draft_title")?,
            draft_body: r.get("draft_body")?,
            preview: r.get("preview")?,
            summary: r.get("summary")?,
            questions: r.json("questions")?,
            nudges: r.get("nudges")?,
            resumes: r.get("resumes")?,
            pending_result: r.get("pending_result")?,
            merged_from: r.get("merged_from")?,
            last_error: r.get("last_error")?,
            started_at: r.time("started_at")?,
            updated_at: r.time("updated_at")?,
            finished_at: r.time_opt("finished_at")?,
            seen_at: r.time_opt("seen_at")?,
            before_reply: r.json_opt("before_reply")?,
            prs: r.json("prs")?,
        })
    }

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

fn not_found(id: &str) -> AppError {
    AppError::not_found(format!("run {id}")).keyed("server.error.run_not_found", "run", id)
}

/// 검색 색인에 반영할 변경. Run 행을 바꾸는 쓰기는 모두 이것을 같은 트랜잭션에서 부른다.
pub(crate) fn touched(tx: &Transaction<'_>, id: &str) -> AppResult<()> {
    outbox(tx, "runs", id, Op::Upsert)
}

pub fn insert_in(tx: &Transaction<'_>, n: &NewRun) -> AppResult<Run> {
    // 할 일을 읽은 뒤 지웠을 수 있다
    tasks::get_in(tx, &n.task_id)?;
    let now = Ms::now();
    let run = first(
        tx,
        &format!(
            "INSERT INTO runs (id, task_id, state, origin, start_after, schedule_id, note, model, role, started_at, updated_at, name_due)
             VALUES (?1,?2,'queued',?3,?4,?5,?6,?7,?8,?9,?9,1) RETURNING {COLS}"
        ),
        params![
            new_id(),
            n.task_id,
            n.origin,
            n.start_after.map(Ms),
            n.schedule_id,
            tting_task_manager_scrub::scrub(&n.note),
            n.model.as_deref().filter(|m| !m.is_empty()),
            n.role,
            now
        ],
        Run::from_row,
    )?
    .ok_or_else(|| AppError::internal("insert returned no row"))?;
    touched(tx, &run.id)?;
    Ok(run)
}

pub async fn insert(db: &Store, n: &NewRun) -> AppResult<Run> {
    let n = n.clone();
    db.write(move |tx| insert_in(tx, &n)).await
}

pub fn get_in(c: &Connection, id: &str) -> AppResult<Run> {
    first(
        c,
        &format!("SELECT {COLS} FROM runs WHERE id = ?1 AND deleted_at IS NULL"),
        [id],
        Run::from_row,
    )?
    .ok_or_else(|| not_found(id))
}

pub fn deleted_in(c: &Connection, id: &str) -> AppResult<(Run, Ms)> {
    first(
        c,
        &format!("SELECT {COLS}, deleted_at FROM runs WHERE id = ?1 AND deleted_at IS NOT NULL"),
        [id],
        |r| Ok((Run::from_row(r)?, r.get("deleted_at")?)),
    )?
    .ok_or_else(|| not_found(id))
}

pub async fn get(db: &Store, id: &str) -> AppResult<Run> {
    let id = id.to_owned();
    db.read(move |c| get_in(c, &id)).await
}

pub async fn by_session(db: &Store, session_id: &str) -> AppResult<Option<Run>> {
    let session_id = session_id.to_owned();
    db.read(move |c| {
        first(
            c,
            &format!(
                "SELECT {COLS} FROM runs WHERE session_id = ?1 AND deleted_at IS NULL ORDER BY started_at DESC, rowid DESC LIMIT 1"
            ),
            [&session_id],
            Run::from_row,
        )
    })
    .await
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListFilter {
    pub task: Option<String>,
    /// 상태 하나 또는 `live`.
    pub state: Option<String>,
    pub limit: Option<i64>,
}

pub fn list_in(c: &Connection, f: &ListFilter) -> AppResult<Vec<Run>> {
    let mut sql = format!("SELECT {COLS} FROM runs WHERE deleted_at IS NULL");
    let mut args: Vec<SqlValue> = Vec::new();
    if let Some(t) = f.task.as_deref().filter(|t| !t.is_empty()) {
        sql.push_str(" AND task_id = ?");
        args.push(tting_task_manager_base::refs::parse_ref(t)?.into());
    }
    match f.state.as_deref() {
        None | Some("") | Some("all") => {}
        Some("live") => sql.push_str(" AND state IN ('queued','planning','working','waiting')"),
        Some(s) if crate::rules::STATES.contains(&s) => {
            sql.push_str(" AND state = ?");
            args.push(s.to_string().into());
        }
        Some(s) => return Err(AppError::invalid(format!("unknown status: {s}"))),
    }
    sql.push_str(" ORDER BY started_at DESC, rowid DESC LIMIT ?");
    args.push(f.limit.unwrap_or(50).clamp(1, 500).into());
    all(c, &sql, params_from_iter(args), Run::from_row)
}

pub async fn list(db: &Store, f: &ListFilter) -> AppResult<Vec<Run>> {
    let f = f.clone();
    db.read(move |c| list_in(c, &f)).await
}

/// 같은 할 일에 이 Run 말고 살아 있는 Run 수.
pub async fn other_live(db: &Store, task_id: &str, except: &str) -> AppResult<i64> {
    let (task_id, except) = (task_id.to_owned(), except.to_owned());
    db.read(move |c| {
        scalar(
            c,
            "SELECT count(*) FROM runs WHERE task_id = ?1 AND id <> ?2 AND deleted_at IS NULL AND state IN ('queued','planning','working','waiting')",
            [&task_id, &except],
        )
    })
    .await
}

const STUCK_AFTER: chrono::TimeDelta = chrono::TimeDelta::minutes(30);

/// 30분 넘게 시작하지 못한 queued Run 수 (진단).
pub async fn stuck_queued(db: &Store) -> AppResult<i64> {
    let now = Utc::now();
    let (now, before) = (Ms(now), Ms(now - STUCK_AFTER));
    db.read(move |c| {
        scalar(
            c,
            "SELECT count(*) FROM runs WHERE state = 'queued' AND deleted_at IS NULL AND COALESCE(start_after, ?1) < ?2",
            params![now, before],
        )
    })
    .await
}

/// 시작할 차례인 queued Run.
pub async fn due_queued(db: &Store) -> AppResult<Vec<Run>> {
    let now = Ms::now();
    db.read(move |c| {
        all(
            c,
            &format!(
                "SELECT {COLS} FROM runs WHERE state = 'queued' AND deleted_at IS NULL AND (start_after IS NULL OR start_after <= ?1) ORDER BY started_at LIMIT 20"
            ),
            [now],
            Run::from_row,
        )
    })
    .await
}

/// 서버 재시작 때 이어 갈 Run.
pub async fn interrupted(db: &Store) -> AppResult<Vec<Run>> {
    db.read(|c| {
        all(
            c,
            &format!("SELECT {COLS} FROM runs WHERE state IN ('planning','working') AND deleted_at IS NULL AND session_id IS NOT NULL ORDER BY started_at"),
            [],
            Run::from_row,
        )
    })
    .await
}

/// 대기 중이던 Run 을 새 세션에 묶고 시작한 것으로 적는다. 그새 지우거나 멈췄으면 `None` 이고 세션도 만들지 않는다.
pub async fn begin(
    db: &Store,
    id: &str,
    session: tting_task_manager_chat::NewSession,
    mut place: Value,
) -> AppResult<Option<Run>> {
    let id = id.to_owned();
    db.write(move |tx| {
        let waiting = match get_in(tx, &id) {
            Ok(r) => r.state == "queued",
            Err(AppError::NotFound(_)) => false,
            Err(e) => return Err(e),
        };
        if !waiting {
            return Ok(None);
        }
        let s = tting_task_manager_chat::store::insert(tx, &session)?;
        place["session_id"] = json!(s.id);
        let run = patch_in(tx, &id, &place)?;
        // 할 일도 같은 트랜잭션에서 옮긴다: 그새 이 Run 을 지우면 할 일이 진행 중으로 남는다
        let status = tasks::status_of(&tasks::get_in(tx, &run.task_id)?).to_owned();
        if matches!(status.as_str(), "backlog" | "todo" | "in_review") {
            tting_task_manager_app::finish::move_in(tx, &run.task_id, "in_progress")?;
        }
        tasks::set_meta_in(tx, &run.task_id, "finish_ask", None)?;
        set_state_in(tx, &id, "planning", None).map(Some)
    })
    .await
}

/// 상태 바꾸기 (+ 대기 사유). 끝난 상태면 `finished_at` 을 찍는다.
/// 다시 일하거나 결과를 내면 지난 오류는 지운다: 멈춘 Run 만 멈춘 까닭을 가진다.
pub fn set_state_in(
    tx: &Transaction<'_>,
    id: &str,
    state: &str,
    waiting_for: Option<&str>,
) -> AppResult<Run> {
    let run = first(
        tx,
        &format!(
            "UPDATE runs SET state = ?2, waiting_for = ?3, updated_at = ?4,
               finished_at = CASE WHEN ?2 IN ('done','failed','stopped') THEN ?4 ELSE NULL END,
               last_error = CASE WHEN ?2 IN ('failed','stopped') THEN last_error ELSE NULL END
             WHERE id = ?1 AND deleted_at IS NULL RETURNING {COLS}"
        ),
        params![id, state, waiting_for, Ms::now()],
        Run::from_row,
    )?
    .ok_or_else(|| not_found(id))?;
    touched(tx, id)?;
    Ok(run)
}

pub async fn set_state(
    db: &Store,
    id: &str,
    state: &str,
    waiting_for: Option<&str>,
) -> AppResult<Run> {
    let (id, state, waiting_for) = (
        id.to_owned(),
        state.to_owned(),
        waiting_for.map(str::to_owned),
    );
    db.write(move |tx| set_state_in(tx, &id, &state, waiting_for.as_deref()))
        .await
}

/// 목표를 바꾼다. 이름도 다시 짓게 한다.
pub fn set_note_in(tx: &Transaction<'_>, id: &str, note: &str) -> AppResult<Run> {
    let run = first(
        tx,
        &format!(
            "UPDATE runs SET note = ?2, name_due = 1, updated_at = ?3 WHERE id = ?1 AND deleted_at IS NULL RETURNING {COLS}"
        ),
        params![id, tting_task_manager_scrub::scrub(note), Ms::now()],
        Run::from_row,
    )?
    .ok_or_else(|| not_found(id))?;
    touched(tx, id)?;
    Ok(run)
}

const PATCHABLE: [&str; 24] = [
    "session_id",
    "model",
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
    "before_reply",
];

fn patch_value(k: &str, v: &Value) -> AppResult<SqlValue> {
    Ok(match (k, v) {
        ("questions", v) => SqlValue::Text(v.to_string()),
        (_, Value::Null) => SqlValue::Null,
        ("before_reply", v) => SqlValue::Text(v.to_string()),
        ("estimate_minutes" | "nudges" | "resumes", v) => {
            v.as_i64().map_or(SqlValue::Null, SqlValue::Integer)
        }
        ("pending_result", v) => SqlValue::Integer(v.as_bool().unwrap_or(false).into()),
        ("seen_at" | "start_after", v) => {
            let t = v
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .ok_or_else(|| AppError::internal(format!("runs.{k} must be an RFC 3339 time")))?;
            SqlValue::Integer(tting_task_manager_db::to_ms(t.to_utc()))
        }
        (_, v) => SqlValue::Text(
            v.as_str()
                .map(tting_task_manager_scrub::scrub)
                .unwrap_or_else(|| v.to_string()),
        ),
    })
}

/// 필드 몇 개를 한 번에 고친다 (`patch` 의 키 = 열 이름, 허용 목록만).
pub fn patch_in(tx: &Transaction<'_>, id: &str, patch: &Value) -> AppResult<Run> {
    let obj = patch
        .as_object()
        .ok_or_else(|| AppError::internal("patch must be an object"))?;
    let mut sql = String::from("UPDATE runs SET updated_at = ?");
    let mut args: Vec<SqlValue> = vec![SqlValue::Integer(tting_task_manager_db::to_ms(Utc::now()))];
    for (k, v) in obj {
        if !PATCHABLE.contains(&k.as_str()) {
            return Err(AppError::internal(format!("runs.{k} cannot be changed")));
        }
        sql.push_str(&format!(", {k} = ?"));
        args.push(patch_value(k, v)?);
    }
    sql.push_str(&format!(
        " WHERE id = ? AND deleted_at IS NULL RETURNING {COLS}"
    ));
    args.push(id.to_string().into());
    let run =
        first(tx, &sql, params_from_iter(args), Run::from_row)?.ok_or_else(|| not_found(id))?;
    touched(tx, id)?;
    Ok(run)
}

pub async fn patch(db: &Store, id: &str, patch: &Value) -> AppResult<Run> {
    let (id, patch) = (id.to_owned(), patch.clone());
    db.write(move |tx| patch_in(tx, &id, &patch)).await
}

/// 같은 할 일의 끝난 Run 들의 `pending_result` 를 내린다 (마지막 Run 이 끝났을 때).
pub async fn clear_pending(db: &Store, task_id: &str) -> AppResult<()> {
    let task_id = task_id.to_owned();
    db.write(move |tx| {
        let ids: Vec<String> = all(
            tx,
            "UPDATE runs SET pending_result = 0 WHERE task_id = ?1 AND pending_result AND deleted_at IS NULL RETURNING id",
            [&task_id],
            |r| r.get(0),
        )?;
        ids.iter().try_for_each(|id| touched(tx, id))
    })
    .await
}

/// 제목이 비슷한 지난 회차를 찾을 때 훑는 최근 끝난 Run 수.
const PAST_SCAN: i64 = 500;
/// 3-gram `similarity` 의 흔한 기본 문턱.
const PAST_SIMILARITY: f64 = 0.5;

/// 지난 회차 (같은 schedule 또는 제목 비슷한 끝난 Run). 같은 작업을 되풀이하지 않게 시작 메시지에 넣는다.
pub async fn past(
    db: &Store,
    run: &Run,
    title: &str,
) -> AppResult<Vec<(Option<String>, Option<String>, DateTime<Utc>)>> {
    let (id, schedule, title) = (run.id.clone(), run.schedule_id.clone(), title.to_owned());
    let limit = crate::rules::PAST_LIMIT;
    let rows: Vec<(
        Option<String>,
        Option<String>,
        DateTime<Utc>,
        Option<String>,
    )> = db
        .read(move |c| {
            all(
                c,
                "SELECT r.summary, r.pr_url, COALESCE(r.finished_at, r.updated_at) AS at, i.title
                 FROM runs r JOIN items i ON i.id = r.task_id
                 WHERE r.id <> ?1 AND r.state = 'done' AND r.deleted_at IS NULL AND r.summary IS NOT NULL
                   AND (?2 IS NULL OR r.schedule_id = ?2)
                 ORDER BY r.finished_at DESC NULLS LAST LIMIT ?3",
                params![
                    id,
                    schedule,
                    if schedule.is_some() { limit } else { PAST_SCAN }
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.time("at")?, r.get(3)?)),
            )
        })
        .await?;
    let by_schedule = run.schedule_id.is_some();
    Ok(rows
        .into_iter()
        .filter(|r| {
            by_schedule || similarity(r.3.as_deref().unwrap_or(""), &title) > PAST_SIMILARITY
        })
        .take(limit as usize)
        .map(|(s, pr, at, _)| (s, pr, at))
        .collect())
}

/// 3-gram `similarity`: 낱말마다 앞 공백 둘 · 뒤 공백 하나를 붙인 3글자 조각 집합의 자카드 계수.
fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (trigrams(a), trigrams(b));
    let union = a.union(&b).count();
    if union == 0 {
        return 0.0;
    }
    a.intersection(&b).count() as f64 / union as f64
}

fn trigrams(s: &str) -> std::collections::HashSet<[char; 3]> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .flat_map(|w| {
            let cs: Vec<char> = "  ".chars().chain(w.chars()).chain([' ']).collect();
            cs.windows(3)
                .map(|t| [t[0], t[1], t[2]])
                .collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_matches_reference_values() {
        assert_eq!(similarity("word", "word"), 1.0);
        // 기준 값: similarity('word', 'two words') = 0.363636
        assert!((similarity("word", "two words") - 4.0 / 11.0).abs() < 1e-9);
        assert!(similarity("주간 광고 리포트", "주간 광고 리포트 정리") > PAST_SIMILARITY);
        assert!(similarity("광고 리포트", "배포 점검") < PAST_SIMILARITY);
        assert_eq!(similarity("", ""), 0.0);
    }
}
