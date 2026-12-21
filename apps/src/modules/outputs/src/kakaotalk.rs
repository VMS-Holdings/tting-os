//! 카카오톡으로 보낼 글. 누가 만들든 `held` 로 쌓이고, 사람이 앱 화면에서 방과 글을 보고 눌러야 나간다.
//! 자동으로 다시 보내지 않는다: 확실히 안 나갔으면 되돌리고, 모르면 모른다고 보인다.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_accounts::{client, local, store};
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::{all, exec};
use tting_task_manager_kakaotalk::{KakaoTalk, SOURCE, Sent};
use tting_task_manager_mcp::{ToolOutput, ToolRegistry, arg, req, require_str, str_arg, string};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;

use crate::{COLS, ERROR_CHARS, NewOutput, OutputRow, enqueue, get, get_in, set_state};

pub(crate) const TARGET: &str = SOURCE;
const KIND: &str = "kakaotalk_send";
/// 카카오톡 글 하나의 한도.
const TEXT_MAX: usize = 10_000;
const ROOM_MAX: usize = 200;
const LIST_MAX: i64 = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Draft {
    room: String,
    text: String,
}

fn draft_of(r: &OutputRow) -> AppResult<Draft> {
    if r.target != TARGET {
        return Err(AppError::invalid(format!(
            "{}: not a KakaoTalk message",
            r.id
        )));
    }
    Ok(serde_json::from_value(r.payload.clone())?)
}

/// 내 확인을 기다리는 글.
#[derive(Debug, Clone, Serialize)]
pub struct WaitingMessage {
    pub id: String,
    pub room: String,
    pub text: String,
    pub task_id: Option<String>,
    /// 나갔는지 알 수 없다
    pub uncertain: bool,
    /// 지난번에 못 보낸 이유 `{message, key, vars}`
    pub error: Option<Value>,
    pub created_at: DateTime<Utc>,
}

pub async fn waiting_messages(ctx: &Ctx) -> AppResult<Vec<WaitingMessage>> {
    let rows = ctx
        .app_sqlite()?
        .read(|c| {
            all(
                c,
                &format!(
                    "SELECT {COLS} FROM outputs WHERE target = ?1 AND state IN ('held','failed') ORDER BY created_at DESC LIMIT ?2"
                ),
                (TARGET, LIST_MAX),
                OutputRow::from_row,
            )
        })
        .await?;
    rows.into_iter()
        .map(|r| {
            let d = draft_of(&r)?;
            let of = |k: &str| r.result.as_ref()?.get(k).cloned();
            Ok(WaitingMessage {
                room: d.room,
                text: d.text,
                uncertain: of("uncertain").is_some(),
                error: of("error"),
                id: r.id.clone(),
                task_id: r.task_id.clone(),
                created_at: r.created_at,
            })
        })
        .collect()
}

/// 보낼 글을 쌓는다. 아직 확인하지 않은 같은 글이 있으면 그것을 돌려준다.
pub async fn queue(
    ctx: &Ctx,
    room: &str,
    text: &str,
    task_id: Option<String>,
    run_id: Option<String>,
) -> AppResult<String> {
    let cfg = ctx.config();
    let (account, a) = local::kakaotalk(&cfg).ok_or_else(|| client::not_connected(SOURCE))?;
    if !store::writable(a) {
        return Err(AppError::forbidden("sending is off for KakaoTalk")
            .with_key("server.error.kakaotalk_write_off", Default::default()));
    }
    let d = Draft {
        room: room.trim().to_string(),
        text: text.trim().to_string(),
    };
    if d.room.is_empty() || d.room.chars().count() > ROOM_MAX {
        return Err(AppError::invalid("room is required"));
    }
    if d.text.is_empty() || d.text.chars().count() > TEXT_MAX {
        return Err(AppError::invalid(format!(
            "text must be 1 to {TEXT_MAX} characters"
        )));
    }
    if tting_task_manager_scrub::has_secret(&d.text) {
        return Err(AppError::forbidden("the message contains a secret value")
            .with_key("server.error.kakaotalk_has_secret", Default::default()));
    }
    let same = waiting_messages(ctx).await?;
    if let Some(w) = same
        .into_iter()
        .find(|w| !w.uncertain && w.room == d.room && w.text == d.text)
    {
        return Ok(w.id);
    }
    let o = NewOutput {
        target: TARGET.into(),
        kind: KIND.into(),
        task_id,
        run_id,
        account: Some(account.clone()),
        payload: serde_json::to_value(&d)?,
        idempotency_key: new_id(),
        held: true,
    };
    let id = enqueue(ctx.app_sqlite()?, &o).await?;
    ctx.events.changed("outputs");
    ctx.events.notice_about(
        &format!("kakaotalk:{id}"),
        NoticeLevel::Info,
        "server.notice.kakaotalk_waiting",
        json!({"room": d.room}),
        Some(route(&id)),
    );
    Ok(id)
}

/// 이 글을 확인하는 창이 열린 오늘 화면.
pub fn route(id: &str) -> Value {
    json!({"screen": "today", "key": id})
}

/// 사람이 누른 글을 보낸다. 두 번 눌러도 한 번만 시작된다.
pub async fn release(
    ctx: &Arc<Ctx>,
    app: Arc<dyn KakaoTalk>,
    id: &str,
    plugin: bool,
) -> AppResult<()> {
    if plugin {
        return Err(
            AppError::forbidden("plugins cannot send KakaoTalk messages")
                .with_key("server.error.screen_only", Default::default()),
        );
    }
    let db = ctx.app_sqlite()?;
    let row = get(db, id).await?;
    let d = draft_of(&row)?;
    let cfg = ctx.config();
    let account = row.account.clone().unwrap_or_default();
    if !store::writable(store::require_account(&cfg, &account)?) {
        return Err(AppError::forbidden("sending is off for KakaoTalk")
            .with_key("server.error.kakaotalk_write_off", Default::default()));
    }
    app.status().await.state.check()?;
    let key = id.to_string();
    db.write(move |tx| {
        let n = exec(
            tx,
            "UPDATE outputs SET state = 'sending', attempts = attempts + 1, last_error = NULL, result = NULL
             WHERE id = ?1 AND state = 'held'",
            [&key],
        )?;
        if n == 0 {
            let now = get_in(tx, &key)?;
            return Err(AppError::conflict(format!("already {}", now.state)));
        }
        Ok(())
    })
    .await?;
    ctx.events.changed("outputs");
    let (ctx, id) = (ctx.clone(), id.to_string());
    tokio::spawn(async move {
        let sent = app.send(&d.room, &d.text).await;
        if let Err(e) = finish(&ctx, &id, &d.room, sent).await {
            tracing::error!(error = %e, "KakaoTalk result not saved");
        }
    });
    Ok(())
}

async fn finish(ctx: &Ctx, id: &str, room: &str, sent: AppResult<Sent>) -> AppResult<()> {
    let db = ctx.app_sqlite()?;
    let key = match sent {
        Ok(Sent::Delivered) => {
            set_state(db, id, "sent", None, Some(json!({}))).await?;
            ctx.events.changed("outputs");
            return Ok(());
        }
        Ok(Sent::Uncertain) => {
            let r = json!({"uncertain": true});
            set_state(db, id, "failed", Some("not seen in the room"), Some(r)).await?;
            "server.notice.kakaotalk_uncertain"
        }
        Err(e) => {
            let text = tting_task_manager_scrub::scrubbed_line(e.text(), ERROR_CHARS);
            tracing::warn!(id, error = %text, "KakaoTalk message not sent");
            let r = json!({"error": {"message": text, "key": e.key(), "vars": e.vars()}});
            set_state(db, id, "held", Some(&text), Some(r)).await?;
            "server.notice.kakaotalk_not_sent"
        }
    };
    ctx.events.changed("outputs");
    ctx.events.notice(
        NoticeLevel::Error,
        key,
        json!({"room": room}),
        Some(route(id)),
    );
    Ok(())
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
