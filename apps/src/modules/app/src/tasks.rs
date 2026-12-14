//! `items` 표의 할 일 핵심 연산. 다른 크레이트(runs·outputs·knowledge)는 이 공개 함수로만 할 일을 바꾼다.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_os_base::{AppError, AppResult, ids::new_id, refs::to_ref};
use tting_os_config::DEFAULT_WORKSPACE;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

pub const STATUSES: [&str; 6] = [
    "backlog",
    "todo",
    "in_progress",
    "in_review",
    "done",
    "canceled",
];
pub const PRIORITY_LEVELS: [&str; 5] = ["urgent", "high", "medium", "low", "none"];

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub source: String,
    pub source_id: String,
    pub url: Option<String>,
    pub workspace: String,
    pub project: Option<String>,
    pub status: Option<String>,
    pub priority_level: Option<String>,
    pub priority: Option<String>,
    pub due: Option<NaiveDate>,
    pub tier: Option<String>,
    pub tags: Vec<String>,
    pub meta: Value,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub done_at: Option<DateTime<Utc>>,
}

impl Item {
    pub fn r#ref(&self) -> String {
        to_ref(&self.id)
    }

    /// RPC·MCP 응답용 (`ref` 필드 포함).
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(m) = &mut v {
            m.insert("ref".into(), Value::String(self.r#ref()));
        }
        v
    }

    pub fn is_open(&self) -> bool {
        !self
            .status
            .as_deref()
            .is_some_and(|s| tting_os_vault::okf::CLOSED_STATES.contains(&s))
    }
}

pub const ITEM_COLUMNS: &str = "id, kind, title, body, source, source_id, url, workspace, project, status, priority_level, priority, due, tier, tags, meta, created_at, updated_at, done_at";

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewTask {
    pub title: String,
    pub body: Option<String>,
    /// 기본 `manual`.
    pub source: Option<String>,
    /// 기본 새 ULID.
    pub source_id: Option<String>,
    pub url: Option<String>,
    /// 비우면 `meta.task_id` 가 가리키는 할 일의 workspace, 그것도 없으면 `default`.
    pub workspace: Option<String>,
    pub project: Option<String>,
    /// 기본 `todo`.
    pub status: Option<String>,
    pub priority_level: Option<String>,
    pub priority: Option<String>,
    pub due: Option<NaiveDate>,
    pub tags: Vec<String>,
    pub meta: Option<Value>,
    /// 기본 `task`. 메모는 `note`.
    pub kind: Option<String>,
}

pub fn check_status(s: &str) -> AppResult<()> {
    if STATUSES.contains(&s) {
        Ok(())
    } else {
        Err(AppError::invalid(format!("unknown status: {s}")).keyed(
            "server.error.invalid_status",
            "status",
            s,
        ))
    }
}

fn task_not_found(id: &str) -> AppError {
    AppError::not_found(format!("task {}", to_ref(id))).keyed(
        "server.error.task_not_found",
        "ref",
        to_ref(id),
    )
}

fn empty_title() -> AppError {
    AppError::invalid("title is empty").with_key("server.error.empty_title", Default::default())
}

pub fn check_priority_level(s: &str) -> AppResult<()> {
    if PRIORITY_LEVELS.contains(&s) {
        Ok(())
    } else {
        Err(
            AppError::invalid(format!("unknown priority level: {s}")).keyed(
                "server.error.invalid_priority_level",
                "priority",
                s,
            ),
        )
    }
}

pub fn check_workspace_name(s: &str) -> AppResult<()> {
    let ok = !s.is_empty()
        && s.len() <= 100
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !s.starts_with('.');
    if ok {
        Ok(())
    } else {
        Err(
            AppError::invalid(format!("invalid workspace name: {s}")).keyed(
                "server.error.invalid_workspace",
                "workspace",
                s,
            ),
        )
    }
}

pub async fn get(pool: &PgPool, id: &str) -> AppResult<Item> {
    sqlx::query_as::<_, Item>(&format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| task_not_found(id))
}

pub async fn create(pool: &PgPool, t: NewTask) -> AppResult<Item> {
    let title = t.title.trim();
    if title.is_empty() {
        return Err(empty_title());
    }
    let id = new_id();
    let kind = t.kind.unwrap_or_else(|| "task".into());
    // 할 일만 기본 상태가 있다. 메모·댓글은 상태가 없다.
    let status = match t.status {
        Some(s) => Some(s),
        None if kind == "task" => Some("todo".into()),
        None => None,
    };
    if let Some(s) = &status {
        check_status(s)?;
    }
    if let Some(p) = &t.priority_level {
        check_priority_level(p)?;
    }
    if let Some(w) = &t.workspace {
        check_workspace_name(w)?;
    }
    let body = t.body.map(|b| tting_os_scrub::scrub(&b));
    let mut meta = t.meta.unwrap_or_else(|| serde_json::json!({}));
    // 링크가 든 할 일은 `meta.links` 를 남긴다 (watch 가 보고 자동 감시를 만든다).
    if kind == "task" {
        let found = crate::links::extract(&format!("{title}\n{}", body.as_deref().unwrap_or("")));
        if !found.is_empty()
            && meta.get("links").is_none()
            && let Value::Object(m) = &mut meta
        {
            m.insert("links".into(), serde_json::json!(found));
        }
    }
    sqlx::query_as::<_, Item>(&format!(
        "INSERT INTO items (id, kind, title, body, source, source_id, url, status, priority, due, tags, meta, workspace, project, priority_level, created_at, updated_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,
           COALESCE($13, (SELECT p.workspace FROM items p WHERE p.id = $12->>'task_id'), '{DEFAULT_WORKSPACE}'),
           COALESCE($14, (SELECT p.project FROM items p WHERE p.id = $12->>'task_id')), $15, now(), now())
         RETURNING {ITEM_COLUMNS}"
    ))
    .bind(&id)
    .bind(&kind)
    .bind(title)
    .bind(body)
    .bind(t.source.as_deref().unwrap_or("manual"))
    .bind(t.source_id.unwrap_or_else(|| id.clone()))
    .bind(t.url)
    .bind(status)
    .bind(t.priority)
    .bind(t.due)
    .bind(&t.tags)
    .bind(meta)
    .bind(t.workspace)
    .bind(t.project)
    .bind(t.priority_level)
    .fetch_one(pool)
    .await
    .map_err(db_err)
}

/// 상태 바꾸기. done 이면 `done_at` 을 찍고, 다시 열면 지운다.
pub async fn set_status(pool: &PgPool, id: &str, status: &str) -> AppResult<Item> {
    check_status(status)?;
    sqlx::query_as::<_, Item>(&format!(
        "UPDATE items SET status = $2, updated_at = now(),
           done_at = CASE WHEN $2 IN ('done','canceled') THEN COALESCE(done_at, now()) ELSE NULL END
         WHERE id = $1 RETURNING {ITEM_COLUMNS}"
    ))
    .bind(id)
    .bind(status)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| task_not_found(id))
}

/// `meta` 의 키 하나를 바꾼다. `None` 이면 지운다 (예: `finish_ask`).
/// Watch 가 붙인 댓글 중 아직 안 본 것을 거둬들인다.
pub async fn delete_unseen_watch_comments(pool: &PgPool, task_id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM items WHERE kind = 'comment' AND source = 'watch' AND meta->>'task_id' = $1 AND COALESCE(meta->'watch'->>'seen','false') <> 'true'")
        .bind(task_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn set_meta(pool: &PgPool, id: &str, key: &str, value: Option<Value>) -> AppResult<()> {
    let q = match &value {
        Some(_) => {
            "UPDATE items SET meta = jsonb_set(meta, ARRAY[$2], $3, true), updated_at = now() WHERE id = $1"
        }
        None => "UPDATE items SET meta = meta - $2, updated_at = now() WHERE id = $1",
    };
    let mut query = sqlx::query(q).bind(id).bind(key);
    if let Some(v) = value {
        query = query.bind(v);
    }
    let r = query.execute(pool).await.map_err(db_err)?;
    if r.rows_affected() == 0 {
        return Err(task_not_found(id));
    }
    Ok(())
}

/// `#<id>` 또는 id 로 항목 찾기.
pub async fn resolve(pool: &PgPool, r: &str) -> AppResult<Item> {
    let id = tting_os_base::refs::parse_ref(r)?;
    get(pool, &id).await
}

/// 부분 수정. 빈 문자열 `priority`·`due` 는 지운다.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Patch {
    pub title: Option<String>,
    pub body: Option<String>,
    /// 빈 문자열은 지운다.
    pub priority_level: Option<String>,
    /// 빈 문자열은 workspace 전체의 할 일로.
    pub project: Option<String>,
    pub priority: Option<String>,
    pub due: Option<String>,
    pub tags: Option<Vec<String>>,
}

pub async fn update(pool: &PgPool, id: &str, p: &Patch) -> AppResult<Item> {
    let title = match &p.title {
        Some(t) if t.trim().is_empty() => return Err(empty_title()),
        Some(t) => Some(t.trim().to_string()),
        None => None,
    };
    let body = p.body.as_deref().map(tting_os_scrub::scrub);
    let (set_pri, pri) = match p.priority.as_deref() {
        None => (false, None),
        Some("") => (true, None),
        Some(v) => (true, Some(v.to_string())),
    };
    let (set_lvl, lvl) = match p.priority_level.as_deref() {
        None => (false, None),
        Some("") => (true, None),
        Some(v) => {
            check_priority_level(v)?;
            (true, Some(v.to_string()))
        }
    };
    let (set_proj, proj) = match p.project.as_deref() {
        None => (false, None),
        Some("") => (true, None),
        Some(v) => (true, Some(v.to_string())),
    };
    let (set_due, due) = match p.due.as_deref() {
        None => (false, None),
        Some("") => (true, None),
        Some(v) => (true, Some(tting_os_base::time::parse_day(v)?)),
    };
    let item = sqlx::query_as::<_, Item>(&format!(
        "UPDATE items SET title = COALESCE($2, title), body = COALESCE($3, body),
           priority = CASE WHEN $4 THEN $5 ELSE priority END,
           due = CASE WHEN $6 THEN $7 ELSE due END,
           tags = COALESCE($8, tags),
           priority_level = CASE WHEN $9 THEN $10 ELSE priority_level END,
           project = CASE WHEN $11 THEN $12 ELSE project END,
           updated_at = now()
         WHERE id = $1 RETURNING {ITEM_COLUMNS}"
    ))
    .bind(id)
    .bind(title)
    .bind(body)
    .bind(set_pri)
    .bind(pri)
    .bind(set_due)
    .bind(due)
    .bind(&p.tags)
    .bind(set_lvl)
    .bind(lvl)
    .bind(set_proj)
    .bind(proj)
    .fetch_optional(pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| task_not_found(id))?;
    // 본문이 바뀌면 링크 목록도 다시 본다.
    if item.kind == "task" && (p.body.is_some() || p.title.is_some()) {
        let found = crate::links::extract(&format!(
            "{}\n{}",
            item.title.as_deref().unwrap_or(""),
            item.body.as_deref().unwrap_or("")
        ));
        let cur: Vec<String> = item
            .meta
            .get("links")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        if !found.is_empty() && found != cur {
            set_meta(pool, id, "links", Some(serde_json::json!(found))).await?;
            return get(pool, id).await;
        }
    }
    Ok(item)
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListFilter {
    /// 기본 `task`.
    pub kind: Option<String>,
    /// 비우면 모든 workspace.
    pub workspace: Option<String>,
    pub project: Option<String>,
    /// 상태 하나 또는 `open` (done·canceled 제외).
    pub status: Option<String>,
    pub topic: Option<String>,
    pub q: Option<String>,
    pub limit: Option<i64>,
}

const LIST_DEFAULT: i64 = 500;
const LIST_MAX: i64 = 2000;

/// ILIKE 패턴용 이스케이프.
pub fn like_pattern(q: &str) -> String {
    let e = q
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{e}%")
}

pub async fn list(pool: &PgPool, f: &ListFilter) -> AppResult<Vec<Item>> {
    let mut qb = sqlx::QueryBuilder::<sqlx::Postgres>::new(format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE invalid_at IS NULL AND kind = "
    ));
    qb.push_bind(f.kind.clone().unwrap_or_else(|| "task".into()));
    if let Some(w) = f.workspace.as_deref().filter(|w| !w.is_empty()) {
        qb.push(" AND workspace = ").push_bind(w.to_string());
    }
    if let Some(p) = f.project.as_deref().filter(|p| !p.is_empty()) {
        qb.push(" AND project = ").push_bind(p.to_string());
    }
    match f.status.as_deref() {
        None | Some("") | Some("all") => {}
        Some("open") => {
            qb.push(" AND COALESCE(status,'todo') NOT IN ('done','canceled')");
        }
        Some(s) => {
            check_status(s)?;
            qb.push(" AND status = ").push_bind(s.to_string());
        }
    }
    if let Some(t) = f.topic.as_deref().filter(|t| !t.is_empty()) {
        qb.push(" AND (")
            .push_bind(t.to_string())
            .push(" = ANY(tags) OR meta->>'topic' = ")
            .push_bind(t.to_string())
            .push(")");
    }
    if let Some(q) = f.q.as_deref().filter(|q| !q.trim().is_empty()) {
        let p = like_pattern(q);
        qb.push(" AND (title ILIKE ")
            .push_bind(p.clone())
            .push(" OR body ILIKE ")
            .push_bind(p)
            .push(")");
    }
    qb.push(" ORDER BY updated_at DESC NULLS LAST, seq DESC LIMIT ");
    qb.push_bind(f.limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX));
    qb.build_query_as::<Item>()
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// 원문이 있는 출처인가 (지우면 재수집을 막아야 한다).
pub fn is_external(source: &str) -> bool {
    !matches!(source, "manual" | "agent" | "watch")
}

/// 지우기. 원문이 있으면 `task_tombstones` 를 남긴다. Run·인계가 걸려 있으면 지우지 않고 숨긴다.
pub async fn delete(pool: &PgPool, id: &str) -> AppResult<&'static str> {
    let item = get(pool, id).await?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    if is_external(&item.source) {
        sqlx::query("INSERT INTO task_tombstones (source, source_id, reason) VALUES ($1,$2,'deleted') ON CONFLICT DO NOTHING")
            .bind(&item.source)
            .bind(&item.source_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    let (held,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM runs WHERE task_id = $1)
             OR EXISTS (SELECT 1 FROM slack_handoffs WHERE task_id = $1)
             OR EXISTS (SELECT 1 FROM run_triggers WHERE task_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    let how = if held {
        sqlx::query("UPDATE items SET invalid_at = now(), updated_at = now(), meta = jsonb_set(meta, '{deleted}', 'true') WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        "hidden"
    } else {
        sqlx::query("DELETE FROM items WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        "deleted"
    };
    tx.commit().await.map_err(db_err)?;
    Ok(how)
}

/// 상태 문자열 (없으면 할 일은 todo).
pub fn status_of(item: &Item) -> &str {
    item.status.as_deref().unwrap_or("todo")
}
