//! 결과를 낸 Run 에 이어서 한 말. 물음에 답만 한 턴은 결과를 다시 요구하지 않고 말하기 전 자리로 돌려놓는다.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::AppResult;
use tting_task_manager_chat::made_files::WRITE_TOOLS;
use tting_task_manager_config::split_project_ref;
use tting_task_manager_db::all;
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_runtime::Ctx;

use crate::model::{self, Run};
use crate::service::RunService;

/// Run 이 새 일을 시작할 때 부르는 도구.
const STEP_TOOLS: [&str; 3] = ["run_plan", "run_ticket", "run_workspace"];

/// 작업 폴더의 커밋과 커밋하지 않은 변경. 폴더를 치웠으면 브랜치의 커밋.
async fn tree(ctx: &Ctx, run: &Run) -> Option<String> {
    let git = crate::workspace::git;
    let kept = run.worktree.as_deref().map(Path::new);
    if let Some(wt) = kept.filter(|p| p.join(".git").exists()) {
        let (ok, head) = git(wt, &["rev-parse", "HEAD"]).await.ok()?;
        let (_, dirty) = git(wt, &["status", "--porcelain"]).await.ok()?;
        return ok.then(|| format!("{head}\n{dirty}"));
    }
    let (ws, p) = split_project_ref(run.project.as_deref()?)?;
    let branch = format!("refs/heads/{}", run.branch.as_deref()?);
    let main = ctx.paths.project_git_main(ws, p);
    match git(&main, &["rev-parse", &branch]).await {
        Ok((true, head)) => Some(format!("{head}\n")),
        _ => None,
    }
}

/// 결과(끝남 · 초안)를 낸 Run 이면 말하기 전 자리를 적는다. 결과가 없던 Run 은 `None`.
pub(crate) async fn before(
    ctx: &Arc<Ctx>,
    run: &Run,
    task: &tasks::Item,
) -> AppResult<Option<Value>> {
    let draft = run.state == "waiting" && run.waiting_for.as_deref() == Some("draft");
    if run.state != "done" && !draft {
        return Ok(None);
    }
    let seq = crate::preview::last_seq(ctx, run.session_id.as_deref()).await?;
    Ok(Some(json!({
        "state": run.state,
        "waiting_for": run.waiting_for,
        "pending_result": run.pending_result,
        "finish_ask": task.meta.get("finish_ask"),
        "task_status": tasks::status_of(task),
        "seq": seq.unwrap_or(0),
        "tree": tree(ctx, run).await,
    })))
}

fn makes(tool: &str) -> bool {
    WRITE_TOOLS.contains(&tool) || STEP_TOOLS.contains(&tool.rsplit("__").next().unwrap_or(tool))
}

/// 그 말 뒤에 새 일을 했는가: 파일을 쓴 도구 · 새 일을 시작하는 Run 도구 · 작업 폴더의 새 커밋이나 변경.
pub(crate) async fn worked_since(ctx: &Arc<Ctx>, run: &Run, before: &Value) -> AppResult<bool> {
    let Some(session) = run.session_id.clone() else {
        return Ok(false);
    };
    let seq = before["seq"].as_i64().unwrap_or(0);
    let tools: Vec<String> = ctx
        .app_sqlite()?
        .read(move |c| {
            all(
                c,
                "SELECT meta ->> '$.tool.name' FROM chat_messages
                 WHERE session_id = ?1 AND role = 'tool' AND seq > ?2 AND meta ->> '$.tool.name' IS NOT NULL
                   AND COALESCE(meta ->> '$.tool.isError', 0) IN (0, 'false')",
                params![session, seq],
                |r| r.get(0),
            )
        })
        .await?;
    if tools.iter().any(|t| makes(t)) {
        return Ok(true);
    }
    // 그때나 지금 폴더를 읽지 못했으면 견줄 것이 없다
    let now = tree(ctx, run).await;
    Ok(matches!((before["tree"].as_str(), now.as_deref()), (Some(a), Some(b)) if a != b))
}

impl RunService {
    /// 말하기 전 자리로 돌려놓는다. 결과 · 확인 표시 · 「끝낼까요」는 그때 것이고 알림은 다시 띄우지 않는다.
    pub(crate) async fn back_to_result(&self, run: &Run, before: &Value) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        let state = before["state"].as_str().unwrap_or("done");
        model::set_state(pool, &run.id, state, before["waiting_for"].as_str()).await?;
        let others = model::other_live(pool, &run.task_id, &run.id).await?;
        let pending = before["pending_result"] == true && others > 0;
        let patch = json!({"pending_result": pending, "nudges": 0, "before_reply": null});
        let r = model::patch(pool, &run.id, &patch).await?;
        let task = tasks::get(pool, &run.task_id).await?;
        if task.is_open() && others == 0 {
            let ask = &before["finish_ask"];
            if !ask.is_null() && task.meta.get("finish_ask").is_none() {
                tasks::set_meta(pool, &task.id, "finish_ask", Some(ask.clone())).await?;
            }
            let was = before["task_status"].as_str().unwrap_or("");
            if tasks::status_of(&task) == "in_progress"
                && matches!(was, "backlog" | "todo" | "in_review")
            {
                tting_task_manager_app::finish::move_to(pool, &task.id, was).await?;
            }
        }
        self.ctx.events.changed("tasks");
        self.emit(&r);
        if state == "done" {
            crate::workspace::cleanup_if_clean(&self.ctx, &r);
        }
        Ok(r)
    }
}
