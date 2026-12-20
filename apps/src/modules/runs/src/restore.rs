//! 0.1.69(TNG-5521)가 옮긴 자료를 workspace 모양으로 되돌린다 (TNG-5526): 설정의 `projects` → `workspaces` 의 `default`,
//! `~/.tting/project/{p}` → `~/.tting/workspace/default/project/{p}`, 그 밖의 것 → `~/.tting/workspace/`.
//! project 참조와 workspace 열은 마이그레이션 0023 이 되돌린다. 되돌릴 것이 없으면 아무것도 하지 않는다.

use std::path::{Path, PathBuf};

use tting_os_base::AppResult;
use tting_os_config::{DEFAULT_WORKSPACE, EditOp, Paths, workspaces_op};
use tting_os_db::rusqlite::{Transaction, params};
use tting_os_db::{all, exec};
use tting_os_runtime::Ctx;

use crate::workspace::git;

/// 절대 경로를 담은 열.
const PATH_COLS: [(&str, &str); 4] = [
    ("runs", "worktree"),
    ("runs", "preview"),
    ("previews", "path"),
    ("chat_sessions", "cwd"),
];

/// 옮긴 폴더: 옛 경로 → 새 경로.
type Moves = Vec<(String, String)>;

pub async fn restore_workspaces(ctx: &Ctx) -> AppResult<()> {
    let cfg = ctx.config();
    let from_root = ctx.paths.legacy_projects_root();
    if cfg.projects.is_empty() && !from_root.exists() {
        return Ok(());
    }
    let names: Vec<String> = cfg.projects.iter().map(|p| p.name.clone()).collect();
    let moves = move_folders(&ctx.paths, &names).await;
    if !cfg.projects.is_empty() {
        tting_os_config::edit_config_file(
            &ctx.paths,
            None,
            &[
                workspaces_op(&cfg.workspaces),
                EditOp::delete(&["projects"]),
            ],
        )?;
        ctx.reload_config()?;
    }
    let (from, to) = (path_str(&from_root), path_str(&ctx.paths.workspaces_root()));
    let n = ctx
        .app_sqlite()?
        .write(move |tx| retarget(tx, &moves, &from, &to))
        .await?;
    tracing::info!(tasks = n, "projects moved back under workspaces");
    for s in ["settings", "projects", "tasks", "folders", "chat", "runs"] {
        ctx.events.changed(s);
    }
    Ok(())
}

/// 설정의 project 폴더는 `default` workspace 아래로, 휴지통은 그 workspace 의 `.trash/` 로, 그 밖의 것(project 없는
/// Run 이 남긴 것)은 workspace 뿌리로 옮긴다. 자리가 차 있으면 `default/.trash/` 로 옮기고, 빈 옛 뿌리는 지운다.
async fn move_folders(paths: &Paths, projects: &[String]) -> Moves {
    let from_root = paths.legacy_projects_root();
    let mut moves: Moves = Vec::new();
    if !from_root.is_dir() {
        return moves;
    }
    let trash = paths.workspace_trash_dir(DEFAULT_WORKSPACE);
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    for p in projects {
        let (from, to) = (from_root.join(p), paths.project_dir(DEFAULT_WORKSPACE, p));
        if from.is_dir() && move_into(&from, &to) {
            repair_worktrees(&to).await;
            moves.push((path_str(&from), path_str(&to)));
        }
    }
    for t in entries(&from_root.join(".trash")) {
        let to = trash.join(file_name(&t));
        if move_into(&t, &to) {
            moves.push((path_str(&t), path_str(&to)));
        }
    }
    let _ = std::fs::remove_dir(from_root.join(".trash"));
    for e in entries(&from_root) {
        let name = file_name(&e);
        let to = paths.workspaces_root().join(&name);
        let to = if to.exists() {
            trash.join(format!("{stamp}-{name}"))
        } else {
            to
        };
        if move_into(&e, &to) {
            repair_worktrees(&to).await;
            moves.push((path_str(&e), path_str(&to)));
        }
    }
    let _ = std::fs::remove_dir(&from_root);
    moves
}

/// `git/main` 과 `git/runs/*` 를 함께 옮겼으니 서로 가리키는 경로를 새 자리로 고친다.
async fn repair_worktrees(project: &Path) {
    let main = project.join("git").join("main");
    if !main.join(".git").exists() {
        return;
    }
    let runs: Vec<String> = entries(&project.join("git").join("runs"))
        .iter()
        .filter(|p| p.is_dir())
        .map(|p| path_str(p))
        .collect();
    let mut args = vec!["worktree", "repair"];
    args.extend(runs.iter().map(String::as_str));
    if let Ok((false, out)) = git(&main, &args).await {
        tracing::warn!(path = %main.display(), out, "worktree repair failed");
    }
}

fn retarget(
    tx: &Transaction<'_>,
    moves: &Moves,
    from_root: &str,
    to_root: &str,
) -> AppResult<usize> {
    // 앞선 것부터 바꾼다: 옮긴 폴더 하나하나, 그다음 옛 뿌리 전체
    let prefixes: Vec<(String, String)> = moves
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .chain([(from_root, to_root)])
        .flat_map(|(a, b)| crate::workspaces::under(a, b))
        .collect();
    for (table, col) in PATH_COLS {
        for (from, to) in &prefixes {
            exec(
                tx,
                &format!(
                    "UPDATE {table} SET {col} = ?2 || substr({col}, length(?1) + 1) WHERE substr({col}, 1, length(?1)) = ?1"
                ),
                params![from, to],
            )?;
        }
        exec(
            tx,
            &format!("UPDATE {table} SET {col} = ?2 WHERE {col} = ?1"),
            params![from_root, to_root],
        )?;
    }
    let ids: Vec<String> = all(
        tx,
        "SELECT id FROM items WHERE project IS NOT NULL",
        [],
        |r| r.get(0),
    )?;
    for id in &ids {
        tting_os_app::tasks::touched(tx, id)?;
    }
    Ok(ids.len())
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

fn move_into(from: &Path, to: &Path) -> bool {
    if to.exists() {
        return false;
    }
    if let Some(parent) = to.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        tracing::warn!(path = %parent.display(), error = %e, "cannot make folder");
        return false;
    }
    match std::fs::rename(from, to) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(from = %from.display(), to = %to.display(), error = %e, "cannot move folder");
            false
        }
    }
}
