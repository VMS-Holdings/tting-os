//! 이 컴퓨터에 깔린 메신저(카카오톡 · Teams)로 보낼 글을 쌓는 MCP 도구. 읽는 도구는 collect 가 낸다.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, enumeration, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::{kakaotalk, teams};

pub fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let apps = [kakaotalk::SERVICE.target, teams::SERVICE.target];
    reg.define_with(
        ctx,
        &skills,
        "send_messenger_message",
        vec![
            req("app", enumeration(&apps)),
            req("room", string()),
            req("text", string()),
            arg("task", string()),
        ],
        |c, a, tc| async move {
            let (app, room, text) =
                (require_str(&a, "app")?, require_str(&a, "room")?, require_str(&a, "text")?);
            let task = str_arg(&a, "task")
                .map(tting_task_manager_base::refs::parse_ref)
                .transpose()?;
            let run = tc.headers.get("x-tting-task-manager-run").cloned();
            let (id, room) = if app == kakaotalk::SERVICE.target {
                (kakaotalk::queue(&c, room, text, task, run).await?, room.to_string())
            } else if app == teams::SERVICE.target {
                let here = tting_task_manager_teams::app();
                teams::queue(&c, here.as_ref(), room, text, task, run).await?
            } else {
                return Err(AppError::invalid(format!("app: {app}")));
            };
            Ok(ToolOutput::new(
                format!("waiting for the user to confirm in tting-task-manager → Today: message to {room}"),
                json!({"id": id, "state": "held"}),
            ))
        },
    )
}
