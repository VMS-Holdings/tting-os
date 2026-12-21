//! 일반 대화가 일을 맡긴다: 하위 대화를 만들어 첫 말을 보내고, 맡긴 일이 모두 끝나면 답을 모아 부모 대화에 한 번에 전한다.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::chat_models::is_valid_model_setting;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{ToolCtx, ToolOutput, require_str, str_arg};
use tting_task_manager_runtime::Ctx;

use crate::engine::engine;
use crate::store::{self, NewSession};

/// 대화 하나가 한꺼번에 돌릴 수 있는 맡긴 일
const MAX_ACTIVE: usize = 3;
const TITLE_CHARS: usize = 60;
const ROLE_CHARS: usize = 24;
/// 부모에게 전하는 답 하나의 길이. 나머지는 그 대화에 있다.
const ANSWER_CHARS: usize = 12_000;

/// 형제 둘이 같이 끝나도 답을 한 번만 전한다.
static REPORTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) async fn tool(ctx: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let caller = tc
        .session_id
        .as_deref()
        .ok_or_else(|| AppError::invalid("delegate works only inside a conversation"))?;
    let pool = ctx.app_sqlite()?;
    let parent = store::get(pool, caller).await?;
    if parent.kind != "app" || parent.task_id.is_some() {
        return Err(AppError::invalid(
            "this conversation belongs to a task; hand the work to a Run with run_request",
        ));
    }
    if parent.parent_session_id.is_some() {
        return Err(AppError::forbidden(
            "delegated work cannot be delegated again; do it in this conversation",
        ));
    }
    let title = clip(require_str(&a, "title")?.trim(), TITLE_CHARS);
    let message = require_str(&a, "message")?;
    let model = match str_arg(&a, "model") {
        Some(m) => {
            let m = tting_task_manager_model::catalog::resolve(m);
            if !is_valid_model_setting(&m) {
                return Err(AppError::invalid(format!("invalid model: {m}")));
            }
            Some(m)
        }
        None => parent.model.clone(),
    };
    let active = store::open_children(pool, caller).await?;
    if active.iter().filter(|c| c.working).count() >= MAX_ACTIVE {
        return Err(AppError::conflict(format!(
            "{MAX_ACTIVE} delegated conversations are already working; wait for their answers"
        )));
    }
    let child = store::create(
        pool,
        NewSession {
            kind: "app".into(),
            title: Some(title.clone()),
            cwd: parent.cwd,
            workspace: parent.workspace,
            model,
            topic_id: parent.topic_id,
            parent_session_id: Some(parent.id),
            role: str_arg(&a, "role").map(|r| clip(r.trim(), ROLE_CHARS)),
            ..Default::default()
        },
    )
    .await?;
    ctx.events.changed("chat");
    if let Err(e) = engine(&ctx)
        .send(&child.id, message, json!({"auto": "delegate"}))
        .await
    {
        // 시작하지 못한 일은 남기지 않는다: 부모가 빈 답을 받는다
        store::soft_delete(pool, &child.id).await?;
        ctx.events.changed("chat");
        return Err(e);
    }
    Ok(ToolOutput::new(
        format!(
            "Delegated \"{title}\". Its answer comes back to this conversation when every delegated job has finished; end your turn instead of waiting"
        ),
        json!({"session": child.id, "title": title}),
    ))
}

/// 턴이 끝난 대화가 맡긴 일이면, 형제까지 모두 끝났을 때 부모에게 답을 전한다.
pub(crate) fn on_turn_end(ctx: &Arc<Ctx>, session: &str) {
    let (ctx, session) = (ctx.clone(), session.to_owned());
    tokio::spawn(async move {
        if let Err(e) = report(&ctx, &session).await {
            tracing::warn!(session = %session, error = %e, "delegated answer not reported");
        }
    });
}

async fn report(ctx: &Arc<Ctx>, child: &str) -> AppResult<()> {
    let pool = ctx.app_sqlite()?;
    let Some(parent) = store::get(pool, child).await?.parent_session_id else {
        return Ok(());
    };
    let _one = REPORTING.lock().await;
    let open = store::open_children(pool, &parent).await?;
    if open.iter().any(|c| c.working) {
        return Ok(());
    }
    // 끊긴 채 사용자를 기다리는 일은 다시 답한 뒤에 전한다
    let done: Vec<_> = open.into_iter().filter(|c| !c.interrupted).collect();
    if done.is_empty() || store::get(pool, &parent).await?.deleted_at.is_some() {
        return Ok(());
    }
    let mut results = Vec::with_capacity(done.len());
    for c in &done {
        let answer = store::last_answer(pool, &c.id).await?;
        let head = match &c.role {
            Some(r) => format!("## {} ({r})", c.title.as_deref().unwrap_or("")),
            None => format!("## {}", c.title.as_deref().unwrap_or("")),
        };
        let body = answer.map_or_else(
            || "(ended without an answer)".to_owned(),
            |t| clip_lines(&t, ANSWER_CHARS),
        );
        results.push(format!("{head}\n{body}"));
    }
    let ids: Vec<String> = done.into_iter().map(|c| c.id).collect();
    let message = ctx.skills.get().render(
        "app-sessions/delegated-chat-rules",
        "results",
        &tting_task_manager_skills::slots! {"results" => results.join("\n\n")},
    )?;
    store::mark_reported(pool, &ids).await?;
    engine(ctx)
        .send(
            &parent,
            &message,
            json!({"auto": "delegated", "children": ids}),
        )
        .await
}

/// 줄바꿈을 지키며 자른다.
fn clip_lines(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}\n…", &text[..at]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::clip_lines;

    #[test]
    fn a_long_answer_is_cut_at_a_character_boundary() {
        assert_eq!(clip_lines("가나다", 3), "가나다");
        assert_eq!(clip_lines("가나\n다라", 3), "가나\n\n…");
    }
}
