//! `items` 표의 할 일 핵심 연산. 다른 크레이트(runs·outputs·knowledge)는 이 공개 함수로만 할 일을 바꾼다.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult, ids::new_id, refs::to_ref};
use tting_task_manager_config::DEFAULT_WORKSPACE;
use tting_task_manager_db::rusqlite::types::Value as SqlValue;
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params, params_from_iter};
use tting_task_manager_db::{
    Json, Ms, Op, RowExt, Store, all, exec, first, like_pattern, outbox, scalar,
};

pub const STATUSES: [&str; 6] = [
    "backlog",
    "todo",
    "in_progress",
    "in_review",
    "done",
    "canceled",
];
pub const PRIORITY_LEVELS: [&str; 5] = ["urgent", "high", "medium", "low", "none"];

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            kind: r.get("kind")?,
            title: r.get("title")?,
            body: r.get("body")?,
            source: r.get("source")?,
            source_id: r.get("source_id")?,
            url: r.get("url")?,
            workspace: r.get("workspace")?,
            project: r.get("project")?,
            status: r.get("status")?,
            priority_level: r.get("priority_level")?,
            priority: r.get("priority")?,
            due: r.get("due")?,
            tier: r.get("tier")?,
            tags: r.json("tags")?,
            meta: r.json("meta")?,
            created_at: r.time_opt("created_at")?,
            updated_at: r.time_opt("updated_at")?,
            done_at: r.time_opt("done_at")?,
        })
    }

    pub fn r#ref(&self) -> String {
        to_ref(&self.id)
    }

    /// RPC·MCP 응답용 (`ref` 필드 포함).
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(m) = &mut v {
            m.insert("ref".into(), Value::String(self.r#ref()));
        }
        crate::tidy::shown(&mut v["meta"]);
        v
    }

    pub fn is_open(&self) -> bool {
        !self
            .status
            .as_deref()
            .is_some_and(|s| tting_task_manager_vault::okf::CLOSED_STATES.contains(&s))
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
    /// 원본에서 만든 시각. 비우면 지금이고, 지금보다 뒤일 수 없다.
    pub created_at: Option<DateTime<Utc>>,
    /// 사용자가 적은 글이면 뒤에서 제목과 본문을 정리한다 (할 일만).
    pub tidy: Option<crate::tidy::Ask>,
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

/// workspace 이름은 설정의 이름 규칙(`config::valid_name`)을 따른다. 한글과 빈칸도 된다.
pub fn check_workspace_name(s: &str) -> AppResult<()> {
    if tting_task_manager_config::valid_name(s) {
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

pub fn get_in(c: &Connection, id: &str) -> AppResult<Item> {
    first(
        c,
        &format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1 AND invalid_at IS NULL"),
        [id],
        Item::from_row,
    )?
    .ok_or_else(|| task_not_found(id))
}

pub async fn get(db: &Store, id: &str) -> AppResult<Item> {
    let id = id.to_owned();
    db.read(move |c| get_in(c, &id)).await
}

/// 검색 색인에 반영할 변경. 할 일을 바꾸는 쓰기는 모두 이것을 같은 트랜잭션에서 부른다.
pub fn touched(tx: &Transaction<'_>, id: &str) -> AppResult<()> {
    outbox(tx, "items", id, Op::Upsert)
}

pub fn removed(tx: &Transaction<'_>, id: &str) -> AppResult<()> {
    outbox(tx, "items", id, Op::Delete)
}

pub fn insert(tx: &Transaction<'_>, t: NewTask) -> AppResult<Item> {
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
    let body = t.body.map(|b| tting_task_manager_scrub::scrub(&b));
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
        if let (Some(ask), Value::Object(m)) = (t.tidy, &mut meta) {
            let mark = crate::tidy::mark(ask, title, body.as_deref());
            m.insert(crate::tidy::KEY.into(), serde_json::json!(mark));
        }
    }
    let now = Utc::now();
    let item = first(
        tx,
        &format!(
            "INSERT INTO items (id, kind, title, body, source, source_id, url, status, priority, due, tags, meta, workspace, project, priority_level, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,
               COALESCE(?13, (SELECT p.workspace FROM items p WHERE p.id = ?12 ->> 'task_id'), '{DEFAULT_WORKSPACE}'),
               COALESCE(?14, (SELECT p.project FROM items p WHERE p.id = ?12 ->> 'task_id')), ?15, ?16, ?17)
             RETURNING {ITEM_COLUMNS}"
        ),
        params![
            id,
            kind,
            title,
            body,
            t.source.as_deref().unwrap_or("manual"),
            t.source_id.unwrap_or_else(|| id.clone()),
            t.url,
            status,
            t.priority,
            t.due,
            Json(&t.tags),
            Json(&meta),
            t.workspace,
            t.project,
            t.priority_level,
            Ms(t.created_at.map_or(now, |at| at.min(now))),
            Ms(now),
        ],
        Item::from_row,
    )?
    .ok_or_else(|| AppError::internal("insert returned no row"))?;
    touched(tx, &item.id)?;
    Ok(item)
}

pub async fn create(db: &Store, t: NewTask) -> AppResult<Item> {
    db.write(move |tx| insert(tx, t)).await
}

/// 상태 바꾸기. done 이면 `done_at` 을 찍고, 다시 열면 지운다.
pub fn set_status_in(tx: &Transaction<'_>, id: &str, status: &str) -> AppResult<Item> {
    check_status(status)?;
    let item = first(
        tx,
        &format!(
            "UPDATE items SET status = ?2, updated_at = ?3,
               done_at = CASE WHEN ?2 IN ('done','canceled') THEN COALESCE(done_at, ?3) ELSE NULL END
             WHERE id = ?1 RETURNING {ITEM_COLUMNS}"
        ),
        params![id, status, Ms::now()],
        Item::from_row,
    )?
    .ok_or_else(|| task_not_found(id))?;
    touched(tx, id)?;
    Ok(item)
}

pub async fn set_status(db: &Store, id: &str, status: &str) -> AppResult<Item> {
    let (id, status) = (id.to_owned(), status.to_owned());
    db.write(move |tx| set_status_in(tx, &id, &status)).await
}

/// Watch 가 붙인 댓글 중 아직 안 본 것을 거둬들인다.
pub async fn delete_unseen_watch_comments(db: &Store, task_id: &str) -> AppResult<()> {
    let task_id = task_id.to_owned();
    db.write(move |tx| {
        let gone: Vec<String> = all(
            tx,
            "DELETE FROM items WHERE kind = 'comment' AND source = 'watch' AND meta ->> 'task_id' = ?1
               AND COALESCE(meta -> '$.watch.seen', 'false') <> 'true' RETURNING id",
            [&task_id],
            |r| r.get(0),
        )?;
        gone.iter().try_for_each(|id| removed(tx, id))
    })
    .await
}

/// `meta` 의 키 하나를 바꾼다. `None` 이면 지운다 (예: `finish_ask`).
pub fn set_meta_in(
    tx: &Transaction<'_>,
    id: &str,
    key: &str,
    value: Option<&Value>,
) -> AppResult<()> {
    let n = match value {
        Some(v) => exec(
            tx,
            "UPDATE items SET meta = json_set(meta, '$.\"' || ?2 || '\"', json(?3)), updated_at = ?4 WHERE id = ?1",
            params![id, key, Json(v), Ms::now()],
        )?,
        None => exec(
            tx,
            "UPDATE items SET meta = json_remove(meta, '$.\"' || ?2 || '\"'), updated_at = ?3 WHERE id = ?1",
            params![id, key, Ms::now()],
        )?,
    };
    if n == 0 {
        return Err(task_not_found(id));
    }
    touched(tx, id)
}

pub async fn set_meta(db: &Store, id: &str, key: &str, value: Option<Value>) -> AppResult<()> {
    let (id, key) = (id.to_owned(), key.to_owned());
    db.write(move |tx| set_meta_in(tx, &id, &key, value.as_ref()))
        .await
}

/// `#<id>` 또는 id 로 항목 찾기.
pub async fn resolve(db: &Store, r: &str) -> AppResult<Item> {
    let id = tting_task_manager_base::refs::parse_ref(r)?;
    get(db, &id).await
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
    /// People 의 handle. 빈 문자열은 지운다 (담당이 비면 내 것으로 본다).
    pub assignee: Option<String>,
}

impl Patch {
    /// 바꾸라고 준 필드 이름 (활동 기록용).
    pub fn fields(&self) -> Vec<&'static str> {
        [
            ("title", self.title.is_some()),
            ("body", self.body.is_some()),
            ("priority_level", self.priority_level.is_some()),
            ("project", self.project.is_some()),
            ("priority", self.priority.is_some()),
            ("due", self.due.is_some()),
            ("tags", self.tags.is_some()),
            ("assignee", self.assignee.is_some()),
        ]
        .into_iter()
        .filter_map(|(k, on)| on.then_some(k))
        .collect()
    }
}

pub async fn update(db: &Store, id: &str, p: &Patch) -> AppResult<Item> {
    let title = match &p.title {
        Some(t) if t.trim().is_empty() => return Err(empty_title()),
        Some(t) => Some(t.trim().to_string()),
        None => None,
    };
    let body = p.body.as_deref().map(tting_task_manager_scrub::scrub);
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
        Some(v) => (true, Some(tting_task_manager_base::time::parse_day(v)?)),
    };
    let (set_who, who) = match p.assignee.as_deref() {
        None => (false, None),
        Some("") => (true, None),
        Some(v) => (true, Some(v.to_string())),
    };
    let text_changed = p.body.is_some() || p.title.is_some();
    let tags = p.tags.clone().map(Json);
    let id = id.to_owned();
    db.write(move |tx| {
        let item = first(
            tx,
            &format!(
                "UPDATE items SET title = COALESCE(?2, title), body = COALESCE(?3, body),
                   priority = CASE WHEN ?4 THEN ?5 ELSE priority END,
                   due = CASE WHEN ?6 THEN ?7 ELSE due END,
                   tags = COALESCE(?8, tags),
                   priority_level = CASE WHEN ?9 THEN ?10 ELSE priority_level END,
                   project = CASE WHEN ?11 THEN ?12 ELSE project END,
                   meta = CASE WHEN NOT ?14 THEN meta
                               WHEN ?15 IS NULL THEN json_remove(meta, '$.assignee')
                               ELSE json_set(meta, '$.assignee', ?15) END,
                   updated_at = ?13
                 WHERE id = ?1 RETURNING {ITEM_COLUMNS}"
            ),
            params![
                id,
                title,
                body,
                set_pri,
                pri,
                set_due,
                due,
                tags,
                set_lvl,
                lvl,
                set_proj,
                proj,
                Ms::now(),
                set_who,
                who
            ],
            Item::from_row,
        )?
        .ok_or_else(|| task_not_found(&id))?;
        touched(tx, &id)?;
        if crate::tidy::taken_over(&item) {
            set_meta_in(tx, &id, crate::tidy::KEY, None)?;
            return relink(tx, get_in(tx, &id)?, text_changed);
        }
        relink(tx, item, text_changed)
    })
    .await
}

fn relink(tx: &Transaction<'_>, item: Item, text_changed: bool) -> AppResult<Item> {
    if item.kind != "task" || !text_changed {
        return Ok(item);
    }
    let found = crate::links::extract(&format!(
        "{}\n{}",
        item.title.as_deref().unwrap_or(""),
        item.body.as_deref().unwrap_or("")
    ));
    let found = crate::tidy::watched(&item, found);
    let cur: Vec<String> = item
        .meta
        .get("links")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if found.is_empty() || found == cur {
        return Ok(item);
    }
    set_meta_in(tx, &item.id, "links", Some(&serde_json::json!(found)))?;
    get_in(tx, &item.id)
}

/// 원본에서 바뀐 칸 (Task MCP). 바깥 `None` 은 그대로 둔다.
#[derive(Debug, Clone, Default)]
pub struct Follow {
    pub title: Option<String>,
    pub body: Option<Option<String>>,
    pub due: Option<Option<NaiveDate>>,
    pub priority_level: Option<Option<String>>,
}

impl Follow {
    pub fn fields(&self) -> Vec<&'static str> {
        [
            ("title", self.title.is_some()),
            ("body", self.body.is_some()),
            ("due", self.due.is_some()),
            ("priority_level", self.priority_level.is_some()),
        ]
        .into_iter()
        .filter_map(|(k, on)| on.then_some(k))
        .collect()
    }
}

pub fn follow_in(tx: &Transaction<'_>, id: &str, f: &Follow) -> AppResult<()> {
    exec(
        tx,
        "UPDATE items SET title = COALESCE(?2, title),
           body = CASE WHEN ?3 THEN ?4 ELSE body END,
           due = CASE WHEN ?5 THEN ?6 ELSE due END,
           priority_level = CASE WHEN ?7 THEN ?8 ELSE priority_level END,
           updated_at = ?9
         WHERE id = ?1",
        params![
            id,
            f.title,
            f.body.is_some(),
            f.body.clone().flatten(),
            f.due.is_some(),
            f.due.flatten(),
            f.priority_level.is_some(),
            f.priority_level.clone().flatten(),
            Ms::now()
        ],
    )?;
    touched(tx, id)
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
    /// Today 의 「요청」만 (다른 거르기는 보지 않는다).
    pub requests: Option<bool>,
}

const LIST_DEFAULT: i64 = 500;
const LIST_MAX: i64 = 2000;

pub fn list_in(c: &Connection, f: &ListFilter) -> AppResult<Vec<Item>> {
    let mut sql = format!("SELECT {ITEM_COLUMNS} FROM items WHERE invalid_at IS NULL AND kind = ?");
    let mut args: Vec<SqlValue> = vec![f.kind.clone().unwrap_or_else(|| "task".into()).into()];
    if let Some(w) = f.workspace.as_deref().filter(|w| !w.is_empty()) {
        sql.push_str(" AND workspace = ?");
        args.push(w.to_string().into());
    }
    if let Some(p) = f.project.as_deref().filter(|p| !p.is_empty()) {
        sql.push_str(" AND project = ?");
        args.push(p.to_string().into());
    }
    match f.status.as_deref() {
        None | Some("") | Some("all") => {}
        Some("open") => sql.push_str(" AND COALESCE(status,'todo') NOT IN ('done','canceled')"),
        Some(s) => {
            check_status(s)?;
            sql.push_str(" AND status = ?");
            args.push(s.to_string().into());
        }
    }
    if let Some(t) = f.topic.as_deref().filter(|t| !t.is_empty()) {
        sql.push_str(" AND (? IN (SELECT value FROM json_each(tags)) OR meta ->> 'topic' = ?)");
        args.push(t.to_string().into());
        args.push(t.to_string().into());
    }
    if let Some(q) = f.q.as_deref().filter(|q| !q.trim().is_empty()) {
        sql.push_str(" AND (title LIKE ? ESCAPE '\\' OR body LIKE ? ESCAPE '\\')");
        args.push(like_pattern(q).into());
        args.push(like_pattern(q).into());
    }
    sql.push_str(" ORDER BY updated_at DESC NULLS LAST, seq DESC LIMIT ?");
    args.push(f.limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX).into());
    all(c, &sql, params_from_iter(args), Item::from_row)
}

pub async fn list(db: &Store, f: &ListFilter) -> AppResult<Vec<Item>> {
    let f = f.clone();
    db.read(move |c| list_in(c, &f)).await
}

/// 할 일 id → (제목, 상태). 지운 할 일은 뺀다.
pub async fn briefs(
    db: &Store,
    ids: Vec<String>,
) -> AppResult<std::collections::HashMap<String, (String, Option<String>)>> {
    let rows: Vec<(String, (String, Option<String>))> = db
        .read(move |c| {
            all(
                c,
                "SELECT id, COALESCE(title, ''), status FROM items
                 WHERE invalid_at IS NULL AND id IN (SELECT value FROM json_each(?1))",
                [Json(ids)],
                |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))),
            )
        })
        .await?;
    Ok(rows.into_iter().collect())
}

/// 할 일이 하나라도 있는가 (지운 것은 세지 않는다).
pub fn any(c: &Connection) -> AppResult<bool> {
    let n: i64 = scalar(
        c,
        "SELECT EXISTS (SELECT 1 FROM items WHERE kind = 'task' AND invalid_at IS NULL
                         AND COALESCE(json_extract(meta, '$.deleted'), 0) = 0)",
        [],
    )?;
    Ok(n == 1)
}

/// 원문이 있는 출처인가 (지우면 재수집을 막아야 한다).
pub fn is_external(source: &str) -> bool {
    !matches!(source, "manual" | "agent" | "watch")
}

/// 지우기. 원문이 있으면 `task_tombstones` 를 남긴다. 할 일은 대화 · Run 과 함께 지움 표시를 하고, 메모 · 댓글은 줄을 없앤다.
pub async fn delete(db: &Store, id: &str) -> AppResult<&'static str> {
    let id = id.to_owned();
    db.write(move |tx| delete_in(tx, &id)).await
}

pub fn delete_in(tx: &Transaction<'_>, id: &str) -> AppResult<&'static str> {
    let item = get_in(tx, id)?;
    if is_external(&item.source) {
        exec(
            tx,
            "INSERT INTO task_tombstones (source, source_id, reason) VALUES (?1,?2,'deleted') ON CONFLICT DO NOTHING",
            [&item.source, &item.source_id],
        )?;
    }
    bury_linked(tx, id, "deleted")?;
    if item.kind == "task" {
        crate::removal::delete_task(tx, id)?;
    } else {
        exec(tx, "DELETE FROM items WHERE id = ?1", [id])?;
        removed(tx, id)?;
    }
    Ok("deleted")
}

/// Task MCP 가 다른 원본에 이어 둔 할 일(`meta.task_mcp.linked`)이면 그 원본도 다시 들이지 않게 한다.
pub(crate) fn bury_linked(tx: &Transaction<'_>, id: &str, reason: &str) -> AppResult<usize> {
    exec(
        tx,
        "INSERT INTO task_tombstones (source, source_id, reason)
         SELECT meta ->> '$.task_mcp.linked[0]', meta ->> '$.task_mcp.linked[1]', ?2 FROM items
          WHERE id = ?1 AND meta ->> '$.task_mcp.linked[1]' IS NOT NULL
         ON CONFLICT DO NOTHING",
        [id, reason],
    )
}

/// 지운 것을 없던 일로 한다. 지운 할 일이 있으면 되살린다.
pub fn undelete_in(tx: &Transaction<'_>, source: &str, source_id: &str) -> AppResult<()> {
    exec(
        tx,
        "DELETE FROM task_tombstones WHERE source = ?1 AND source_id = ?2",
        [source, source_id],
    )?;
    let id: Option<String> = first(
        tx,
        "SELECT id FROM items WHERE source = ?1 AND source_id = ?2 AND invalid_at IS NOT NULL",
        [source, source_id],
        |r| r.get(0),
    )?;
    match id {
        Some(id) => crate::removal::restore_in(tx, &id).map(drop),
        None => Ok(()),
    }
}

/// 상태 문자열 (없으면 할 일은 todo).
pub fn status_of(item: &Item) -> &str {
    item.status.as_deref().unwrap_or("todo")
}
