//! 예전 자리(vault 마다 `note/`)의 페이지를 Note 뿌리로 옮겨 온다. 원본은 `note.moved` 로 이름만 바꿔 남긴다.
//! 복사본은 뿌리의 `.from-vault/<vault>/` 에 먼저 만든다: 원본 이름이 그대로면 복사부터 다시, 바뀌었으면 남은 복사본만 옮긴다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_vault::index_json;

use crate::pages::{self, DELETED_FILE, TRASH_DIR};

const OLD_DIR: &str = "note";
const MOVED_DIR: &str = "note.moved";
const STAGING: &str = ".from-vault";

/// 옮기기를 해 본 Note 뿌리. 프로세스마다 한 번, 끝날 때까지 다른 Note 호출은 기다린다.
static TRIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub(crate) fn once(ctx: &Ctx) {
    let root = ctx.paths.note_root();
    let mut tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    if tried.contains(&root) {
        return;
    }
    tried.push(root.clone());
    match run(ctx, &root) {
        Ok(0) => {}
        Ok(n) => {
            tracing::info!(moved = n, "note pages moved out of vaults");
            ctx.events.changed("note");
        }
        Err(e) => tracing::warn!(error = %e, "note pages left in vaults"),
    }
}

/// 기본 vault 먼저 옮겨, 이름이 겹치면 그쪽 페이지가 원래 이름을 갖는다.
fn run(ctx: &Ctx, root: &Path) -> AppResult<usize> {
    let cfg = ctx.config();
    let default = cfg.default_vault();
    let mut names: Vec<&str> = cfg.vaults.keys().map(String::as_str).collect();
    names.sort_by_key(|n| Some(*n) != default);
    let staging = root.join(STAGING);
    let mut moved = 0;
    for name in names {
        moved += vault(&ctx.paths.vault_dir(name), &staging.join(name), root)?;
    }
    remove_dir_if_empty(&staging);
    Ok(moved)
}

/// 옮긴 페이지(하위 포함) · 휴지통 항목 수.
pub(crate) fn vault(vdir: &Path, staged: &Path, root: &Path) -> AppResult<usize> {
    let old = vdir.join(OLD_DIR);
    if old.is_dir() {
        if staged.exists() {
            std::fs::remove_dir_all(staged).map_err(AppError::internal)?;
        }
        copy_dir(&old, staged).map_err(AppError::internal)?;
        let moved = pages::unique_child(vdir, MOVED_DIR);
        std::fs::rename(&old, vdir.join(moved)).map_err(AppError::internal)?;
        drop_category(vdir)?;
    }
    if !staged.is_dir() {
        return Ok(0);
    }
    let n = place(staged, root)?;
    std::fs::remove_dir_all(staged).map_err(AppError::internal)?;
    Ok(n)
}

/// 맨 위 페이지는 뿌리 맨 끝에 붙이고(이름이 겹치면 `-2` …), 휴지통 항목은 뿌리 휴지통으로.
fn place(staged: &Path, root: &Path) -> AppResult<usize> {
    std::fs::create_dir_all(root).map_err(AppError::internal)?;
    let first = pages::next_order(root)?;
    let mut renamed = HashMap::new();
    let mut n = 0;
    for ((name, _, dir), order) in pages::children(staged)?.into_iter().zip(first..) {
        let to = pages::unique_child(root, &name);
        let dest = root.join(&to);
        std::fs::rename(&dir, &dest).map_err(AppError::internal)?;
        let f = pages::read_page(&dest)?;
        let mut front = f.front;
        pages::set(&mut front, "order", order);
        pages::write_page(&dest, &front, &f.body)?;
        n += 1 + pages::count_pages(&dest);
        if to != name {
            renamed.insert(name, to);
        }
    }
    let trash = root.join(TRASH_DIR);
    for e in std::fs::read_dir(staged.join(TRASH_DIR))
        .into_iter()
        .flatten()
        .flatten()
    {
        let id = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_dir() || !pages::valid_segment(&id) {
            continue;
        }
        std::fs::create_dir_all(&trash).map_err(AppError::internal)?;
        let deleted = pages::deleted_of(&e.path(), &id);
        let dest = trash.join(pages::unique_child(&trash, &id));
        std::fs::rename(e.path(), &dest).map_err(AppError::internal)?;
        if let Some(mut d) = deleted {
            d.path = under_renamed(&d.path, &renamed);
            let raw = serde_json::to_vec(&d).map_err(AppError::internal)?;
            std::fs::write(dest.join(DELETED_FILE), raw).map_err(AppError::internal)?;
        }
        n += 1;
    }
    Ok(n)
}

/// 지운 하위 페이지가 이름이 바뀐 부모 아래로 되살아나게 경로 맨 앞을 바꾼다.
fn under_renamed(path: &str, renamed: &HashMap<String, String>) -> String {
    match path.split_once('/') {
        Some((top, rest)) if renamed.contains_key(top) => format!("{}/{rest}", renamed[top]),
        _ => path.to_string(),
    }
}

fn drop_category(vdir: &Path) -> AppResult<()> {
    let mut idx = index_json::read_index(vdir);
    let dropped = match idx.get_mut("categories").and_then(Value::as_array_mut) {
        Some(cats) => {
            let before = cats.len();
            cats.retain(|c| c.get("id").and_then(Value::as_str) != Some(OLD_DIR));
            cats.len() != before
        }
        None => false,
    };
    if dropped {
        index_json::write_json(&vdir.join("index.json"), &Value::Object(idx))
            .map_err(AppError::internal)?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let ty = e.file_type()?;
        let dest = to.join(e.file_name());
        if ty.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else if ty.is_file() {
            std::fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

fn remove_dir_if_empty(dir: &Path) {
    if std::fs::read_dir(dir).is_ok_and(|mut rd| rd.next().is_none())
        && let Err(e) = std::fs::remove_dir(dir)
    {
        tracing::debug!(error = %e, dir = %dir.display(), "staging folder kept");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(dir: &Path, title: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("page.md"), format!("---\ntitle: {title}\n---\n")).unwrap();
    }

    #[test]
    fn resumes_after_old_folder_was_renamed() {
        let t = tempfile::tempdir().unwrap();
        let (vdir, root) = (t.path().join("vault/work"), t.path().join("note"));
        let staged = root.join(STAGING).join("work");
        page(&staged.join("left"), "Left");
        std::fs::create_dir_all(vdir.join(MOVED_DIR)).unwrap();

        assert_eq!(vault(&vdir, &staged, &root).unwrap(), 1);
        assert!(root.join("left/page.md").is_file());
        assert!(!staged.exists());
    }

    #[test]
    fn copies_again_when_old_folder_is_still_there() {
        let t = tempfile::tempdir().unwrap();
        let (vdir, root) = (t.path().join("vault/work"), t.path().join("note"));
        let staged = root.join(STAGING).join("work");
        page(&vdir.join("note/plan"), "Plan");
        page(&staged.join("half"), "Half copied");

        assert_eq!(vault(&vdir, &staged, &root).unwrap(), 1);
        assert!(root.join("plan/page.md").is_file());
        assert!(!root.join("half").exists());
        assert!(vdir.join("note.moved/plan/page.md").is_file());
        assert!(!vdir.join("note").exists());
    }

    #[test]
    fn deleted_children_follow_renamed_parent() {
        let renamed = HashMap::from([("plan".to_string(), "plan-2".to_string())]);
        assert_eq!(under_renamed("plan/q1", &renamed), "plan-2/q1");
        assert_eq!(under_renamed("plan", &renamed), "plan");
        assert_eq!(under_renamed("other/q1", &renamed), "other/q1");
    }
}
