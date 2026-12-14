//! 반복 예약 Run: 요일·시각(UTC) · N분마다 · cron. 정해진 때부터 5분 창 안에서만 발사하고, 놓치면 건너뜀.

use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_app::tasks::{self, NewTask};
use tting_os_base::{AppError, AppResult, ids::new_id};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, types::Json};
use tting_os_runtime::Ctx;

use crate::model::NewRun;
use crate::recur::{Action, Recur};
use crate::service::service;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Schedule {
    pub id: String,
    pub title: String,
    pub note: Option<String>,
    pub enabled: bool,
    pub task_id: Option<String>,
    pub role: Option<String>,
    pub model: Option<String>,
    pub created_at: DateTime<Utc>,
    pub recur: Json<Recur>,
    /// 화면에 보이는 마지막 실행일
    pub last_fired: Option<NaiveDate>,
    pub last_at: Option<DateTime<Utc>>,
}

const COLS: &str =
    "id, title, note, enabled, task_id, role, model, created_at, recur, last_fired, last_at";

impl Schedule {
    fn baseline(&self) -> DateTime<Utc> {
        self.last_at.unwrap_or(self.created_at).max(self.created_at)
    }

    pub fn view(&self) -> Value {
        let mut v = json!(self);
        v["next_at"] = json!(
            self.enabled
                .then(|| self.recur.next_after(self.baseline()))
                .flatten()
        );
        v
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveArgs {
    pub id: Option<String>,
    pub title: String,
    pub note: String,
    pub enabled: bool,
    pub role: Option<String>,
    pub model: Option<String>,
    pub recur: Recur,
}

/// 지금 발사할지 판정한다.
pub fn decide(s: &Schedule, now: DateTime<Utc>) -> Action {
    if !s.enabled {
        return Action::Wait;
    }
    s.recur.decide(s.baseline(), now)
}

pub async fn list(ctx: &Arc<Ctx>) -> AppResult<Vec<Schedule>> {
    sqlx::query_as::<_, Schedule>(&format!(
        "SELECT {COLS} FROM run_schedules ORDER BY title, created_at"
    ))
    .fetch_all(ctx.app()?)
    .await
    .map_err(db_err)
}

pub async fn save(ctx: &Arc<Ctx>, a: SaveArgs) -> AppResult<Schedule> {
    if a.title.trim().is_empty() || a.note.trim().is_empty() {
        return Err(AppError::invalid("title and spec are required"));
    }
    a.recur.validate()?;
    if let Some(r) = a.role.as_deref().filter(|r| !r.is_empty()) {
        crate::rules::check_role(&ctx.config(), r)?;
    }
    let pool = ctx.app()?;
    let role = a.role.filter(|r| !r.is_empty());
    let model = a.model.filter(|m| !m.is_empty());
    // 주기를 바꾸면 지금부터 센다 (지난 회차를 되돌려 쏘지 않게)
    let q = match &a.id {
        Some(_) => format!(
            "UPDATE run_schedules SET title=$2, note=$3, enabled=$4, role=$5, model=$6, recur=$7,
               last_at = CASE WHEN recur IS DISTINCT FROM $7 THEN now() ELSE last_at END
             WHERE id=$1 RETURNING {COLS}"
        ),
        None => format!(
            "INSERT INTO run_schedules (id, title, note, enabled, role, model, recur, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7, now()) RETURNING {COLS}"
        ),
    };
    sqlx::query_as::<_, Schedule>(&q)
        .bind(a.id.clone().unwrap_or_else(new_id))
        .bind(a.title.trim())
        .bind(tting_os_scrub::scrub(&a.note))
        .bind(a.enabled)
        .bind(role)
        .bind(model)
        .bind(Json(&a.recur))
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found("schedule"))
}

pub async fn delete(ctx: &Arc<Ctx>, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM run_schedules WHERE id = $1")
        .bind(id)
        .execute(ctx.app()?)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 1분마다.
pub async fn tick(ctx: &Arc<Ctx>, now: DateTime<Utc>) -> AppResult<usize> {
    let pool = ctx.app()?.clone();
    let mut fired = 0;
    for s in list(ctx).await? {
        match decide(&s, now) {
            Action::Wait => {}
            Action::Skip => {
                sqlx::query("UPDATE run_schedules SET last_at = $2 WHERE id = $1")
                    .bind(&s.id)
                    .bind(now)
                    .execute(&pool)
                    .await
                    .map_err(db_err)?;
            }
            Action::Fire => {
                // 같은 예약의 이전 회차가 아직 돌면 건너뛴다
                let (live,): (i64,) = sqlx::query_as("SELECT count(*) FROM runs WHERE schedule_id = $1 AND state IN ('queued','planning','working','waiting')")
                    .bind(&s.id)
                    .fetch_one(&pool)
                    .await
                    .map_err(db_err)?;
                sqlx::query(
                    "UPDATE run_schedules SET last_at = $2, last_fired = COALESCE($3, last_fired) WHERE id = $1",
                )
                .bind(&s.id)
                .bind(now)
                .bind((live == 0).then(|| now.date_naive()))
                .execute(&pool)
                .await
                .map_err(db_err)?;
                if live > 0 {
                    continue;
                }
                let existing = match &s.task_id {
                    Some(t) => tasks::get(&pool, t).await.ok(),
                    None => None,
                };
                let task_id = match existing {
                    Some(t) => {
                        if !t.is_open() {
                            tting_os_app::finish::move_to(&pool, &t.id, "todo").await?;
                        }
                        t.id
                    }
                    _ => {
                        let t = tasks::create(
                            &pool,
                            NewTask {
                                title: s.title.clone(),
                                source: Some("agent".into()),
                                meta: Some(json!({"schedule_id": s.id})),
                                ..Default::default()
                            },
                        )
                        .await?;
                        sqlx::query("UPDATE run_schedules SET task_id = $2 WHERE id = $1")
                            .bind(&s.id)
                            .bind(&t.id)
                            .execute(&pool)
                            .await
                            .map_err(db_err)?;
                        t.id
                    }
                };
                service(ctx)
                    .request(NewRun {
                        task_id,
                        note: s.note.clone().unwrap_or_else(|| s.title.clone()),
                        role: s.role.clone(),
                        model: s.model.clone(),
                        origin: "schedule".into(),
                        schedule_id: Some(s.id.clone()),
                        start_after: None,
                    })
                    .await?;
                fired += 1;
            }
        }
    }
    Ok(fired)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn sched(weekdays: Vec<i32>, at_minute: i32) -> Schedule {
        Schedule {
            id: "s".into(),
            title: "t".into(),
            note: None,
            enabled: true,
            task_id: None,
            role: None,
            model: None,
            created_at: Utc.with_ymd_and_hms(2026, 12, 13, 0, 0, 0).unwrap(),
            recur: Json(Recur::Weekly {
                weekdays,
                at_minute,
            }),
            last_fired: None,
            last_at: None,
        }
    }

    #[test]
    fn window() {
        // 2026-12-14 은 월요일(1)
        let t = |h, m| Utc.with_ymd_and_hms(2026, 12, 14, h, m, 0).unwrap();
        let s = sched(vec![1], 9 * 60);
        assert_eq!(decide(&s, t(8, 59)), Action::Wait);
        assert_eq!(decide(&s, t(9, 0)), Action::Fire);
        assert_eq!(decide(&s, t(9, 4)), Action::Fire);
        assert_eq!(decide(&s, t(9, 5)), Action::Skip);
        assert_eq!(decide(&sched(vec![2], 540), t(9, 0)), Action::Wait);
        let mut fired = s.clone();
        fired.last_at = Some(t(9, 0));
        assert_eq!(decide(&fired, t(9, 1)), Action::Wait);
        let mut off = s.clone();
        off.enabled = false;
        assert_eq!(decide(&off, t(9, 0)), Action::Wait);
        // N분마다 · cron 은 last_at 부터 센다
        let mut every = s;
        every.recur = Json(Recur::Every { minutes: 30 });
        every.last_at = Some(t(8, 40));
        assert_eq!(decide(&every, t(9, 9)), Action::Wait);
        assert_eq!(decide(&every, t(9, 10)), Action::Fire);
        assert_eq!(every.view()["recur"]["kind"], "every");
        assert_eq!(every.view()["next_at"], json!(t(9, 10)));
    }
}
