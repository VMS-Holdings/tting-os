//! 처리 결정 (`item_decisions`) — 내일로 · 날짜 · 오늘로 · 무시 · 끝냄, 되돌리기.
//!
//! - `basis_status` 는 결정 시점의 원문 상태(`meta.source_status`). 원문 상태가 바뀌면 결정은 무효다.
//! - `prev` 는 첫 결정 직전의 `{status, due}`. 결정을 여러 번 바꿔도 되돌리기는 맨 처음으로 간다.

use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::tasks::{self, Item};

pub(crate) const ACTIONS: [&str; 5] = ["tomorrow", "date", "today", "ignore", "done"];

const DECISION_COLS: &str = "item_id, action, until, basis_status, reason, prev, decided_at";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub(crate) struct Decision {
    pub item_id: String,
    pub action: String,
    pub until: Option<NaiveDate>,
    pub basis_status: Option<String>,
    pub reason: Option<String>,
    pub prev: Option<Value>,
    pub decided_at: DateTime<Utc>,
}

/// 결정이 바꾸는 할 일 상태 부분.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TaskState {
    pub status: String,
    pub due: Option<NaiveDate>,
}

impl TaskState {
    pub(crate) fn of(item: &Item) -> Self {
        Self {
            status: tasks::status_of(item).to_string(),
            due: item.due,
        }
    }
}

/// 원문 상태 (결정 무효화 기준).
pub(crate) fn basis_of(item: &Item) -> Option<String> {
    item.meta
        .get("source_status")
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// 결정 하나가 할 일을 어떻게 바꾸는가. `(새 상태, until)`.
pub(crate) fn plan(
    cur: &TaskState,
    action: &str,
    until: Option<NaiveDate>,
    today: NaiveDate,
) -> AppResult<(TaskState, Option<NaiveDate>)> {
    let mut next = cur.clone();
    let until = match action {
        "tomorrow" => Some(today + Days::new(1)),
        "date" => {
            let u = until.ok_or_else(|| AppError::invalid("`date` needs until"))?;
            if u <= today {
                return Err(AppError::invalid("until must be after today"));
            }
            Some(u)
        }
        "today" => {
            next.due = Some(today);
            if next.status == "backlog" {
                next.status = "todo".into();
            }
            Some(today)
        }
        "ignore" => None,
        "done" => {
            next.status = "done".into();
            None
        }
        _ => return Err(AppError::invalid(format!("unknown decision: {action}"))),
    };
    Ok((next, until))
}

/// 지금도 효력이 있는 결정인가. 원문 상태가 바뀌었거나 미룬 날이 지났으면 무효.
pub(crate) fn effective(d: &Decision, basis_now: Option<&str>, today: NaiveDate) -> bool {
    if d.basis_status.as_deref() != basis_now {
        return false;
    }
    match d.action.as_str() {
        "tomorrow" | "date" => d.until.is_some_and(|u| u > today),
        "ignore" => true,
        "today" => d.until.is_none_or(|u| u >= today),
        _ => false,
    }
}

pub(crate) async fn get(pool: &PgPool, id: &str) -> AppResult<Option<Decision>> {
    sqlx::query_as::<_, Decision>(&format!(
        "SELECT {DECISION_COLS} FROM item_decisions WHERE item_id = $1"
    ))
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(db_err)
}

pub(crate) async fn for_items(pool: &PgPool, ids: &[String]) -> AppResult<Vec<Decision>> {
    sqlx::query_as::<_, Decision>(&format!(
        "SELECT {DECISION_COLS} FROM item_decisions WHERE item_id = ANY($1)"
    ))
    .bind(ids)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

/// 결정을 적고 할 일 상태를 바꾼다.
pub(crate) async fn decide(
    pool: &PgPool,
    id: &str,
    action: &str,
    until: Option<NaiveDate>,
    reason: Option<&str>,
    today: NaiveDate,
) -> AppResult<(Item, Decision)> {
    let item = tasks::get(pool, id).await?;
    if item.kind != "task" {
        return Err(AppError::invalid("decisions apply only to tasks"));
    }
    let cur = TaskState::of(&item);
    let (next, until) = plan(&cur, action, until, today)?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    let d = sqlx::query_as::<_, Decision>(&format!(
        "INSERT INTO item_decisions ({DECISION_COLS})
         VALUES ($1,$2,$3,$4,$5,$6, now())
         ON CONFLICT (item_id) DO UPDATE SET action = EXCLUDED.action, until = EXCLUDED.until,
           basis_status = EXCLUDED.basis_status, reason = EXCLUDED.reason,
           prev = COALESCE(item_decisions.prev, EXCLUDED.prev), decided_at = now()
         RETURNING {DECISION_COLS}"
    ))
    .bind(id)
    .bind(action)
    .bind(until)
    .bind(basis_of(&item))
    .bind(reason)
    .bind(json!(cur))
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    apply_state(&mut tx, id, &next).await?;
    if action == "done" {
        sqlx::query("UPDATE items SET meta = meta - 'finish_ask' WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;
    Ok((tasks::get(pool, id).await?, d))
}

/// 결정을 지우고 첫 결정 직전 상태로 되돌린다.
pub(crate) async fn undo(pool: &PgPool, id: &str) -> AppResult<Item> {
    let d = get(pool, id)
        .await?
        .ok_or_else(|| AppError::not_found("no decision to undo"))?;
    let prev: Option<TaskState> = d.prev.and_then(|v| serde_json::from_value(v).ok());
    let mut tx = pool.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM item_decisions WHERE item_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    if let Some(p) = prev {
        apply_state(&mut tx, id, &p).await?;
    }
    tx.commit().await.map_err(db_err)?;
    tasks::get(pool, id).await
}

/// 결정만 지운다 (Move · Done 처럼 사람이 직접 옮겼을 때).
pub(crate) async fn clear(pool: &PgPool, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM item_decisions WHERE item_id = $1")
        .bind(id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

async fn apply_state(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: &str,
    s: &TaskState,
) -> AppResult<()> {
    tasks::check_status(&s.status)?;
    sqlx::query(
        "UPDATE items SET status = $2, due = $3, updated_at = now(),
           done_at = CASE WHEN $2 IN ('done','canceled') THEN COALESCE(done_at, now()) ELSE NULL END
         WHERE id = $1",
    )
    .bind(id)
    .bind(&s.status)
    .bind(s.due)
    .execute(&mut **tx)
    .await
    .map_err(db_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn d(action: &str, until: Option<NaiveDate>, basis: Option<&str>) -> Decision {
        Decision {
            item_id: "x".into(),
            action: action.into(),
            until,
            basis_status: basis.map(str::to_string),
            reason: None,
            prev: None,
            decided_at: Utc::now(),
        }
    }

    #[test]
    fn invalidation() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let tmr = today.succ_opt();
        assert!(effective(&d("tomorrow", tmr, None), None, today));
        assert!(!effective(&d("tomorrow", tmr, None), None, tmr.unwrap()));
        // 원문 상태가 바뀌면 무효
        assert!(effective(
            &d("ignore", None, Some("open")),
            Some("open"),
            today
        ));
        assert!(!effective(
            &d("ignore", None, Some("open")),
            Some("closed"),
            today
        ));
        assert!(
            plan(
                &TaskState {
                    status: "todo".into(),
                    due: None
                },
                "date",
                Some(today),
                today
            )
            .is_err()
        );
        assert!(
            plan(
                &TaskState {
                    status: "todo".into(),
                    due: None
                },
                "nope",
                None,
                today
            )
            .is_err()
        );
    }

    fn state() -> impl Strategy<Value = TaskState> {
        (
            prop::sample::select(vec!["backlog", "todo", "in_progress", "in_review", "done"]),
            prop::option::of(0u64..60),
        )
            .prop_map(|(s, d)| TaskState {
                status: s.into(),
                due: d.map(|n| NaiveDate::from_ymd_opt(2026, 11, 1).unwrap() + Days::new(n)),
            })
    }

    proptest! {
        /// 결정을 몇 번 바꾸든 되돌리면 첫 상태로 돌아간다 (prev 는 첫 결정 직전 값만 남는다).
        #[test]
        fn decide_then_undo_restores(start in state(), actions in prop::collection::vec(prop::sample::select(ACTIONS.to_vec()), 1..6)) {
            let today = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
            let mut cur = start.clone();
            let mut prev: Option<TaskState> = None;
            for a in actions {
                let until = Some(today + Days::new(3));
                let (next, _) = plan(&cur, a, until, today).unwrap();
                prev.get_or_insert(cur.clone());
                cur = next;
            }
            prop_assert_eq!(prev.unwrap(), start);
        }
    }
}
