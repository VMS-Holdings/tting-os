//! 반복 예약 Run: 요일·시각(UTC) · N분마다 · cron. 정해진 때부터 5분 창 안에서만 발사하고, 놓치면 건너뜀.

use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_app::tasks::{self, NewTask};
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::rusqlite::{Row, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec, first, scalar};
use tting_task_manager_runtime::Ctx;

use crate::model::NewRun;
use crate::recur::{Action, Recur};
use crate::service::service;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Schedule {
    pub id: String,
    pub title: String,
    pub note: Option<String>,
    pub enabled: bool,
    pub task_id: Option<String>,
    pub role: Option<String>,
    pub model: Option<String>,
    pub created_at: DateTime<Utc>,
    pub recur: Recur,
    /// 화면에 보이는 마지막 실행일
    pub last_fired: Option<NaiveDate>,
    pub last_at: Option<DateTime<Utc>>,
}

const COLS: &str =
    "id, title, note, enabled, task_id, role, model, created_at, recur, last_fired, last_at";

impl Schedule {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            title: r.get("title")?,
            note: r.get("note")?,
            enabled: r.get("enabled")?,
            task_id: r.get("task_id")?,
            role: r.get("role")?,
            model: r.get("model")?,
            created_at: r.time("created_at")?,
            recur: r.json("recur")?,
            last_fired: r.get("last_fired")?,
            last_at: r.time_opt("last_at")?,
        })
    }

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
    ctx.app_sqlite()?
        .read(|c| {
            all(
                c,
                &format!("SELECT {COLS} FROM run_schedules ORDER BY title, created_at"),
                [],
                Schedule::from_row,
            )
        })
        .await
}

pub async fn save(ctx: &Arc<Ctx>, a: SaveArgs) -> AppResult<Schedule> {
    if a.title.trim().is_empty() || a.note.trim().is_empty() {
        return Err(AppError::invalid("title and spec are required"));
    }
    a.recur.validate()?;
    let cfg = ctx.config();
    let role = a.role.filter(|r| !r.is_empty());
    // 꺼 둔 역할은 일정에 남겨 두고, 발사할 때 역할 없이 맡긴다
    if let Some(r) = role.as_deref().filter(|r| !cfg.role_known(r)) {
        crate::rules::check_role(&cfg, r)?;
    }
    let model = a.model.filter(|m| !m.is_empty());
    // 주기를 바꾸면 지금부터 센다 (지난 회차를 되돌려 쏘지 않게)
    let q = match &a.id {
        Some(_) => format!(
            "UPDATE run_schedules SET title=?2, note=?3, enabled=?4, role=?5, model=?6, recur=?7,
               last_at = CASE WHEN json(recur) IS NOT json(?7) THEN ?8 ELSE last_at END
             WHERE id=?1 RETURNING {COLS}"
        ),
        None => format!(
            "INSERT INTO run_schedules (id, title, note, enabled, role, model, recur, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8) RETURNING {COLS}"
        ),
    };
    let args = (
        a.id.clone().unwrap_or_else(new_id),
        a.title.trim().to_owned(),
        tting_task_manager_scrub::scrub(&a.note),
        a.enabled,
        role,
        model,
        Json(a.recur),
        Ms::now(),
    );
    ctx.app_sqlite()?
        .write(move |tx| first(tx, &q, args, Schedule::from_row))
        .await?
        .ok_or_else(|| AppError::not_found("schedule"))
}

pub async fn delete(ctx: &Arc<Ctx>, id: &str) -> AppResult<()> {
    let id = id.to_owned();
    ctx.app_sqlite()?
        .write(move |tx| exec(tx, "DELETE FROM run_schedules WHERE id = ?1", [&id]))
        .await?;
    Ok(())
}

async fn set_last(
    db: &Store,
    id: &str,
    now: DateTime<Utc>,
    fired: Option<NaiveDate>,
) -> AppResult<()> {
    let args = (id.to_owned(), Ms(now), fired);
    db.write(move |tx| {
        exec(
            tx,
            "UPDATE run_schedules SET last_at = ?2, last_fired = COALESCE(?3, last_fired) WHERE id = ?1",
            args,
        )
    })
    .await?;
    Ok(())
}

/// 1분마다.
pub async fn tick(ctx: &Arc<Ctx>, now: DateTime<Utc>) -> AppResult<usize> {
    let pool = ctx.app_sqlite()?.clone();
    let mut fired = 0;
    for s in list(ctx).await? {
        match decide(&s, now) {
            Action::Wait => {}
            Action::Skip => set_last(&pool, &s.id, now, None).await?,
            Action::Fire => {
                // 같은 예약의 이전 회차가 아직 돌면 건너뛴다
                let sid = s.id.clone();
                let live: i64 = pool
                    .read(move |c| {
                        scalar(
                            c,
                            "SELECT count(*) FROM runs WHERE schedule_id = ?1 AND deleted_at IS NULL AND state IN ('queued','planning','working','waiting')",
                            [&sid],
                        )
                    })
                    .await?;
                let existing = match &s.task_id {
                    Some(t) if live == 0 => match tasks::get(&pool, t).await {
                        Ok(task) => Some(task),
                        Err(AppError::NotFound(_)) => None,
                        Err(e) => return Err(e),
                    },
                    _ => None,
                };
                set_last(&pool, &s.id, now, (live == 0).then(|| now.date_naive())).await?;
                if live > 0 {
                    continue;
                }
                let task_id = match existing {
                    Some(t) => {
                        if !t.is_open() {
                            tting_task_manager_app::finish::move_to(&pool, &t.id, "todo").await?;
                        }
                        t.id
                    }
                    _ => {
                        let (sid, title) = (s.id.clone(), s.title.clone());
                        let ws = ctx.config().default_workspace().to_string();
                        pool.write(move |tx| {
                            let t = tasks::insert(
                                tx,
                                NewTask {
                                    title,
                                    workspace: Some(ws),
                                    source: Some("agent".into()),
                                    meta: Some(json!({"schedule_id": sid})),
                                    ..Default::default()
                                },
                            )?;
                            exec(
                                tx,
                                "UPDATE run_schedules SET task_id = ?2 WHERE id = ?1",
                                params![sid, t.id],
                            )?;
                            Ok(t.id)
                        })
                        .await?
                    }
                };
                service(ctx)
                    .request(NewRun {
                        task_id,
                        note: s.note.clone().unwrap_or_else(|| s.title.clone()),
                        role: s.role.clone().filter(|r| ctx.config().role_enabled(r)),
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
            recur: Recur::Weekly {
                weekdays,
                at_minute,
            },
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
        every.recur = Recur::Every { minutes: 30 };
        every.last_at = Some(t(8, 40));
        assert_eq!(decide(&every, t(9, 9)), Action::Wait);
        assert_eq!(decide(&every, t(9, 10)), Action::Fire);
        assert_eq!(every.view()["recur"]["kind"], "every");
        assert_eq!(every.view()["next_at"], json!(t(9, 10)));
    }
}
