//! 대화가 글로 적은 상대 경로(`src/app.ts`)가 가리키는 파일.
//!
//! 대화의 폴더는 대개 보관함이고 일은 `cd` 로 옮겨 간 저장소에서 하므로, 이 대화가 일한 폴더를 그 글에 가까운 것부터 본다.
//! 1. 그 폴더와, git 저장소 안이면 뿌리까지의 윗 폴더
//! 2. 대화의 폴더
//! 3. 저장소에서 끝이 같은 파일이 하나뿐일 때 그 파일 (`screens/today.tsx` 처럼 앞을 줄여 쓴 것)
//!
//! 있는 파일만 답한다. 끝이 같은 파일이 여럿이면 고르지 않는다.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::Connection;
use tting_task_manager_db::{RowExt, all};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

use crate::command_files::{Ran, place};
use crate::made_files::tool_path;
use crate::store;

/// 한 번에 찾는 경로 · 보는 폴더의 수
const PATHS_MAX: usize = 300;
const DIRS_MAX: usize = 30;
const PATH_LEN_MAX: usize = 1024;

#[derive(Deserialize)]
struct Written {
    /// 이 경로를 적은 메시지. 없으면(Run 의 결과) 마지막에 일한 폴더부터 본다
    seq: Option<i64>,
    path: String,
}

#[derive(Deserialize)]
struct FindArgs {
    session: String,
    paths: Vec<Written>,
}

/// 도구가 일한 폴더를 차례대로: 명령의 `cd`, 읽고 쓴 파일의 폴더.
fn worked_in(c: &Connection, session: &str, cwd: &Path) -> AppResult<Vec<(i64, PathBuf)>> {
    let rows: Vec<(i64, Option<String>, Value)> = all(
        c,
        "SELECT seq, text, meta -> '$.tool' AS tool FROM chat_messages
         WHERE session_id = ?1 AND role = 'tool' AND meta -> '$.tool' IS NOT NULL ORDER BY seq",
        [session],
        |r| Ok((r.get("seq")?, r.get("text")?, r.json("tool")?)),
    )?;
    let mut at = cwd.to_path_buf();
    let mut out = Vec::new();
    for (seq, text, tool) in rows {
        let name = tool["name"].as_str().unwrap_or_default();
        if let Some(ran) = Ran::replay(name, text.as_deref(), &tool["input"], cwd, &mut at) {
            out.extend(ran.dirs().iter().map(|d| (seq, d.clone())));
        } else if let Some(p) = tool_path(name, text.as_deref(), &tool["input"]).map(PathBuf::from)
            && p.is_absolute()
            && let Some(dir) = p.parent()
        {
            out.push((seq, dir.to_path_buf()));
        }
    }
    out.retain(|(_, d)| d != cwd);
    Ok(out)
}

/// 그 글보다 먼저 일한 폴더를 가까운 것부터, 다음은 나중에 일한 폴더.
fn nearest(worked: &[(i64, PathBuf)], seq: Option<i64>) -> impl Iterator<Item = &Path> {
    let split = seq.map_or(worked.len(), |s| worked.partition_point(|(w, _)| *w < s));
    let (before, after) = worked.split_at(split);
    let mut seen = HashSet::new();
    (before.iter().rev().chain(after))
        .map(|(_, d)| d.as_path())
        .filter(move |d| seen.insert(*d))
}

/// 폴더에 이어 붙일 수 있는 상대 경로인가 (`/…` · `~/…` · `//서버` 는 아니다).
/// `:` 는 어디에 있어도 받지 않는다: Windows 는 `x/C:/a` 를 이어 붙이다 `C:` 에서 앞을 버리고 그 드라이브로 옮긴다.
fn relative(p: &str) -> bool {
    let parts = |c: Component| {
        matches!(
            c,
            Component::Normal(_) | Component::CurDir | Component::ParentDir
        )
    };
    !p.is_empty()
        && p.len() <= PATH_LEN_MAX
        && !p.starts_with(['~', '\\'])
        && !p.contains(['\0', ':'])
        && Path::new(p).components().all(parts)
}

/// 한 요청 동안 폴더와 저장소를 한 번씩만 읽는다.
#[derive(Default)]
struct Finder {
    levels: HashMap<PathBuf, Vec<PathBuf>>,
    tracked: HashMap<PathBuf, Vec<String>>,
}

impl Finder {
    /// 이 폴더와, git 저장소 안이면 뿌리까지의 윗 폴더. 없어진 폴더는 비어 있다.
    fn levels(&mut self, dir: &Path) -> &[PathBuf] {
        self.levels.entry(dir.to_path_buf()).or_insert_with(|| {
            if !dir.is_dir() {
                return Vec::new();
            }
            let up: Vec<_> = dir.ancestors().map(Path::to_path_buf).collect();
            match up.iter().position(|d| is_repo(d)) {
                Some(root) => up[..=root].to_vec(),
                None => vec![dir.to_path_buf()],
            }
        })
    }

    fn ending_with(&mut self, root: &Path, path: &str) -> Vec<PathBuf> {
        let tail = format!("/{path}");
        self.tracked
            .entry(root.to_path_buf())
            .or_insert_with(|| tracked(root))
            .iter()
            .filter(|f| f.ends_with(&tail))
            .map(|f| place(f, root))
            .collect()
    }

    fn find(&mut self, path: &str, dirs: &[&Path], cwd: &Path) -> Option<PathBuf> {
        // `./` · `../` 는 어느 폴더에서 본 것인지 분명히 적은 것이라 윗 폴더 · 끝 맞추기로 넓히지 않는다
        let pinned = path.starts_with("./") || path.starts_with("../");
        for dir in dirs.iter().chain([&cwd]) {
            let near = if pinned { 1 } else { usize::MAX };
            let mut found = self.levels(dir).iter().take(near).map(|d| place(path, d));
            if let Some(p) = found.find(|p| p.is_file()) {
                return Some(p);
            }
        }
        if pinned {
            return None;
        }
        let mut seen = HashSet::new();
        for dir in dirs.iter().chain([&cwd]) {
            let Some(root) = self.levels(dir).last().filter(|d| is_repo(d)).cloned() else {
                continue;
            };
            if !seen.insert(root.clone()) {
                continue;
            }
            let mut same = self.ending_with(&root, path);
            if !same.is_empty() {
                return same.pop().filter(|p| same.is_empty() && p.is_file());
            }
        }
        None
    }
}

/// worktree 는 `.git` 이 파일이다.
fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

fn tracked(root: &Path) -> Vec<String> {
    let mut cmd = Command::new(tting_task_manager_platform::resolve_bin("git"));
    tting_task_manager_platform::prepare_command(&mut cmd);
    // 저장소 설정의 fsmonitor 는 명령을 돌릴 수 있다
    let out = cmd
        .arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false", "ls-files", "-z"])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .split_terminator('\0')
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

async fn find(ctx: &Arc<Ctx>, a: FindArgs) -> AppResult<Value> {
    let db = ctx.app_sqlite()?;
    let s = store::get(db, &a.session).await?;
    let cwd = s
        .cwd
        .map_or_else(|| ctx.paths.workspaces_root(), PathBuf::from);
    let (session, dir) = (a.session, cwd.clone());
    let worked = db.read(move |c| worked_in(c, &session, &dir)).await?;
    let items = tokio::task::spawn_blocking(move || {
        let mut finder = Finder::default();
        let mut items = Vec::new();
        for w in a.paths.iter().take(PATHS_MAX).filter(|w| relative(&w.path)) {
            let dirs: Vec<&Path> = nearest(&worked, w.seq)
                .filter(|d| !finder.levels(d).is_empty())
                .take(DIRS_MAX)
                .collect();
            if let Some(file) = finder.find(&w.path, &dirs, &cwd) {
                items.push(json!({ "seq": w.seq, "path": w.path, "file": file }));
            }
        }
        items
    })
    .await
    .map_err(AppError::internal)?;
    Ok(json!({ "items": items }))
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "chat.find_files", |c, a: FindArgs| async move {
        find(&c, a).await
    });
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn earlier_work_comes_first_nearest_to_the_message() {
        let w = |s: i64, d: &str| (s, PathBuf::from(d));
        let worked = [w(1, "a"), w(3, "b"), w(5, "a"), w(7, "c")];
        let at = |seq| {
            nearest(&worked, seq)
                .map(|d| d.to_str().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(at(Some(4)), ["b", "a", "c"]);
        assert_eq!(at(Some(6)), ["a", "b", "c"]);
        assert_eq!(at(Some(0)), ["a", "b", "c"]);
        assert_eq!(at(None), ["c", "a", "b"]);
    }

    proptest! {
        /// 불변식: 받아들인 경로는 `..` 이 없으면 늘 그 폴더 안이다. 절대 경로 · 서버 · 드라이브로 갈아탈 수 없다.
        #[test]
        fn an_accepted_path_stays_under_its_folder(p in r"[a-zA-Z가-힣:~/\\. -]{0,24}") {
            let dir = std::env::temp_dir();
            if relative(&p) && !Path::new(&p).components().any(|c| c == Component::ParentDir) {
                prop_assert!(place(&p, &dir).starts_with(&dir), "{p}");
            }
        }

        /// 왕복 · 멱등: 폴더 아래 파일을 상대로 적으면 그 파일이 나오고, 다시 물어도 같다.
        #[test]
        fn a_file_written_relative_to_its_folder_is_found(segs in prop::collection::vec("[a-z가-힣]{1,6}", 1..4)) {
            let tmp = tempfile::tempdir().unwrap();
            let rel = format!("{}/f.ts", segs.join("/"));
            let file = tmp.path().join(&rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            let none = tmp.path().join("no-such-folder");
            let mut finder = Finder::default();
            for _ in 0..2 {
                prop_assert_eq!(finder.find(&rel, &[tmp.path()], &none), Some(file.clone()));
                prop_assert_eq!(finder.find(&format!("./{rel}"), &[tmp.path()], &none), Some(file.clone()));
            }
        }
    }
}
