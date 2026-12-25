//! 지난 기본 역할(`PAST_ROLES`)에 남은 설정과 일정을 이어받은 역할로 옮긴다. 지침을 고쳐 둔 역할은 내 역할로 남긴다.

use std::sync::Arc;

use tting_task_manager_base::AppResult;
use tting_task_manager_config::{EditOp, PAST_ROLES};
use tting_task_manager_db::{exec, rusqlite::params};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::role_id;

pub async fn carry_past_roles(ctx: &Arc<Ctx>) -> AppResult<()> {
    let cfg = ctx.config();
    let mut ops = Vec::new();
    let mut moved = Vec::new();
    for (past, now) in PAST_ROLES {
        let edited = ctx.skills.get().has_user_copy(&role_id(past));
        let set = cfg.roles.get(past);
        if set.is_some_and(|s| !s.title.is_empty()) {
            continue;
        }
        if edited {
            ops.push(EditOp::set(&["roles", past, "title"], past));
            continue;
        }
        moved.push((past, now));
        let Some(set) = set else { continue };
        let kept = cfg.roles.get(now).cloned().unwrap_or_default();
        for (key, old, new) in [
            ("model", &set.model, &kept.model),
            ("effort", &set.effort, &kept.effort),
        ] {
            if !old.is_empty() && new.is_empty() {
                ops.push(EditOp::set(&["roles", now, key], old.as_str()));
            }
        }
        ops.push(EditOp::delete(&["roles", past]));
    }
    if !ops.is_empty() {
        tting_task_manager_config::edit_config_file(&ctx.paths, None, &ops)?;
        ctx.reload_config()?;
    }
    ctx.app_sqlite()?
        .write(move |tx| {
            for (past, now) in moved {
                exec(
                    tx,
                    "UPDATE run_schedules SET role = ?2 WHERE role = ?1",
                    params![past, now],
                )?;
            }
            Ok(())
        })
        .await
}
