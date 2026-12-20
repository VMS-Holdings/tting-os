//! workspace 만들기 · 이름 바꾸기 · 지우기. 이름은 `~/.tting/workspace/{이름}/` 폴더와 할 일 · 대화 · 폴더 자료의 workspace 값이 된다.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::{AppError, AppResult, vars};
use tting_task_manager_config::{Config, WorkspaceConfig, valid_name, workspaces_op};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{all, exec, scalar};
use tting_task_manager_runtime::Ctx;

use crate::workspace::git;

const LIVE: &str = "('queued','planning','working','waiting')";

/// 설정에 workspace 가 없으면 할 일이 들어가는 `default` 하나를 목록으로 본다.
fn listed(cfg: &Config) -> Vec<WorkspaceConfig> {
    let list: Vec<WorkspaceConfig> = cfg
        .workspaces
        .iter()
        .filter(|w| !w.name.trim().is_empty())
        .cloned()
        .collect();
    if list.is_empty() {
        return vec![WorkspaceConfig {
            name: cfg.default_workspace().to_string(),
            projects: vec![],
        }];
    }
    list
}

fn checked(name: &str) -> AppResult<String> {
    let n = name.trim();
    if valid_name(n) {
        Ok(n.to_string())
    } else {
        Err(AppError::invalid(format!("invalid name: {name}"))
            .with_key("server.error.invalid_name", vars(&[("name", name)])))
    }
}

fn exists(name: &str) -> AppError {
    AppError::conflict(format!("workspace exists: {name}")).keyed(
        "server.error.workspace_exists",
        "name",
        name,
    )
}

fn unknown(name: &str) -> AppError {
    AppError::not_found(format!("no workspace: {name}")).keyed(
        "server.error.workspace_not_found",
        "name",
        name,
    )
}

fn save(ctx: &Ctx, list: &[WorkspaceConfig]) -> AppResult<()> {
    tting_task_manager_config::edit_config_file(&ctx.paths, None, &[workspaces_op(list)])?;
    ctx.reload_config()?;
    for s in ["settings", "projects", "tasks", "folders", "chat", "runs"] {
        ctx.events.changed(s);
    }
    Ok(())
}

/// 설정에 없는 workspace 를 더한다. 목록에 없으면 그 안의 할 일이 화면에 나오지 않는다.
pub fn ensure_workspaces(ctx: &Ctx, names: &[String]) -> AppResult<()> {
    let mut list = listed(&ctx.config());
    let before = list.len();
    for n in names {
        if valid_name(n) && !list.iter().any(|w| w.name == *n) {
            list.push(WorkspaceConfig {
                name: n.clone(),
                projects: vec![],
            });
        }
    }
    if list.len() == before {
        return Ok(());
    }
    save(ctx, &list)
}

struct Counts {
    tasks: i64,
    chats: i64,
    live_runs: i64,
}

fn counts(c: &Connection, ws: &str, default: &str) -> AppResult<Counts> {
    Ok(Counts {
        tasks: scalar(c, "SELECT count(*) FROM items WHERE workspace = ?1 AND kind = 'task' AND invalid_at IS NULL", [ws])?,
        chats: scalar(
            c,
            "SELECT count(*) FROM chat_sessions s WHERE s.deleted_at IS NULL AND s.kind = 'app'
               AND COALESCE((SELECT i.workspace FROM items i WHERE i.id = s.task_id), s.workspace, ?2) = ?1",
            params![ws, default],
        )?,
        live_runs: scalar(
            c,
            &format!("SELECT count(*) FROM runs r JOIN items i ON i.id = r.task_id WHERE i.workspace = ?1 AND r.state IN {LIVE}"),
            [ws],
        )?,
    })
}

/// 설정 화면의 workspace 목록: 이름 · 폴더 · 할 일 · 대화 · project 수, 지울 수 있는가.
pub(crate) async fn info(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let cfg = ctx.config();
    let list = listed(&cfg);
    let default = cfg.default_workspace().to_string();
    let names: Vec<String> = list.iter().map(|w| w.name.clone()).collect();
    let d = default.clone();
    let stats = ctx
        .app_sqlite()?
        .read(move |c| {
            names
                .iter()
                .map(|n| counts(c, n, &d))
                .collect::<AppResult<Vec<_>>>()
        })
        .await?;
    let only = list.len() == 1;
    let items: Vec<Value> = list
        .iter()
        .zip(stats)
        .map(|(w, n)| {
            json!({
                "name": w.name, "path": ctx.paths.workspace_dir(&w.name), "projects": w.projects.len(),
                "tasks": n.tasks, "chats": n.chats, "live_runs": n.live_runs,
                "empty": !only && w.projects.is_empty() && n.tasks == 0 && n.chats == 0,
            })
        })
        .collect();
    Ok(json!({"items": items, "default": default}))
}

pub(crate) async fn create(ctx: &Arc<Ctx>, name: &str) -> AppResult<Value> {
    let name = checked(name)?;
    let mut list = listed(&ctx.config());
    if list.iter().any(|w| w.name == name) {
        return Err(exists(&name));
    }
    std::fs::create_dir_all(ctx.paths.workspace_dir(&name)).map_err(AppError::internal)?;
    list.push(WorkspaceConfig {
        name: name.clone(),
        projects: vec![],
    });
    save(ctx, &list)?;
    Ok(json!({"name": name}))
}

/// `workspace/project` 로 시작하는 참조 · 그 workspace 폴더 아래 경로를 새 이름으로 바꾸는 SQL 조각.
fn moved(col: &str) -> String {
    format!("{col} = ?2 || substr({col}, length(?1) + 1)")
}

/// 그 workspace 의 할 일 · 대화 · Run · 폴더 자료를 새 이름으로 옮긴다. 할 일은 색인에 다시 넣는다.
fn retarget(
    tx: &Transaction<'_>,
    from: &str,
    to: &str,
    old_dir: &str,
    new_dir: &str,
) -> AppResult<usize> {
    let ids: Vec<String> = all(
        tx,
        "SELECT id FROM items WHERE workspace = ?1",
        [from],
        |r| r.get(0),
    )?;
    let (from_p, to_p) = (format!("{from}/"), format!("{to}/"));
    exec(
        tx,
        "UPDATE items SET workspace = ?2 WHERE workspace = ?1",
        params![from, to],
    )?;
    for (table, col) in [
        ("items", "project"),
        ("runs", "project"),
        ("chat_sessions", "project"),
        ("window_folders", "project"),
    ] {
        let sql = format!(
            "UPDATE {table} SET {} WHERE substr({col}, 1, length(?1)) = ?1",
            moved(col)
        );
        exec(tx, &sql, params![from_p, to_p])?;
    }
    // 자유 대화: 값이 비어 있으면 기본 workspace 의 것이라, 기본 이름이 바뀔 때는 그대로 둬도 따라간다
    exec(
        tx,
        "UPDATE chat_sessions SET workspace = ?2 WHERE workspace = ?1",
        params![from, to],
    )?;
    for table in ["window_folders", "window_folder_kinds", "window_icon_cells"] {
        exec(
            tx,
            &format!("UPDATE {table} SET workspace = ?2 WHERE workspace = ?1"),
            params![from, to],
        )?;
    }
    for (table, col) in [("runs", "worktree"), ("chat_sessions", "cwd")] {
        let sql = format!(
            "UPDATE {table} SET {} WHERE substr({col}, 1, length(?1)) = ?1",
            moved(col)
        );
        for (from, to) in under(old_dir, new_dir) {
            exec(tx, &sql, params![from, to])?;
        }
    }
    for id in &ids {
        tasks::touched(tx, id)?;
    }
    Ok(ids.len())
}

/// 폴더 `from` 아래 경로의 앞부분 → `to` 아래. 저장된 경로의 구분자는 OS 것일 수도 `/` 일 수도 있다.
pub(crate) fn under(from: &str, to: &str) -> Vec<(String, String)> {
    let mut seps = vec!["/"];
    if std::path::MAIN_SEPARATOR_STR != "/" {
        seps.push(std::path::MAIN_SEPARATOR_STR);
    }
    seps.into_iter()
        .map(|s| (format!("{from}{s}"), format!("{to}{s}")))
        .collect()
}

pub(crate) async fn rename(ctx: &Arc<Ctx>, name: &str, to: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let mut list = listed(&cfg);
    let to = checked(to)?;
    let Some(at) = list.iter().position(|w| w.name == name) else {
        return Err(unknown(name));
    };
    if to == name {
        return Ok(json!({"name": to, "tasks": 0}));
    }
    if list.iter().any(|w| w.name == to) {
        return Err(exists(&to));
    }
    let (n, d) = (name.to_string(), cfg.default_workspace().to_string());
    let live = ctx
        .app_sqlite()?
        .read(move |c| counts(c, &n, &d))
        .await?
        .live_runs;
    let preparing = list[at]
        .projects
        .iter()
        .any(|p| crate::projects::status(&ctx.paths, name, p)["state"] == "preparing");
    if live > 0 || preparing {
        return Err(
            AppError::conflict(format!("workspace is in use: {name}")).keyed(
                "server.error.workspace_busy",
                "name",
                name,
            ),
        );
    }
    let (old_dir, new_dir) = (ctx.paths.workspace_dir(name), ctx.paths.workspace_dir(&to));
    if new_dir.exists() {
        return Err(AppError::conflict("workspace folder exists").keyed(
            "server.error.project_folder_exists",
            "path",
            new_dir.to_string_lossy(),
        ));
    }
    if old_dir.exists() {
        std::fs::rename(&old_dir, &new_dir).map_err(AppError::internal)?;
        for p in &list[at].projects {
            let main = ctx.paths.project_git_main(&to, &p.name);
            if main.join(".git").exists() {
                let _ = git(&main, &["worktree", "repair"]).await;
            }
        }
    } else {
        std::fs::create_dir_all(&new_dir).map_err(AppError::internal)?;
    }
    list[at].name = to.clone();
    let (from, next) = (name.to_string(), to.clone());
    let (od, nd) = (
        old_dir.to_string_lossy().to_string(),
        new_dir.to_string_lossy().to_string(),
    );
    let moved = ctx
        .app_sqlite()?
        .write(move |tx| retarget(tx, &from, &next, &od, &nd))
        .await?;
    save(ctx, &list)?;
    Ok(json!({"name": to, "tasks": moved}))
}

/// 비어 있는 workspace 만 지운다 (할 일 · 대화 · project 가 없고, 마지막 하나가 아닐 때).
pub(crate) async fn delete(ctx: &Arc<Ctx>, name: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let mut list = listed(&cfg);
    let Some(at) = list.iter().position(|w| w.name == name) else {
        return Err(unknown(name));
    };
    let (n, d) = (name.to_string(), cfg.default_workspace().to_string());
    let c = ctx.app_sqlite()?.read(move |c| counts(c, &n, &d)).await?;
    if list.len() == 1 || !list[at].projects.is_empty() || c.tasks > 0 || c.chats > 0 {
        return Err(
            AppError::conflict(format!("workspace is not empty: {name}")).keyed(
                "server.error.workspace_not_empty",
                "name",
                name,
            ),
        );
    }
    list.remove(at);
    let n = name.to_string();
    ctx.app_sqlite()?
        .write(move |tx| {
            exec(tx, "DELETE FROM window_icon_cells WHERE workspace = ?1", [&n])?;
            exec(tx, "DELETE FROM window_task_folders WHERE folder_id IN (SELECT id FROM window_folders WHERE workspace = ?1)", [&n])?;
            exec(tx, "UPDATE window_folders SET parent_id = NULL WHERE workspace = ?1", [&n])?;
            exec(tx, "DELETE FROM window_folders WHERE workspace = ?1", [&n])?;
            exec(tx, "DELETE FROM window_folder_kinds WHERE workspace = ?1", [&n])
        })
        .await?;
    // 빈 폴더만 치운다. 무엇이 남아 있으면(.trash 등) 그대로 둔다
    let dir = ctx.paths.workspace_dir(name);
    let _ = std::fs::remove_dir(dir.join("project"));
    let _ = std::fs::remove_dir(&dir);
    save(ctx, &list)?;
    Ok(json!({"ok": true}))
}

#[derive(Deserialize)]
pub(crate) struct NameArgs {
    pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct RenameArgs {
    pub name: String,
    pub to: String,
}
