//! project 만들기 · 이름 바꾸기 · 지우기와, 할 일의 Run 이 일할 곳(폴더 · 브랜치).
//! git 이 있는 project 는 Run 마다 `git/runs/{id}` worktree 에서, 없는 project 는 `files/` 에서 돈다.
//! 내준 폴더에 이은 project(`link`)는 사본 없이 그 폴더에서 바로 돈다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_app::tasks::{self, Item};
use tting_os_base::refs::parse_ref;
use tting_os_base::{AppError, AppResult, vars};
use tting_os_config::{
    Config, GitSource, Paths, ProjectConfig, WorkspaceConfig, valid_name, workspaces_op,
};
use tting_os_db::rusqlite::params;
use tting_os_db::{all, exec, scalar};
use tting_os_runtime::Ctx;

use crate::Run;
use crate::workspace::{self, git, short_id};

const SCOPE: &str = "projects";
const TRASH_STAMP: &str = "%Y%m%dT%H%M%S";
const DELETED_FILE: &str = ".deleted.json";

#[derive(Debug, Clone)]
struct Prep {
    /// `preparing` · `failed`
    state: &'static str,
    error: Option<String>,
}

/// 받는 중 · 복사하는 중인 project (셋업 폴더 + project 참조). 끝나면 지운다.
static PREP: LazyLock<Mutex<HashMap<String, Prep>>> = LazyLock::new(Default::default);

fn prep_key(paths: &Paths, project: &str) -> String {
    format!("{}\0{project}", paths.home.display())
}

fn prep_of(paths: &Paths, project: &str) -> Option<Prep> {
    PREP.lock()
        .expect("prep lock")
        .get(&prep_key(paths, project))
        .cloned()
}

fn set_prep(paths: &Paths, project: &str, p: Option<Prep>) {
    let mut all = PREP.lock().expect("prep lock");
    match p {
        Some(p) => all.insert(prep_key(paths, project), p),
        None => all.remove(&prep_key(paths, project)),
    };
}

fn has_git(paths: &Paths, ws: &str, p: &str) -> bool {
    paths.project_git_main(ws, p).join(".git").exists()
}

fn git_url(p: &ProjectConfig) -> Option<&str> {
    p.git
        .as_ref()
        .map(|g| g.url.trim())
        .filter(|u| !u.is_empty())
}

/// `projects.list` 의 project 한 줄에 붙는 상태.
pub(crate) fn status(paths: &Paths, ws: &str, p: &ProjectConfig) -> Value {
    if let Some(link) = p.link.as_deref() {
        let state = if Path::new(link).is_dir() {
            "ready"
        } else {
            "missing"
        };
        return json!({"kind": "files", "state": state, "error": null, "work_dir": link, "linked": true});
    }
    let project = format!("{ws}/{}", p.name);
    let git = has_git(paths, ws, &p.name);
    let kind = if git || git_url(p).is_some() {
        "git"
    } else {
        "files"
    };
    let work_dir = if kind == "git" {
        paths.project_dir(ws, &p.name).join("git")
    } else {
        paths.project_files_dir(ws, &p.name)
    };
    let prep = prep_of(paths, &project);
    let state = match &prep {
        Some(x) => x.state,
        None if kind == "git" && !git => "missing",
        None => "ready",
    };
    json!({"kind": kind, "state": state, "error": prep.and_then(|x| x.error), "work_dir": work_dir})
}

fn name_error(name: &str) -> AppError {
    AppError::invalid(format!("invalid name: {name}"))
        .with_key("server.error.invalid_name", vars(&[("name", name)]))
}

fn checked(name: &str) -> AppResult<String> {
    let n = name.trim();
    if valid_name(n) {
        Ok(n.to_string())
    } else {
        Err(name_error(name))
    }
}

fn unknown(project: &str) -> AppError {
    AppError::not_found(format!("project is not in config.yml: {project}")).keyed(
        "server.error.project_not_configured",
        "project",
        project,
    )
}

fn save_workspaces(ctx: &Ctx, list: &[WorkspaceConfig]) -> AppResult<()> {
    tting_os_config::edit_config_file(&ctx.paths, None, &[workspaces_op(list)])?;
    ctx.reload_config()?;
    ctx.events.changed(SCOPE);
    ctx.events.changed("settings");
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct CreateArgs {
    workspace: Option<String>,
    name: String,
    /// `git`(주소로 받기) · `folder`(이 컴퓨터의 폴더 가져오기) · `link`(내준 폴더에서 제자리로) · `empty`
    source: String,
    url: Option<String>,
    branch: Option<String>,
    path: Option<String>,
}

enum Work {
    Clone { url: String, branch: Option<String> },
    Copy(PathBuf),
    Link(PathBuf),
    Empty,
}

/// 내준 폴더이거나 그 아래인가.
fn shared(cfg: &Config, dir: &Path) -> bool {
    cfg.folders.iter().any(|f| dir.starts_with(&f.path))
}

fn plan(paths: &Paths, cfg: &Config, a: &CreateArgs) -> AppResult<(Option<GitSource>, Work)> {
    let text = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    match a.source.as_str() {
        "git" => {
            let url = text(&a.url).ok_or_else(|| {
                AppError::invalid("git url is empty")
                    .with_key("server.error.project_url_empty", Default::default())
            })?;
            let branch = text(&a.branch);
            if let Some(b) = &branch {
                crate::rules::check_branch(b)?;
            }
            Ok((
                Some(GitSource {
                    url: url.clone(),
                    branch: branch.clone(),
                }),
                Work::Clone { url, branch },
            ))
        }
        "folder" => {
            let from = text(&a.path)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir());
            let from = from
                .and_then(|p| tting_os_platform::canonicalize(&p).ok())
                .ok_or_else(|| {
                    AppError::invalid("folder not found").keyed(
                        "server.error.project_folder_missing",
                        "path",
                        a.path.clone().unwrap_or_default(),
                    )
                })?;
            let home =
                tting_os_platform::canonicalize(&paths.home).unwrap_or_else(|_| paths.home.clone());
            if from.starts_with(&home) || home.starts_with(&from) {
                return Err(AppError::invalid("folder holds the setup folder").keyed(
                    "server.error.project_folder_inside",
                    "path",
                    from.to_string_lossy(),
                ));
            }
            if from.join(".git").exists() {
                let url = from.to_string_lossy().to_string();
                return Ok((
                    Some(GitSource {
                        url: url.clone(),
                        branch: None,
                    }),
                    Work::Clone { url, branch: None },
                ));
            }
            Ok((None, Work::Copy(from)))
        }
        "link" => {
            let path = text(&a.path).unwrap_or_default();
            let real = tting_os_platform::canonicalize(Path::new(&path))
                .ok()
                .filter(|p| p.is_dir())
                .ok_or_else(|| crate::disk::missing(&path))?;
            if !shared(cfg, &real) {
                return Err(crate::disk::not_allowed(&real.to_string_lossy()));
            }
            Ok((None, Work::Link(real)))
        }
        "empty" => Ok((None, Work::Empty)),
        other => Err(AppError::invalid(format!("unknown source: {other}"))),
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        // 링크는 가리키는 파일만 복사한다 (폴더 링크는 돌고 돌 수 있어 건너뛴다)
        let link = e.file_type()?.is_symlink();
        match std::fs::metadata(&src) {
            Ok(m) if m.is_dir() && !link => copy_dir(&src, &dst)?,
            Ok(m) if m.is_file() => {
                std::fs::copy(&src, &dst)?;
            }
            _ => {}
        }
    }
    Ok(())
}

async fn prepare(paths: &Paths, ws: &str, name: &str, work: Work) -> AppResult<()> {
    match work {
        Work::Clone { url, branch } => {
            workspace::sync_git(&paths.project_git_main(ws, name), &url, branch.as_deref())
                .await
                .map(|_| ())
        }
        Work::Copy(from) => {
            let to = paths.project_files_dir(ws, name);
            tokio::task::spawn_blocking(move || copy_dir(&from, &to))
                .await
                .map_err(AppError::internal)?
                .map_err(AppError::internal)
        }
        Work::Link(_) => Ok(()),
        Work::Empty => {
            std::fs::create_dir_all(paths.project_files_dir(ws, name)).map_err(AppError::internal)
        }
    }
}

pub(crate) async fn create(ctx: &Arc<Ctx>, a: CreateArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    let ws = checked(
        a.workspace
            .as_deref()
            .filter(|w| !w.trim().is_empty())
            .unwrap_or(cfg.default_workspace()),
    )?;
    let name = checked(&a.name)?;
    let project = format!("{ws}/{name}");
    if cfg.project(&project).is_some() {
        return Err(
            AppError::conflict(format!("project exists: {project}")).keyed(
                "server.error.project_exists",
                "name",
                name,
            ),
        );
    }
    let dir = ctx.paths.project_dir(&ws, &name);
    if std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(AppError::conflict("project folder exists").keyed(
            "server.error.project_folder_exists",
            "path",
            dir.to_string_lossy(),
        ));
    }
    let (source, work) = plan(&ctx.paths, &cfg, &a)?;
    let link = match &work {
        Work::Link(dir) => Some(dir.to_string_lossy().to_string()),
        _ => None,
    };
    let mut list = cfg.workspaces.clone();
    let entry = ProjectConfig {
        name: name.clone(),
        git: source,
        tting: false,
        link,
    };
    match list.iter_mut().find(|w| w.name == ws) {
        Some(w) => w.projects.push(entry),
        None => list.push(WorkspaceConfig {
            name: ws.clone(),
            projects: vec![entry],
        }),
    }
    save_workspaces(ctx, &list)?;
    if matches!(work, Work::Empty | Work::Link(_)) {
        prepare(&ctx.paths, &ws, &name, work).await?;
        return Ok(json!({"ref": project, "name": name, "workspace": ws, "state": "ready"}));
    }
    set_prep(
        &ctx.paths,
        &project,
        Some(Prep {
            state: "preparing",
            error: None,
        }),
    );
    let (c, p, w, n) = (ctx.clone(), project.clone(), ws.clone(), name.clone());
    tokio::spawn(async move {
        let failed = prepare(&c.paths, &w, &n, work).await.err().map(|e| {
            tracing::warn!(project = %p, error = %e, "project preparation failed");
            Prep {
                state: "failed",
                error: Some(e.to_string()),
            }
        });
        set_prep(&c.paths, &p, failed);
        c.events.changed(SCOPE);
    });
    Ok(json!({"ref": project, "name": name, "workspace": ws, "state": "preparing"}))
}

/// 설정에 있는 project 와 그 workspace 이름 · project 이름.
fn known(cfg: &Config, project: &str) -> AppResult<(String, String)> {
    crate::rules::check_project(project)?;
    let (w, p) = cfg.project(project).ok_or_else(|| unknown(project))?;
    Ok((w.name.clone(), p.name.clone()))
}

/// 도는 Run 이 있거나 받는 중이면 이름 바꾸기 · 지우기를 막는다.
async fn check_idle(ctx: &Ctx, project: &str) -> AppResult<()> {
    let busy = AppError::conflict(format!("project is in use: {project}")).keyed(
        "server.error.project_busy",
        "project",
        project,
    );
    if prep_of(&ctx.paths, project).is_some_and(|p| p.state == "preparing") {
        return Err(busy);
    }
    let p = project.to_string();
    let live: i64 = ctx
        .app_sqlite()?
        .read(move |c| {
            scalar(
                c,
                "SELECT count(*) FROM runs r JOIN items i ON i.id = r.task_id
                 WHERE r.state IN ('queued','planning','working','waiting') AND (r.project = ?1 OR i.project = ?1)",
                [&p],
            )
        })
        .await?;
    if live > 0 { Err(busy) } else { Ok(()) }
}

/// project 참조가 든 줄을 새 참조로 (`to` 가 없으면 할 일에서 project 만 뺀다). 할 일은 색인에 다시 넣는다.
async fn retarget(
    ctx: &Ctx,
    from: &str,
    to: Option<(String, String, PathBuf, PathBuf)>,
) -> AppResult<usize> {
    let from = from.to_string();
    ctx.app_sqlite()?
        .write(move |tx| {
            let ids: Vec<String> = all(tx, "SELECT id FROM items WHERE project = ?1", [&from], |r| r.get(0))?;
            let new_ref = to.as_ref().map(|t| t.0.clone());
            exec(tx, "UPDATE items SET project = ?2 WHERE project = ?1", params![from, new_ref])?;
            for id in &ids {
                tasks::touched(tx, id)?;
            }
            if let Some((new_ref, name, old_dir, new_dir)) = &to {
                let (old_dir, new_dir) = (old_dir.to_string_lossy().to_string(), new_dir.to_string_lossy().to_string());
                exec(tx, "UPDATE window_folders SET project = ?2 WHERE project = ?1", params![from, new_ref])?;
                exec(tx, "UPDATE window_folders SET name = ?2 WHERE project = ?1 AND kind = 'project'", params![new_ref, name])?;
                exec(
                    tx,
                    "UPDATE runs SET project = ?2, worktree = replace(worktree, ?3, ?4) WHERE project = ?1",
                    params![from, new_ref, old_dir, new_dir],
                )?;
                exec(
                    tx,
                    "UPDATE chat_sessions SET project = CASE WHEN project = ?1 THEN ?2 ELSE project END, cwd = replace(cwd, ?3, ?4)
                     WHERE project = ?1 OR cwd LIKE ?3 || '%'",
                    params![from, new_ref, old_dir, new_dir],
                )?;
            }
            Ok(ids.len())
        })
        .await
}

fn after_change(ctx: &Ctx) {
    for s in ["tasks", "folders", "runs"] {
        ctx.events.changed(s);
    }
}

pub(crate) async fn rename(ctx: &Arc<Ctx>, project: &str, name: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let (ws, old) = known(&cfg, project)?;
    let name = checked(name)?;
    let next = format!("{ws}/{name}");
    if name == old {
        return Ok(json!({"ref": next, "name": name}));
    }
    if cfg.project(&next).is_some() {
        return Err(AppError::conflict(format!("project exists: {next}")).keyed(
            "server.error.project_exists",
            "name",
            name,
        ));
    }
    check_idle(ctx, project).await?;
    let (from, to) = (
        ctx.paths.project_dir(&ws, &old),
        ctx.paths.project_dir(&ws, &name),
    );
    if to.exists() {
        return Err(AppError::conflict("project folder exists").keyed(
            "server.error.project_folder_exists",
            "path",
            to.to_string_lossy(),
        ));
    }
    if from.exists() {
        std::fs::rename(&from, &to).map_err(AppError::internal)?;
        // worktree 는 절대 경로를 적어 두므로 옮긴 뒤 다시 잇는다
        if has_git(&ctx.paths, &ws, &name) {
            let _ = git(
                &ctx.paths.project_git_main(&ws, &name),
                &["worktree", "repair"],
            )
            .await;
        }
    }
    let mut list = cfg.workspaces.clone();
    for p in list
        .iter_mut()
        .filter(|w| w.name == ws)
        .flat_map(|w| w.projects.iter_mut())
        .filter(|p| p.name == old)
    {
        p.name = name.clone();
    }
    save_workspaces(ctx, &list)?;
    let moved = retarget(ctx, project, Some((next.clone(), name.clone(), from, to))).await?;
    after_change(ctx);
    Ok(json!({"ref": next, "name": name, "tasks": moved}))
}

/// 작업 폴더는 지우지 않고 workspace 의 `.trash/{시각}-{이름}/` 으로 옮긴다. 할 일은 남고 project 만 빠진다.
pub(crate) async fn delete(ctx: &Arc<Ctx>, project: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let (ws, name) = known(&cfg, project)?;
    check_idle(ctx, project).await?;
    let dir = ctx.paths.project_dir(&ws, &name);
    let mut trashed = None;
    if dir.exists() {
        let trash = ctx.paths.workspace_trash_dir(&ws);
        std::fs::create_dir_all(&trash).map_err(AppError::internal)?;
        let stamp = chrono::Utc::now().format(TRASH_STAMP);
        let to = (1..)
            .map(|n| {
                if n == 1 {
                    format!("{stamp}-{name}")
                } else {
                    format!("{stamp}-{name}-{n}")
                }
            })
            .map(|n| trash.join(n))
            .find(|p| !p.exists());
        let to = to.ok_or_else(|| AppError::internal("no trash name"))?;
        std::fs::rename(&dir, &to).map_err(AppError::internal)?;
        let meta = json!({"project": project, "deleted_at": chrono::Utc::now()});
        std::fs::write(to.join(DELETED_FILE), meta.to_string()).map_err(AppError::internal)?;
        trashed = Some(to);
    }
    let mut list = cfg.workspaces.clone();
    for w in list.iter_mut().filter(|w| w.name == ws) {
        w.projects.retain(|p| p.name != name);
    }
    set_prep(&ctx.paths, project, None);
    save_workspaces(ctx, &list)?;
    let tasks = retarget(ctx, project, None).await?;
    after_change(ctx);
    Ok(json!({"ok": true, "tasks": tasks, "trash": trashed}))
}

/// 못 받은 project 를 다시 받는다.
pub(crate) fn forget_failure(paths: &Paths, project: &str) {
    if prep_of(paths, project).is_some_and(|p| p.state == "failed") {
        set_prep(paths, project, None);
    }
}

/// Run 이 일할 곳. `git` 은 project 의 `git/`(Run 마다 `runs/{id}` worktree), `files` 는 project 의 `files/`, `home` 은 project 없음.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Place {
    pub project: Option<String>,
    pub kind: &'static str,
    pub path: PathBuf,
    /// git: 새 브랜치가 갈라지는 기본 브랜치
    pub branch: Option<String>,
    pub state: String,
    pub error: Option<String>,
}

fn project_of(cfg: &Config, task: &Item) -> Option<(String, ProjectConfig)> {
    let r = task.project.as_deref()?;
    let (w, p) = cfg.project(r)?;
    (crate::rules::check_project(r).is_ok()).then(|| (w.name.clone(), p.clone()))
}

pub(crate) async fn place_of(ctx: &Ctx, task: &Item) -> Place {
    let cfg = ctx.config();
    let Some((ws, p)) = project_of(&cfg, task) else {
        return Place {
            project: None,
            kind: "home",
            path: ctx.paths.workspaces_root(),
            branch: None,
            state: "ready".into(),
            error: None,
        };
    };
    let st = status(&ctx.paths, &ws, &p);
    let kind = if st["kind"] == "git" { "git" } else { "files" };
    let main = ctx.paths.project_git_main(&ws, &p.name);
    let branch = if kind == "git" && main.join(".git").exists() {
        Some(workspace::default_branch(&main, &p).await)
    } else {
        None
    };
    Place {
        project: Some(format!("{ws}/{}", p.name)),
        kind,
        path: st["work_dir"]
            .as_str()
            .map(PathBuf::from)
            .unwrap_or_default(),
        branch: branch.or_else(|| p.git.as_ref().and_then(|g| g.branch.clone())),
        state: st["state"].as_str().unwrap_or("ready").to_string(),
        error: st["error"].as_str().map(String::from),
    }
}

/// 할 일의 Run 이 시작할 곳. `run` 을 주면 이미 시작한 그 Run 이 도는 폴더와 브랜치.
pub(crate) async fn place_of_ref(ctx: &Ctx, task: &str, run: Option<&str>) -> AppResult<Place> {
    let db = ctx.app_sqlite()?;
    let item = tasks::get(db, &parse_ref(task)?).await?;
    let mut place = place_of(ctx, &item).await;
    let Some(run) = run.filter(|r| !r.is_empty()) else {
        return Ok(place);
    };
    let run = crate::model::get(db, run).await?;
    if let Some(sid) = &run.session_id
        && let Some(cwd) = tting_os_chat::store::get(db, sid).await?.cwd
    {
        place.kind = if run.worktree.is_some() {
            "git"
        } else if run.project.is_some() {
            "files"
        } else {
            "home"
        };
        place.project = run.project.clone();
        place.path = PathBuf::from(cwd);
        place.branch = run.branch.clone();
        place.state = "ready".into();
        place.error = None;
    }
    Ok(place)
}

/// Run 을 시작할 폴더를 마련한다: git project 는 이 Run 의 worktree(없으면 먼저 받는다), git 없는 project 는 `files/`.
/// 돌려주는 것은 세션 폴더와 `runs` 에 적을 project · branch · worktree.
pub(crate) async fn start_dir(ctx: &Ctx, task: &Item, run: &Run) -> AppResult<(PathBuf, Value)> {
    let cfg = ctx.config();
    let Some((ws, p)) = project_of(&cfg, task) else {
        return Ok((ctx.paths.workspaces_root(), json!({})));
    };
    let project = format!("{ws}/{}", p.name);
    if let Some(link) = p.link.as_deref() {
        let dir = PathBuf::from(link);
        if !shared(&cfg, &dir) {
            return Err(crate::disk::not_allowed(link));
        }
        if !dir.is_dir() {
            return Err(crate::disk::missing(link));
        }
        return Ok((dir, json!({"project": project})));
    }
    let main = ctx.paths.project_git_main(&ws, &p.name);
    if !main.join(".git").exists()
        && let Some(url) = git_url(&p)
    {
        let branch = p.git.as_ref().and_then(|g| g.branch.as_deref());
        workspace::sync_git(&main, url, branch).await.map_err(|e| {
            e.keyed(
                "server.error.project_not_downloaded",
                "project",
                project.as_str(),
            )
        })?;
        forget_failure(&ctx.paths, &project);
    }
    if !main.join(".git").exists() {
        let dir = ctx.paths.project_files_dir(&ws, &p.name);
        std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
        return Ok((dir, json!({"project": project})));
    }
    let branch = run
        .branch
        .clone()
        .unwrap_or_else(|| format!("run/{}", short_id(&run.id)));
    let path = workspace::ensure_worktree(&ctx.paths, &cfg, &project, &run.id, &branch).await?;
    let branch = workspace::current_branch(&path).await.unwrap_or(branch);
    let patch = json!({"project": project, "branch": branch, "worktree": path});
    Ok((path, patch))
}

#[derive(Deserialize)]
pub(crate) struct RenameArgs {
    pub project: String,
    pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct ProjectArgs {
    pub project: String,
}

#[derive(Deserialize)]
pub(crate) struct PlaceArgs {
    pub task: String,
    pub run: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_files_and_skips_folder_links() {
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("from"), d.path().join("to"));
        std::fs::create_dir_all(from.join("src/deep")).unwrap();
        std::fs::write(from.join("README.md"), "hi").unwrap();
        std::fs::write(from.join("src/deep/a.txt"), "a").unwrap();
        std::fs::write(from.join(".env.example"), "x").unwrap();
        copy_dir(&from, &to).unwrap();
        assert_eq!(
            std::fs::read_to_string(to.join("src/deep/a.txt")).unwrap(),
            "a"
        );
        assert!(to.join(".env.example").is_file());
        assert!(from.join("README.md").is_file(), "원본은 그대로");
    }

    #[test]
    fn a_folder_inside_the_setup_folder_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path().join("home"), d.path());
        std::fs::create_dir_all(paths.home.join("workspace")).unwrap();
        let args = |path: &Path| CreateArgs {
            workspace: None,
            name: "x".into(),
            source: "folder".into(),
            url: None,
            branch: None,
            path: Some(path.to_string_lossy().into()),
        };
        assert!(
            plan(
                &paths,
                &Config::default(),
                &args(&paths.home.join("workspace"))
            )
            .is_err()
        );
        assert!(
            plan(&paths, &Config::default(), &args(d.path())).is_err(),
            "셋업 폴더를 품은 폴더도 안 된다"
        );
        assert!(plan(&paths, &Config::default(), &args(&d.path().join("nope"))).is_err());
        let code = d.path().join("code");
        std::fs::create_dir_all(code.join(".git")).unwrap();
        let (git, _) = plan(&paths, &Config::default(), &args(&code)).unwrap();
        assert!(
            git.is_some_and(|g| g.url.ends_with("code")),
            "git 저장소는 그 폴더를 주소로 받는다"
        );
        let plain = d.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(
            plan(&paths, &Config::default(), &args(&plain))
                .unwrap()
                .0
                .is_none()
        );
    }
}
