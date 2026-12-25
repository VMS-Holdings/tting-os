//! 기본 역할이 바뀐 앱을 처음 켤 때 한 번: 지난 기본 역할(`PAST_ROLES`)의 설정과 일정은 이어받은 역할로 옮기고,
//! 지침을 고쳐 둔 것과 새 기본 역할과 이름이 겹친 것은 내 역할로 남긴다.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{BUILTIN_ROLES, Config, EditOp, PAST_ROLES, RoleConfig};
use tting_task_manager_db::{exec, rusqlite::params};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::role_id;

/// 지난 앱에서도 기본 역할이던 이름. 내 역할일 수 없다.
const ALWAYS_BUILTIN: &str = "developer";

pub async fn carry_past_roles(ctx: &Arc<Ctx>) -> AppResult<()> {
    for name in BUILTIN_ROLES.into_iter().filter(|n| *n != ALWAYS_BUILTIN) {
        if let Err(e) = keep_my_role(ctx, name).await {
            tracing::warn!(role = name, error = %e, "my role was not moved to another name");
        }
    }
    hand_over(ctx).await
}

fn edit(ctx: &Ctx, ops: &[EditOp]) -> AppResult<()> {
    if !ops.is_empty() {
        tting_task_manager_config::edit_config_file(&ctx.paths, None, ops)?;
        ctx.reload_config()?;
    }
    Ok(())
}

fn copy_of(ctx: &Ctx, role: &str) -> PathBuf {
    ctx.paths.user_skills_dir().join(role_id(role))
}

/// 내 역할이 갈 새 이름. 지난번에 옮기다 끊겼으면(같은 설정이 두 이름에 있고 지침 폴더는 하나) 그때 고른 이름이다.
fn new_name(ctx: &Ctx, cfg: &Config, name: &str, set: &RoleConfig) -> Option<String> {
    let here = copy_of(ctx, name).is_dir();
    let more = (2..100).map(|n| format!("my-{name}-{n}"));
    std::iter::once(format!("my-{name}"))
        .chain(more)
        .find(|own| {
            let there = copy_of(ctx, own).exists();
            match cfg.roles.get(own) {
                Some(moved) => moved == set && here != there,
                None => here && !there,
            }
        })
}

/// 앱은 기본 역할에 `title` 을 적지 않는다: 이름과 지침이 있으면 지난 앱에서 만든 내 역할이다.
async fn keep_my_role(ctx: &Arc<Ctx>, name: &'static str) -> AppResult<()> {
    let cfg = ctx.config();
    let Some(set) = cfg.roles.get(name).filter(|r| !r.title.is_empty()) else {
        return Ok(());
    };
    let Some(own) = new_name(ctx, &cfg, name, set) else {
        return Ok(());
    };
    let value = serde_yaml::to_value(set).map_err(AppError::internal)?;
    edit(ctx, &[EditOp::set(&["roles", &own], value)])?;
    let to = own.clone();
    ctx.app_sqlite()?
        .write(move |tx| {
            for sql in [
                "UPDATE runs SET role = ?2 WHERE role = ?1",
                "UPDATE run_schedules SET role = ?2 WHERE role = ?1",
                "UPDATE OR REPLACE lab_benches SET id = 'role:' || ?2 WHERE id = 'role:' || ?1",
                "UPDATE OR REPLACE lab_runs SET bench = 'role:' || ?2 WHERE bench = 'role:' || ?1",
            ] {
                exec(tx, sql, params![name, to])?;
            }
            Ok(())
        })
        .await?;
    if copy_of(ctx, name).is_dir() {
        std::fs::rename(copy_of(ctx, name), copy_of(ctx, &own)).map_err(AppError::internal)?;
        ctx.skills.reload();
    }
    edit(ctx, &[EditOp::delete(&["roles", name])])?;
    tracing::info!(from = name, to = %own, "my role kept under another name");
    Ok(())
}

/// 지난 앱은 역할 폴더의 `preview.md` 를 지침 뒤에 붙여 모델에 주었다.
fn join_preview(ctx: &Ctx, id: &str) -> AppResult<()> {
    let file = ctx.paths.user_skills_dir().join(id).join("preview.md");
    let Ok(preview) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    let rules = ctx.skills.get().section(id, "rules").map(String::from);
    let preview = preview.trim().lines().map(|l| match l.strip_prefix("## ") {
        Some(title) => format!("### {title}"),
        None => l.to_string(),
    });
    let rules = rules
        .into_iter()
        .chain(preview)
        .collect::<Vec<_>>()
        .join("\n");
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
