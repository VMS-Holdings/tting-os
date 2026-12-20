//! Watch 표(`watches` · `watch_refs` · `watch_links` · `watch_checks`) 읽기 · 쓰기.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Params, Row};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec, first, scalar};

use crate::{fetch, state};

#[derive(Debug, Clone, Serialize)]
pub struct Watch {
    pub id: String,
    pub task_id: String,
    pub schedule: String,
    pub state: String,
    pub auto: bool,
    pub next_due: Option<DateTime<Utc>>,
    pub last_checked: Option<DateTime<Utc>>,
    pub last_skipped: Option<DateTime<Utc>>,
    pub last_changed: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WatchRef {
    pub watch_id: String,
    pub url: String,
    pub kind: String,
    pub checksum: Option<String>,
    #[serde(skip)]
    pub content: Option<String>,
    pub failures: i64,
    pub enabled: bool,
}

const W_COLS: &str = "id, task_id, schedule, state, auto, next_due, last_checked, last_skipped, last_changed, last_error, created_at";

impl Watch {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            task_id: r.get("task_id")?,
            schedule: r.get("schedule")?,
            state: r.get("state")?,
            auto: r.get("auto")?,
            next_due: r.time_opt("next_due")?,
            last_checked: r.time_opt("last_checked")?,
            last_skipped: r.time_opt("last_skipped")?,
            last_changed: r.time_opt("last_changed")?,
            last_error: r.get("last_error")?,
            created_at: r.time("created_at")?,
        })
    }
}

/// 한 번의 쓰기 문장. 바뀐 행 수.
async fn write<P: Params + Send + 'static>(
    db: &Store,
    sql: &'static str,
    args: P,
) -> AppResult<usize> {
    db.write(move |tx| exec(tx, sql, args)).await
}

pub async fn get(db: &Store, id: &str) -> AppResult<Watch> {
    let id = id.to_owned();
    db.read(move |c| {
        first(
            c,
            &format!("SELECT {W_COLS} FROM watches WHERE id = ?1"),
            [&id],
            Watch::from_row,
        )?
        .ok_or_else(|| AppError::not_found(format!("watch {id}")))
    })
    .await
}

pub async fn for_task(db: &Store, task_id: &str) -> AppResult<Option<Watch>> {
    let task_id = task_id.to_owned();
    db.read(move |c| {
        first(
            c,
            &format!("SELECT {W_COLS} FROM watches WHERE task_id = ?1"),
            [&task_id],
            Watch::from_row,
        )
    })
    .await
}

pub async fn refs(db: &Store, watch_id: &str) -> AppResult<Vec<WatchRef>> {
    let watch_id = watch_id.to_owned();
    db.read(move |c| {
        all(
            c,
            "SELECT watch_id, url, kind, checksum, content, failures, enabled FROM watch_refs WHERE watch_id = ?1 ORDER BY url",
            [&watch_id],
            |r| {
                Ok(WatchRef {
                    watch_id: r.get(0)?,
                    url: r.get(1)?,
                    kind: r.get(2)?,
                    checksum: r.get(3)?,
                    content: r.get(4)?,
                    failures: r.get(5)?,
                    enabled: r.get(6)?,
                })
            },
        )
    })
    .await
}

pub(crate) async fn list(db: &Store, state: Option<&str>) -> AppResult<Vec<Watch>> {
    if let Some(s) = state
        && !state::STATES.contains(&s)
    {
        return Err(AppError::invalid(format!("unknown status: {s}")));
    }
    let state = state.map(str::to_owned);
    db.read(move |c| {
        all(
            c,
            &format!(
                "SELECT {W_COLS} FROM watches WHERE (?1 IS NULL AND state <> 'delete') OR state = ?1 ORDER BY created_at DESC LIMIT 500"
            ),
            [state],
            Watch::from_row,
        )
    })
    .await
}

pub(crate) async fn set_state(db: &Store, id: &str, s: &str) -> AppResult<()> {
    write(
        db,
        "UPDATE watches SET state = ?2, next_due = CASE WHEN ?2 = 'wait' THEN COALESCE(next_due, ?3) ELSE next_due END WHERE id = ?1",
        (id.to_owned(), s.to_owned(), Ms::now()),
    )
    .await?;
    Ok(())
}

const ADD_REF: &str = "INSERT INTO watch_refs (watch_id, url, kind) VALUES (?1,?2,?3)
  ON CONFLICT (watch_id, url) DO UPDATE SET enabled = 1, failures = 0, kind = excluded.kind,
    checksum = CASE WHEN watch_refs.kind = excluded.kind THEN watch_refs.checksum END,
    content = CASE WHEN watch_refs.kind = excluded.kind THEN watch_refs.content END";

pub(crate) async fn add_ref(db: &Store, watch_id: &str, url: &str) -> AppResult<()> {
    write(
        db,
        ADD_REF,
        (watch_id.to_owned(), url.to_owned(), fetch::kind_of(url)),
    )
    .await?;
    Ok(())
}

/// 읽는 길이 바뀌면 원문 모양도 바뀌므로 다음 확인을 기준선으로 다시 시작한다.
pub(crate) async fn set_ref_kind(
    db: &Store,
    watch_id: &str,
    url: &str,
    kind: &str,
) -> AppResult<()> {
    write(
        db,
        "UPDATE watch_refs SET kind = ?3, checksum = NULL, content = NULL WHERE watch_id = ?1 AND url = ?2",
        (watch_id.to_owned(), url.to_owned(), kind.to_owned()),
    )
    .await?;
    Ok(())
}

const INSERT_WATCH: &str = "INSERT INTO watches (id, task_id, state, auto, next_due, created_at) VALUES (?1,?2,?3,?4,?5,?5) ON CONFLICT (task_id) DO NOTHING";

/// 이미 있으면 그대로 두고 `false`.
pub(crate) async fn insert(
    db: &Store,
    id: &str,
    task_id: &str,
    state: &str,
    auto: bool,
) -> AppResult<bool> {
    let n = write(
        db,
        INSERT_WATCH,
        (
            id.to_owned(),
            task_id.to_owned(),
            state.to_owned(),
            auto,
            Ms::now(),
        ),
    )
    .await?;
    Ok(n > 0)
}

pub(crate) async fn due(db: &Store, now: DateTime<Utc>, limit: i64) -> AppResult<Vec<Watch>> {
    db.read(move |c| {
        all(
            c,
            &format!(
                "SELECT {W_COLS} FROM watches WHERE state = 'wait' AND (next_due IS NULL OR next_due <= ?1) ORDER BY next_due NULLS FIRST LIMIT ?2"
            ),
            (Ms(now), limit),
            Watch::from_row,
        )
    })
    .await
}

pub(crate) async fn skip(db: &Store, id: &str, next_due: DateTime<Utc>) -> AppResult<()> {
    write(
        db,
        "UPDATE watches SET last_skipped = ?3, next_due = ?2 WHERE id = ?1",
        (id.to_owned(), Ms(next_due), Ms::now()),
    )
    .await?;
    Ok(())
}

pub(crate) async fn checked(
    db: &Store,
    id: &str,
    at: DateTime<Utc>,
    next_due: DateTime<Utc>,
    error: Option<String>,
    changed: bool,
) -> AppResult<()> {
    write(
        db,
        "UPDATE watches SET last_checked = ?2, next_due = ?3, last_error = ?4,
           last_changed = CASE WHEN ?5 THEN ?2 ELSE last_changed END WHERE id = ?1",
        (id.to_owned(), Ms(at), Ms(next_due), error, changed),
    )
    .await?;
    Ok(())
}

pub(crate) async fn set_ref_failures(
    db: &Store,
    watch_id: &str,
    url: &str,
    failures: i64,
    enabled: bool,
) -> AppResult<()> {
    write(
        db,
        "UPDATE watch_refs SET failures = ?3, enabled = ?4 WHERE watch_id = ?1 AND url = ?2",
        (watch_id.to_owned(), url.to_owned(), failures, enabled),
    )
    .await?;
    Ok(())
}

pub(crate) async fn set_ref_content(
    db: &Store,
    watch_id: &str,
    url: &str,
    checksum: &str,
    content: &str,
) -> AppResult<()> {
    write(
        db,
        "UPDATE watch_refs SET checksum = ?3, content = ?4, failures = 0 WHERE watch_id = ?1 AND url = ?2",
        (
            watch_id.to_owned(),
            url.to_owned(),
            checksum.to_owned(),
            content.to_owned(),
        ),
    )
    .await?;
    Ok(())
}

/// 처음 보는 링크면 `true`. 기준선 회차의 링크는 읽은 것으로 둔다.
pub(crate) async fn insert_link(
    db: &Store,
    watch_id: &str,
    url: &str,
    baseline: bool,
) -> AppResult<bool> {
    let n = write(
        db,
        "INSERT INTO watch_links (watch_id, url, first_seen, read_at) VALUES (?1,?2,?3, CASE WHEN ?4 THEN ?3 END) ON CONFLICT DO NOTHING",
        (watch_id.to_owned(), url.to_owned(), Ms::now(), baseline),
    )
    .await?;
    Ok(n > 0)
}

pub(crate) async fn link_read(
    db: &Store,
    watch_id: &str,
    url: &str,
    result: Result<&str, &str>,
) -> AppResult<()> {
    let (summary, error) = match result {
        Ok(s) => (Some(s.to_owned()), None),
        Err(e) => (None, Some(e.to_owned())),
    };
    write(
        db,
        "UPDATE watch_links SET read_at = ?5, summary = COALESCE(?3, summary), error = COALESCE(?4, error) WHERE watch_id = ?1 AND url = ?2",
        (watch_id.to_owned(), url.to_owned(), summary, error, Ms::now()),
    )
    .await?;
    Ok(())
}

pub(crate) async fn insert_check(
    db: &Store,
    watch_id: &str,
    changed: bool,
    model_used: bool,
    note: Option<String>,
) -> AppResult<()> {
    write(
        db,
        "INSERT INTO watch_checks (watch_id, checked_at, changed, model_used, note) VALUES (?1,?2,?3,?4,?5)",
        (watch_id.to_owned(), Ms::now(), changed, model_used, note),
    )
    .await?;
    Ok(())
}

/// 외부/Run 경로로 닫히거나 다시 열린 할 일의 Watch 를 맞춘다. (바뀐 수)
pub async fn sync_watch_states(db: &Store) -> AppResult<usize> {
    db.write(|tx| {
        let closed = exec(
            tx,
            "UPDATE watches SET state = 'done'
             WHERE state IN ('wait','pause') AND EXISTS (
               SELECT 1 FROM items i WHERE i.id = watches.task_id
                 AND (i.status IN ('done','canceled') OR i.invalid_at IS NOT NULL))",
            [],
        )?;
        let reopened = exec(
            tx,
            "UPDATE watches SET state = 'wait', next_due = ?1
             WHERE state = 'done' AND EXISTS (
               SELECT 1 FROM items i WHERE i.id = watches.task_id
                 AND COALESCE(i.status,'') NOT IN ('done','canceled') AND i.invalid_at IS NULL)",
            [Ms::now()],
        )?;
        Ok(closed + reopened)
    })
    .await
}

/// `meta.links` 가 있는 열린 할 일에 자동 Watch. 지운(DELETE) Watch 는 표에 남아 있어 되살아나지 않는다.
pub(crate) async fn ensure_auto_watches(db: &Store) -> AppResult<usize> {
    db.write(|tx| {
        let rows: Vec<(String, Vec<String>)> = all(
            tx,
            "SELECT i.id, i.meta -> '$.links' FROM items i
             WHERE i.kind = 'task' AND json_type(i.meta, '$.links') = 'array' AND json_array_length(i.meta, '$.links') > 0
               AND COALESCE(i.status,'') NOT IN ('done','canceled') AND i.invalid_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM watches w WHERE w.task_id = i.id)
             LIMIT 200",
            [],
            |r| {
                let links: Json<Vec<Value>> = r.get(1)?;
                let links = links
                    .0
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                Ok((r.get(0)?, links))
            },
        )?;
        let now = Ms::now();
        let mut n = 0;
        for (task_id, links) in rows {
            let id = new_id();
            if exec(tx, INSERT_WATCH, (&id, &task_id, "wait", true, now))? == 0 {
                continue;
            }
            for u in &links {
                exec(tx, ADD_REF, (&id, u, fetch::kind_of(u)))?;
            }
            n += 1;
        }
        Ok(n)
    })
    .await
}

/// 오늘(앱 시간대) 모델을 쓴 회차 수.
pub(crate) async fn models_used_today(db: &Store) -> AppResult<i64> {
    let start =
        Ms(tting_task_manager_base::time::day_range(tting_task_manager_base::time::today_kst()).0);
    db.read(move |c| {
        scalar(
            c,
            "SELECT COALESCE(SUM(model_used), 0) FROM watch_checks WHERE checked_at >= ?1",
            [start],
        )
    })
    .await
}
