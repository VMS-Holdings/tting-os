//! 카카오톡으로 보낼 글. 쌓기 · 확인 · 보낸 결과는 [`crate::message`] 를 따른다.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_accounts::{client, local};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_kakaotalk::{KakaoTalk, SOURCE, Sent};
use tting_task_manager_mcp::{ToolOutput, ToolRegistry, arg, req, require_str, str_arg, string};
use tting_task_manager_runtime::Ctx;

use crate::get;
use crate::message::{self, Draft, Service, Went};

pub(crate) const KIND: &str = "kakaotalk_send";
pub(crate) static SERVICE: Service = Service {
    target: SOURCE,
    kind: KIND,
    write_off: "server.error.kakaotalk_write_off",
    waiting: "server.notice.kakaotalk_waiting",
    not_sent: "server.notice.kakaotalk_not_sent",
    uncertain: "server.notice.kakaotalk_uncertain",
    text_max: 10_000,
};
const ROOM_MAX: usize = 200;

pub async fn queue(
    ctx: &Ctx,
    room: &str,
    text: &str,
    task_id: Option<String>,
    run_id: Option<String>,
) -> AppResult<String> {
    let cfg = ctx.config();
    let (account, _) = local::kakaotalk(&cfg).ok_or_else(|| client::not_connected(SOURCE))?;
    let room = room.trim();
    if room.is_empty() || room.chars().count() > ROOM_MAX {
        return Err(AppError::invalid("room is required"));
    }
    let d = Draft {
        account,
        payload: json!({"room": room, "text": text.trim()}),
        task_id,
        run_id,
    };
    message::hold(ctx, &SERVICE, d).await
}

pub async fn release(
    ctx: &Arc<Ctx>,
    app: Arc<dyn KakaoTalk>,
    id: &str,
    plugin: bool,
) -> AppResult<()> {
    message::by_the_user(plugin)?;
    let row = get(ctx.app_sqlite()?, id).await?;
    message::can_send(ctx, &SERVICE, row.account.as_deref().unwrap_or_default())?;
    app.status().await.state.check()?;
    let text = |k: &str| row.payload[k].as_str().unwrap_or_default().to_string();
    let (room, text) = (text("room"), text("text"));
    let send = async move {
        Ok(match app.send(&room, &text).await? {
            Sent::Delivered => Went::Out(json!({})),
            Sent::Uncertain => Went::Unknown,
        })
    };
    message::start(ctx, &SERVICE, row, send).await
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "send_kakaotalk_message",
        vec![req("room", string()), req("text", string()), arg("task", string())],
        |c, a, tc| async move {
            let room = require_str(&a, "room")?;
            let task = str_arg(&a, "task")
                .map(tting_task_manager_base::refs::parse_ref)
                .transpose()?;
            let run = tc.headers.get("x-tting-task-manager-run").cloned();
            let id = queue(&c, room, require_str(&a, "text")?, task, run).await?;
            Ok(ToolOutput::new(
                format!("waiting for the user to confirm in tting-task-manager → Today: message to {room}"),
                json!({"id": id, "state": "held"}),
            ))
        },
    )
}
