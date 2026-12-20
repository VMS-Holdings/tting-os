//! project 작업 자료: `git/main` clone · 주기 fetch · fast-forward, Run 마다 `git/runs/{short_id}` worktree.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tokio::process::Command;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{Config, Paths, ProjectConfig, split_project_ref};

/// Windows 경로 길이 때문에 worktree 폴더는 Run id 끝 8자를 쓴다.
pub(crate) fn short_id(run_id: &str) -> String {
    let n = run_id.len();
    run_id[n.saturating_sub(8)..].to_ascii_lowercase()
}

pub(crate) async fn git(dir: &Path, args: &[&str]) -> AppResult<(bool, String)> {
    let mut cmd = Command::new(tting_task_manager_platform::resolve_bin("git"));
    tting_task_manager_platform::prepare_tokio_command(&mut cmd);
    let out = cmd
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env(
            "PATH",
            tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref()),
        )
        .output()
        .await
        .map_err(|e| AppError::unavailable(format!("git failed to start: {e}")))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok((out.status.success(), text.trim().to_string()))
}

fn keyed(e: AppError, key: &'static str, project: &str) -> AppError {
    e.keyed(key, "project", project)
}

/// project 의 기본 브랜치: 설정값 → `origin/HEAD` → 지금 브랜치 → `main`.
pub(crate) async fn default_branch(main: &Path, p: &ProjectConfig) -> String {
    if let Some(b) = p
        .git
        .as_ref()
        .and_then(|g| g.branch.clone())
        .filter(|b| !b.is_empty())
    {
        return b;
    }
    match git(
        main,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .await
    {
        Ok((true, out)) => out.trim_start_matches("origin/").to_string(),
        _ => current_branch(main).await.unwrap_or_else(|| "main".into()),
    }
}

/// 그 폴더가 체크아웃한 브랜치 (떨어진 HEAD 면 없음).
pub(crate) async fn current_branch(dir: &Path) -> Option<String> {
    match git(dir, &["symbolic-ref", "--short", "HEAD"]).await {
        Ok((true, out)) if !out.is_empty() => Some(out),
        _ => None,
    }
}

/// Run 의 worktree 가 `branch` 를 쓰게 한다. 시작할 때 만든 임시 이름이면 바꾸고, 못 바꾸면 지금 이름을 그대로 돌려준다.
pub(crate) async fn use_branch(worktree: &Path, branch: &str) -> String {
    match current_branch(worktree).await {
        Some(cur) if cur != branch => match git(worktree, &["branch", "-m", branch]).await {
            Ok((true, _)) => branch.to_string(),
            _ => cur,
        },
        _ => branch.to_string(),
    }
}

/// Run 의 worktree 를 만들거나(이미 있으면 그대로) 경로를 돌려준다. `git/main` 은 고치지 않는다.
pub(crate) async fn ensure_worktree(
    paths: &Paths,
    cfg: &Config,
    project: &str,
    run_id: &str,
    branch: &str,
) -> AppResult<PathBuf> {
    crate::rules::check_project(project)?;
    crate::rules::check_branch(branch)?;
    let (w, p) = cfg.project(project).ok_or_else(|| {
        keyed(
            AppError::forbidden(format!("project is not in config.yml: {project}")),
            "server.error.project_not_configured",
            project,
        )
    })?;
    let main = paths.project_git_main(&w.name, &p.name);
    if !main.join(".git").exists() {
        let has_url = p.git.as_ref().is_some_and(|g| !g.url.trim().is_empty());
        return Err(if has_url {
            keyed(
                AppError::unavailable(format!("project is not downloaded yet: {project}")),
                "server.error.project_not_downloaded",
                project,
            )
        } else {
            keyed(
                AppError::forbidden(format!("project has no git repository: {project}")),
                "server.error.project_without_git",
                project,
            )
        });
    }
    let path = paths.project_run_dir(&w.name, &p.name, &short_id(run_id));
    if path.join(".git").exists() {
        return Ok(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(AppError::internal)?;
    }
    let base = default_branch(&main, p).await;
    let _ = git(&main, &["fetch", "--quiet", "origin", &base]).await;
    let origin_ref = format!("origin/{base}");
    let start = if git(&main, &["rev-parse", "--verify", "--quiet", &origin_ref])
        .await?
        .0
    {
        origin_ref
    } else {
        base
    };
    let p_s = path.to_string_lossy().to_string();
    let exists = git(
        &main,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .await?
    .0;
    let (ok, out) = if exists {
        git(&main, &["worktree", "add", &p_s, branch]).await?
    } else {
        git(
            &main,
            &["worktree", "add", "--no-track", "-b", branch, &p_s, &start],
        )
        .await?
    };
    if !ok {
        return Err(AppError::conflict(format!(
            "could not create worktree: {}",
            tting_task_manager_scrub::scrubbed_line(&out, 300)
        )));
    }
    Ok(path)
}

/// 결과가 나간 Run 의 worktree 를 지운다 (브랜치는 남긴다).
pub(crate) async fn remove_worktree(paths: &Paths, project: &str, run_id: &str) -> AppResult<bool> {
    let Some((ws, p)) = split_project_ref(project) else {
        return Ok(false);
    };
    let path = paths.project_run_dir(ws, p, &short_id(run_id));
    if !path.exists() {
        return Ok(false);
    }
    let main = paths.project_git_main(ws, p);
    let p_s = path.to_string_lossy().to_string();
    let (ok, _) = git(&main, &["worktree", "remove", "--force", &p_s]).await?;
    if !ok {
        std::fs::remove_dir_all(&path).map_err(AppError::internal)?;
        let _ = git(&main, &["worktree", "prune"]).await;
    }
    Ok(true)
}

/// 끝난 뒤 치운 worktree 를 그 Run 이 다시 말할 때 같은 브랜치로 되살린다.
pub(crate) async fn restore_worktree(ctx: &tting_task_manager_runtime::Ctx, run: &crate::Run) {
    let (Some(project), Some(branch), Some(path)) = (&run.project, &run.branch, &run.worktree)
    else {
        return;
    };
    if Path::new(path).join(".git").exists() {
        return;
    }
    if let Err(e) = ensure_worktree(&ctx.paths, &ctx.config(), project, &run.id, branch).await {
        tracing::warn!(run = %run.id, error = %e, "worktree restore failed");
    }
}

/// 끝난 Run 의 worktree 에 커밋하지 않은 것이 없으면 뒤에서 지운다 (브랜치는 남는다). 있으면 그대로 둔다.
pub(crate) fn cleanup_if_clean(
    ctx: &std::sync::Arc<tting_task_manager_runtime::Ctx>,
    run: &crate::Run,
) {
    let (Some(project), Some(path)) = (run.project.clone(), run.worktree.clone()) else {
        return;
    };
    let paths = ctx.paths.clone();
    let id = run.id.clone();
    tokio::spawn(async move {
        let clean = matches!(git(Path::new(&path), &["status", "--porcelain"]).await, Ok((true, out)) if out.is_empty());
        if clean && let Err(e) = remove_worktree(&paths, &project, &id).await {
            tracing::warn!(run = %id, error = %e, "worktree cleanup failed");
        }
    });
}

/// 결과가 나간 Run 의 worktree 를 뒤에서 지운다. 실패는 기록만 한다.
pub(crate) fn cleanup(ctx: &std::sync::Arc<tting_task_manager_runtime::Ctx>, run: &crate::Run) {
    let (Some(project), Some(_)) = (run.project.clone(), run.worktree.as_ref()) else {
        return;
    };
    let paths = ctx.paths.clone();
    let id = run.id.clone();
    tokio::spawn(async move {
        if let Err(e) = remove_worktree(&paths, &project, &id).await {
            tracing::warn!(run = %id, error = %e, "worktree cleanup failed");
        }
    });
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ProjectSync {
    pub project: String,
    /// `cloned` · `fast_forwarded` · `up_to_date` · `dirty` · `diverged` · `no_git` · `error`
    pub git: String,
    pub tting: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `git/main` 하나를 맞춘다: 없으면 clone, 있으면 fetch 후 작업 트리가 깨끗할 때만 fast-forward.
pub(crate) async fn sync_git(
    main: &Path,
    url: &str,
    branch: Option<&str>,
) -> AppResult<&'static str> {
    if !main.join(".git").exists() {
        if let Some(parent) = main.parent() {
            std::fs::create_dir_all(parent).map_err(AppError::internal)?;
        }
        let dest = main.to_string_lossy().to_string();
        let mut args = vec!["clone", "--quiet"];
        if let Some(b) = branch {
            args.extend(["--branch", b]);
        }
        args.extend([url, dest.as_str()]);
        let parent = main.parent().unwrap_or(main);
        let (ok, out) = git(parent, &args).await?;
        if !ok {
            return Err(AppError::unavailable(format!(
                "git clone failed: {}",
                tting_task_manager_scrub::scrubbed_line(&out, 300)
            )));
        }
        let _ = git(main, &["config", "core.longpaths", "true"]).await;
        return Ok("cloned");
    }
    let (ok, out) = git(main, &["fetch", "--quiet", "--prune", "origin"]).await?;
    if !ok {
        return Err(AppError::unavailable(format!(
            "git fetch failed: {}",
            tting_task_manager_scrub::scrubbed_line(&out, 300)
        )));
    }
    let (_, status) = git(main, &["status", "--porcelain"]).await?;
    if !status.is_empty() {
        return Ok("dirty");
    }
    let (ok, _) = git(main, &["merge", "--ff-only", "--quiet", "@{upstream}"]).await?;
    if !ok {
        return Ok("diverged");
    }
    let (_, ahead) = git(main, &["rev-list", "--count", "HEAD@{1}..HEAD"]).await?;
    Ok(if ahead.trim().parse::<u32>().unwrap_or(0) > 0 {
        "fast_forwarded"
    } else {
        "up_to_date"
    })
}

/// 설정의 모든 project 를 받는다 (앱이 켜질 때 · 1시간마다 · Settings 의 "지금 받기").
pub(crate) async fn sync_projects(
    paths: &Paths,
    cfg: &Config,
    only: Option<&str>,
) -> Vec<ProjectSync> {
    let mut out = Vec::new();
    for w in &cfg.workspaces {
        for p in &w.projects {
            let project = format!("{}/{}", w.name, p.name);
            if only.is_some_and(|o| o != project && o != w.name) {
                continue;
            }
            let mut rep = ProjectSync {
                project: project.clone(),
                git: "no_git".into(),
                tting: "off".into(),
                error: None,
            };
            if crate::rules::check_project(&project).is_err() {
                rep.git = "error".into();
                rep.error = Some("invalid workspace or project name".into());
                out.push(rep);
                continue;
            }
            if let Some(g) = p.git.as_ref().filter(|g| !g.url.trim().is_empty()) {
                let main = paths.project_git_main(&w.name, &p.name);
                match sync_git(&main, g.url.trim(), g.branch.as_deref()).await {
                    Ok(s) => rep.git = s.into(),
                    Err(e) => {
                        rep.git = "error".into();
                        rep.error = Some(e.to_string());
                    }
                }
            }
            // tting 서비스 자료를 받을 API 는 아직 없다
            if p.tting {
                rep.tting = "not_available".into();
            }
            out.push(rep);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_ids_use_random_tail() {
        assert_eq!(short_id("01JABCDEFGHJKMNPQRSTVWXYZ0"), "stvwxyz0");
        assert_eq!(short_id("abc"), "abc");
    }
}
