//! 메신저로 보낼 글과 Figma 에 달 댓글. 누가 만들든 `held` 로 쌓이고, 사람이 앱 화면에서 받는 곳과 글을 보고 눌러야 나간다.
//! 자동으로 다시 보내지 않는다: 확실히 안 나갔으면 되돌리고, 모르면 모른다고 보인다.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_accounts::store;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::{Json, all, exec};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;

use crate::{ALIVE, COLS, ERROR_CHARS, NewOutput, OutputRow, enqueue, get_in, set_state};

const LIST_MAX: i64 = 100;

pub(crate) struct Service {
    /// `outputs.target`. 「내 차례」 줄의 앞머리이기도 하다
    pub target: &'static str,
    pub kind: &'static str,
    pub write_off: &'static str,
    pub waiting: &'static str,
    pub not_sent: &'static str,
    pub uncertain: &'static str,
    pub text_max: usize,
}

/// 보낸 결과. 나갔는지 모르면 다시 보내지 않는다.
pub(crate) enum Went {
    Out(Value),
    Unknown,
}

/// 내 확인을 기다리는 글.
#[derive(Debug, Clone, Serialize)]
pub struct WaitingMessage {
    pub id: String,
    /// `kakaotalk` · `slack` · `teams` · `figma`
    pub service: String,
    pub room: String,
    pub text: String,
    pub task_id: Option<String>,
    /// 나갔는지 알 수 없다
    pub uncertain: bool,
    /// 지난번에 못 보낸 이유 `{message, key, vars}`
    pub error: Option<Value>,
    pub created_at: DateTime<Utc>,
}

/// 이 글을 확인하는 창이 열린 오늘 화면.
pub fn route(id: &str) -> Value {
    json!({"screen": "today", "key": id})
}

pub async fn waiting_messages(ctx: &Ctx) -> AppResult<Vec<WaitingMessage>> {
    let kinds = [
        crate::kakaotalk::KIND,
        crate::slack::KIND,
        crate::teams::KIND,
        crate::figma::KIND,
    ];
    let rows = ctx
        .app_sqlite()?
        .read(move |c| {
            all(
                c,
                &format!(
                    "SELECT {COLS} FROM outputs WHERE kind IN (SELECT value FROM json_each(?1)) AND state IN ('held','failed') AND {ALIVE} ORDER BY created_at DESC LIMIT ?2"
                ),
                (Json(&kinds), LIST_MAX),
                OutputRow::from_row,
            )
        })
        .await?;
    let shown = |r: OutputRow| {
        let of = |k: &str| r.result.as_ref()?.get(k).cloned();
        let text = |k: &str| r.payload[k].as_str().map(str::to_string);
        WaitingMessage {
            room: text("room").unwrap_or_default(),
            text: text("shown").or_else(|| text("text")).unwrap_or_default(),
            uncertain: of("uncertain").is_some(),
            error: of("error"),
            service: r.target.clone(),
            id: r.id.clone(),
            task_id: r.task_id.clone(),
            created_at: r.created_at,
        }
    };
    Ok(rows.into_iter().map(shown).collect())
}

/// 보내기는 앱 화면에서 사람이 누른 것만 받는다. 플러그인 화면도 안 된다.
pub(crate) fn by_the_user(plugin: bool) -> AppResult<()> {
    if plugin {
        return Err(AppError::forbidden("plugins cannot send messages")
            .with_key("server.error.screen_only", Default::default()));
    }
    Ok(())
}

/// 이 계정의 「메시지 보내기」가 켜져 있는가.
pub(crate) fn can_send(ctx: &Ctx, s: &Service, account: &str) -> AppResult<()> {
    if store::writable(store::require_account(&ctx.config(), account)?) {
        return Ok(());
    }
    Err(
        AppError::forbidden(format!("sending is off for {}", s.target))
            .with_key(s.write_off, Default::default()),
    )
}

pub(crate) struct Draft<'a> {
    pub account: &'a str,
    /// `room` · `text` 와 보낼 때 쓸 값
    pub payload: Value,
    pub task_id: Option<String>,
    pub run_id: Option<String>,
}

/// 보낼 글을 쌓는다. 아직 확인하지 않은 같은 글이 있으면 그것을 돌려준다.
pub(crate) async fn hold(ctx: &Ctx, s: &Service, d: Draft<'_>) -> AppResult<String> {
    can_send(ctx, s, d.account)?;
    let text = d.payload["text"].as_str().unwrap_or_default();
    if text.is_empty() || text.chars().count() > s.text_max {
        return Err(AppError::invalid(format!(
            "text must be 1 to {} characters",
            s.text_max
        )));
    }
    if tting_task_manager_scrub::has_secret(text) {
        return Err(AppError::forbidden("the message contains a secret value")
            .with_key("server.error.message_has_secret", Default::default()));
    }
    let db = ctx.app_sqlite()?;
    let (kind, account, payload) = (s.kind, d.account.to_string(), d.payload.clone());
    let held = db
        .read(move |c| {
            all(
                c,
                &format!(
                    "SELECT {COLS} FROM outputs WHERE kind = ?1 AND account = ?2 AND state = 'held' AND {ALIVE}"
                ),
                (kind, account),
                OutputRow::from_row,
            )
        })
        .await?;
    if let Some(same) = held.into_iter().find(|r| r.payload == payload) {
        return Ok(same.id);
    }
    let room = d.payload["room"].clone();
    let o = NewOutput {
        target: s.target.into(),
        kind: s.kind.into(),
        task_id: d.task_id,
        run_id: d.run_id,
        account: Some(d.account.to_string()),
        payload: d.payload,
        idempotency_key: new_id(),
        held: true,
    };
    let id = enqueue(db, &o).await?;
    ctx.events.changed("outputs");
    ctx.events.notice_about(
        &format!("{}:{id}", s.target),
        NoticeLevel::Info,
        s.waiting,
        json!({"room": room}),
        Some(route(&id)),
    );
    Ok(id)
}

/// 화면에서 누른 글을 내보내기 시작한다. 두 번 눌러도 한 번만 시작된다.
pub(crate) async fn start<F>(
    ctx: &Arc<Ctx>,
    s: &'static Service,
    row: OutputRow,
    send: F,
) -> AppResult<()>
where
    F: Future<Output = AppResult<Went>> + Send + 'static,
{
    let key = row.id.clone();
    ctx.app_sqlite()?
        .write(move |tx| {
            let n = exec(
                tx,
                &format!(
                    "UPDATE outputs SET state = 'sending', attempts = attempts + 1, last_error = NULL, result = NULL
                     WHERE id = ?1 AND state = 'held' AND {ALIVE}"
                ),
                [&key],
            )?;
            if n == 0 {
                let now = get_in(tx, &key)?;
                if now.state == "held" {
                    return Err(crate::of_deleted());
                }
                return Err(AppError::conflict(format!("already {}", now.state)));
            }
            Ok(())
        })
        .await?;
    ctx.events.changed("outputs");
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let went = send.await;
        if let Err(e) = finish(&ctx, s, &row, went).await {
            tracing::error!(error = %e, target = s.target, "message result not saved");
        }
    });
    Ok(())
}

async fn finish(ctx: &Ctx, s: &Service, row: &OutputRow, went: AppResult<Went>) -> AppResult<()> {
    let (db, id) = (ctx.app_sqlite()?, row.id.as_str());
    let notice = match went {
        Ok(Went::Out(result)) => {
            set_state(db, id, "sent", None, Some(result)).await?;
            ctx.events.changed("outputs");
            return Ok(());
        }
        Ok(Went::Unknown) => {
            let r = json!({"uncertain": true});
            set_state(db, id, "failed", Some("no proof that it was sent"), Some(r)).await?;
            s.uncertain
        }
        Err(e) => {
            let text = tting_task_manager_scrub::scrubbed_line(e.text(), ERROR_CHARS);
            tracing::warn!(id, error = %text, target = s.target, "message not sent");
            let r = json!({"error": {"message": text, "key": e.key(), "vars": e.vars()}});
            set_state(db, id, "held", Some(&text), Some(r)).await?;
            s.not_sent
        }
    };
    ctx.events.changed("outputs");
    ctx.events.notice(
        NoticeLevel::Error,
        notice,
        json!({"room": row.payload["room"]}),
        Some(route(id)),
    );
    Ok(())
}
