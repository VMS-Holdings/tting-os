//! TNG-5521 이전 자료를 workspace 없는 모양으로 한 번 옮긴다: 설정의 `workspaces` → `projects`,
//! `~/.tting/workspace/{ws}/project/{p}` → `~/.tting/project/{p}`, 자료의 project 참조 `'{ws}/{p}'` → `p`.
//! 옮길 것이 없으면 아무것도 하지 않으니 켤 때마다 불러도 된다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tting_os_base::AppResult;
use tting_os_config::{EditOp, FoldedName, Paths, fold_names, projects_op};
use tting_os_db::rusqlite::{Connection, Transaction, params};
use tting_os_db::{all, exec};
use tting_os_runtime::Ctx;

use crate::worktree::git;

/// project 참조를 담은 열.
const PROJECT_COLS: [(&str, &str); 4] = [
    ("items", "project"),
    ("runs", "project"),
    ("chat_sessions", "project"),
    ("window_folders", "project"),
];
/// 절대 경로를 담은 열.
const PATH_COLS: [(&str, &str); 4] = [
    ("runs", "worktree"),
    ("runs", "preview"),
    ("previews", "path"),
    ("chat_sessions", "cwd"),
];

pub async fn fold_workspaces(ctx: &Ctx) -> AppResult<()> {
    let cfg = ctx.config();
    let old_root = ctx.paths.legacy_workspaces_root();
    let refs: Vec<String> = ctx.app_sqlite()?.read(legacy_refs).await?;
    if cfg.workspaces.is_empty() && refs.is_empty() && !old_root.exists() {
        return Ok(());
    }
    let mut taken: BTreeSet<String> = cfg.projects.iter().map(|p| p.name.clone()).collect();
    let mut names: Vec<FoldedName> = cfg.folded.clone();
    let loose: Vec<(String, String)> = refs
        .iter()
        .filter_map(|r| r.split_once('/'))
        .filter(|(w, p)| !names.iter().any(|f| f.workspace == *w && f.from == *p))
        .map(|(w, p)| (w.to_string(), p.to_string()))
        .collect();
    names.extend(fold_names(loose, &mut taken));

    let moved = move_folders(&ctx.paths, &cfg.folded).await;
    if !cfg.workspaces.is_empty() {
        tting_os_config::edit_config_file(
            &ctx.paths,
            None,
            &[projects_op(&cfg.projects), EditOp::delete(&["workspaces"])],
        )?;
        ctx.reload_config()?;
    }
    let (old, new) = (
        old_root.to_string_lossy().to_string(),
        ctx.paths.projects_root().to_string_lossy().to_string(),
    );
    let n = ctx
        .app_sqlite()?
        .write(move |tx| retarget(tx, &names, &moved, &old, &new))
        .await?;
    tracing::info!(tasks = n, "workspaces folded into one project list");
    for s in ["settings", "projects", "tasks", "folders", "chat", "runs"] {
        ctx.events.changed(s);
    }
    Ok(())
}

fn legacy_refs(c: &Connection) -> AppResult<Vec<String>> {
    let mut out = BTreeSet::new();
    for (table, col) in PROJECT_COLS {
        let sql = format!("SELECT DISTINCT {col} FROM {table} WHERE instr({col}, '/') > 0");
        out.extend(all(c, &sql, [], |r| r.get::<_, String>(0))?);
    }
    Ok(out.into_iter().collect())
}

/// 옮긴 폴더: 옛 경로 → 새 경로.
type Moves = Vec<(String, String)>;

/// project 폴더를 새 자리로 옮기고 그 git worktree 연결을 고친다. 설정에 없는 폴더 · 휴지통 · 그 밖의 것도
/// `~/.tting/project/` 아래로 옮기고(이름이 겹치면 `.trash/`), 비게 된 옛 폴더를 지운다.
async fn move_folders(paths: &Paths, folded: &[FoldedName]) -> Moves {
    let old_root = paths.legacy_workspaces_root();
    let new_root = paths.projects_root();
    let mut moves: Moves = Vec::new();
    if !old_root.is_dir() {
        return moves;
    }
    let _ = std::fs::create_dir_all(&new_root);
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
    for f in folded {
        let from = old_root.join(&f.workspace).join("project").join(&f.from);
        let to = paths.project_dir(&f.to);
        if from.is_dir() && !to.exists() && std::fs::rename(&from, &to).is_ok() {
            repair_worktrees(&to).await;
            moves.push((path_str(&from), path_str(&to)));
        }
    }
    let trash = paths.project_trash_dir();
    for ws in dirs(&old_root) {
        let ws_name = file_name(&ws);
        for p in dirs(&ws.join("project")) {
            let to = trash.join(format!("{stamp}-{ws_name}-{}", file_name(&p)));
            if move_into(&p, &to) {
                repair_worktrees(&to).await;
                moves.push((path_str(&p), path_str(&to)));
            }
        }
        for t in entries(&ws.join(".trash")) {
            let name = file_name(&t);
            let to = free(&trash.join(&name), &trash.join(format!("{ws_name}-{name}")));
            if move_into(&t, &to) {
                moves.push((path_str(&t), path_str(&to)));
            }
        }
        let _ = std::fs::remove_dir(ws.join("project"));
        let _ = std::fs::remove_dir(ws.join(".trash"));
        let _ = std::fs::remove_dir(&ws);
    }
    // 남은 것은 project 없는 Run 이 옛 뿌리에 남긴 것이다
    for e in entries(&old_root) {
        let name = file_name(&e);
        let to = free(
            &new_root.join(&name),
            &trash.join(format!("{stamp}-{name}")),
        );
        if move_into(&e, &to) {
            moves.push((path_str(&e), path_str(&to)));
        }
    }
    let _ = std::fs::remove_dir(&old_root);
    moves
}

/// `git/main` 과 `git/runs/*` 를 함께 옮겼으니 서로 가리키는 경로를 새 자리로 고친다.
async fn repair_worktrees(project: &Path) {
    let main = project.join("git").join("main");
    if !main.join(".git").exists() {
        return;
    }
    let runs: Vec<String> = dirs(&project.join("git").join("runs"))
        .iter()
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
    names: &[FoldedName],
    moves: &Moves,
    old_root: &str,
    new_root: &str,
) -> AppResult<usize> {
    let map: BTreeMap<String, &str> = names
        .iter()
        .map(|f| (format!("{}/{}", f.workspace, f.from), f.to.as_str()))
        .collect();
    let ids: Vec<String> = all(
        tx,
        "SELECT id FROM items WHERE instr(project, '/') > 0",
        [],
        |r| r.get(0),
    )?;
    for (from, to) in &map {
        for (table, col) in PROJECT_COLS {
            exec(
                tx,
                &format!("UPDATE {table} SET {col} = ?2 WHERE {col} = ?1"),
                params![from, to],
            )?;
        }
    }
    // 앞선 것부터 바꾼다: 옮긴 폴더 하나하나, 그다음 옛 뿌리 전체
    let mut prefixes: Vec<(String, String)> = moves
        .iter()
        .map(|(a, b)| (format!("{a}/"), format!("{b}/")))
        .collect();
    prefixes.push((format!("{old_root}/"), format!("{new_root}/")));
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
            params![old_root, new_root],
        )?;
    }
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

fn dirs(dir: &Path) -> Vec<PathBuf> {
    entries(dir).into_iter().filter(|p| p.is_dir()).collect()
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

/// 첫째가 비어 있으면 첫째, 아니면 둘째.
fn free(first: &Path, second: &Path) -> PathBuf {
    if first.exists() {
        second.to_path_buf()
    } else {
        first.to_path_buf()
    }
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
