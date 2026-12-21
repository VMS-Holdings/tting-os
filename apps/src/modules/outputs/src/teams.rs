//! Teams 로 보낼 글. 쌓기 · 확인 · 보낸 결과는 [`crate::message`] 를 따른다.

use std::sync::Arc;

use serde_json::json;
use tting_task_manager_accounts::{client, local};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_teams::{RoomKind, SOURCE, Sent, Teams};

use crate::get;
use crate::message::{self, Draft, Service, Went};

pub(crate) const KIND: &str = "teams_send";
pub(crate) static SERVICE: Service = Service {
    target: SOURCE,
    kind: KIND,
    write_off: "server.error.teams_write_off",
    waiting: "server.notice.teams_waiting",
    not_sent: "server.notice.teams_not_sent",
    uncertain: "server.notice.teams_uncertain",
    text_max: 4_000,
};

/// `room` 은 대화 이름이나 id. 받는 곳은 여기서 정해, 이름이 바뀌거나 겹쳐도 다른 곳으로 가지 않는다.
pub async fn queue(
    ctx: &Ctx,
    app: &dyn Teams,
    room: &str,
    text: &str,
    task_id: Option<String>,
    run_id: Option<String>,
) -> AppResult<(String, String)> {
    let cfg = ctx.config();
    let (account, _) = local::account(&cfg, SOURCE).ok_or_else(|| client::not_connected(SOURCE))?;
    message::can_send(ctx, &SERVICE, account)?;
    let now = app.read().await?;
    let to = now.room(room)?;
    if to.kind == RoomKind::Channel {
        return Err(AppError::invalid("Teams channels cannot be written to")
            .with_key("server.error.teams_channel", Default::default()));
    }
    let d = Draft {
        account,
        payload: json!({"room": to.name, "id": to.id, "text": text.trim()}),
        task_id,
        run_id,
    };
    Ok((message::hold(ctx, &SERVICE, d).await?, to.name.clone()))
}

pub async fn release(ctx: &Arc<Ctx>, app: Arc<dyn Teams>, id: &str, plugin: bool) -> AppResult<()> {
    message::by_the_user(plugin)?;
    let row = get(ctx.app_sqlite()?, id).await?;
    message::can_send(ctx, &SERVICE, row.account.as_deref().unwrap_or_default())?;
    app.status().await.check_send()?;
    let text = |k: &str| row.payload[k].as_str().unwrap_or_default().to_string();
    let (room, text) = (text("id"), text("text"));
    let send = async move {
        Ok(match app.send(&room, &text).await? {
            Sent::Delivered => Went::Out(json!({})),
            Sent::Uncertain => Went::Unknown,
        })
    };
    message::start(ctx, &SERVICE, row, send).await
}
