//! 기본 역할이 바뀐 앱을 처음 켤 때 한 번: 지난 기본 역할(`PAST_ROLES`)의 설정과 일정은 이어받은 역할로 옮기고,
//! 지침을 고쳐 둔 것과 새 기본 역할과 이름이 겹친 것은 내 역할로 남긴다.

use std::collections::BTreeMap;
use std::sync::Arc;

use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{BUILTIN_ROLES, Config, EditOp, PAST_ROLES};
use tting_task_manager_db::{exec, rusqlite::params};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::role_id;

/// 지난 앱에서도 기본 역할이던 이름. 내 역할일 수 없다.
const ALWAYS_BUILTIN: &str = "developer";

pub async fn carry_past_roles(ctx: &Arc<Ctx>) -> AppResult<()> {
    keep_my_roles(ctx).await?;
    hand_over(ctx).await
}

fn edit(ctx: &Ctx, ops: &[EditOp]) -> AppResult<()> {
    if !ops.is_empty() {
        tting_task_manager_config::edit_config_file(&ctx.paths, None, ops)?;
        ctx.reload_config()?;
    }
    Ok(())
}

fn free_name(cfg: &Config, name: &str) -> String {
    let more = (2..).map(|n| format!("my-{name}-{n}"));
    std::iter::once(format!("my-{name}"))
        .chain(more)
        .find(|n| !cfg.roles.contains_key(n))
        .unwrap_or_default()
}

/// 앱은 기본 역할에 `title` 을 적지 않는다: 이름과 지침이 있으면 지난 앱에서 만든 내 역할이다.
async fn keep_my_roles(ctx: &Arc<Ctx>) -> AppResult<()> {
    for name in BUILTIN_ROLES {
        let cfg = ctx.config();
        let Some(set) = cfg.roles.get(name) else {
            continue;
        };
        let mine = !set.title.is_empty() && ctx.skills.get().has_user_copy(&role_id(name));
        if name == ALWAYS_BUILTIN || !mine {
            continue;
        }
        let own = free_name(&cfg, name);
        let to = own.clone();
        ctx.app_sqlite()?
            .write(move |tx| {
                for sql in [
                    "UPDATE runs SET role = ?2 WHERE role = ?1",
                    "UPDATE run_schedules SET role = ?2 WHERE role = ?1",
                    "UPDATE lab_benches SET id = 'role:' || ?2 WHERE id = 'role:' || ?1",
                    "UPDATE lab_runs SET bench = 'role:' || ?2 WHERE bench = 'role:' || ?1",
                ] {
                    exec(tx, sql, params![name, to])?;
                }
                Ok(())
            })
            .await?;
        let dir = |n: &str| ctx.paths.user_skills_dir().join(role_id(n));
        if dir(name).is_dir() && !dir(&own).exists() {
            std::fs::rename(dir(name), dir(&own)).map_err(AppError::internal)?;
            ctx.skills.reload();
        }
        let set = serde_yaml::to_value(set).map_err(AppError::internal)?;
        let ops = [
            EditOp::set(&["roles", &own], set),
            EditOp::delete(&["roles", name]),
        ];
        edit(ctx, &ops)?;
        tracing::info!(from = name, to = %own, "my role kept under another name");
    }
    Ok(())
}

/// 지난 앱은 역할 폴더의 `preview.md` 를 지침 뒤에 붙여 모델에 주었다.
fn join_preview(ctx: &Ctx, id: &str) -> AppResult<()> {
    let file = ctx.paths.user_skills_dir().join(id).join("preview.md");
    let Ok(preview) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    let rules = ctx.skills.get().section(id, "rules").map(String::from);
    let rules = format!("{}\n{}", rules.unwrap_or_default(), preview.trim());
    let sections = BTreeMap::from([("rules".to_string(), rules)]);
    ctx.skills.write_user(id, &sections, None)?;
    std::fs::remove_file(&file).map_err(AppError::internal)
}

async fn hand_over(ctx: &Arc<Ctx>) -> AppResult<()> {
    let cfg = ctx.config();
    let mut ops = Vec::new();
    let mut moved = Vec::new();
    for (past, now) in PAST_ROLES {
        let id = role_id(past);
        let edited = ctx.skills.get().has_user_copy(&id);
        let set = cfg.roles.get(past);
        if set.is_some_and(|s| !s.title.is_empty()) {
            continue;
        }
        if edited {
            join_preview(ctx, &id)?;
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
    edit(ctx, &ops)?;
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
