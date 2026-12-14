//! 디자인 시안 미리보기 · 앵커 코멘트.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult, ids::new_id};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow};
use tting_os_runtime::Ctx;
use tting_os_skills::slots;

use crate::model;
use crate::service::service;

#[derive(Debug, Clone, Serialize, FromRow)]
pub(crate) struct Comment {
    pub id: String,
    pub task_id: String,
    pub n: i32,
    pub run_id: String,
    pub anchor: Option<String>,
    pub quote: Option<String>,
    pub body: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub sent_to: Option<String>,
    pub created_at: DateTime<Utc>,
}

const COLS: &str = "id, task_id, n, run_id, anchor, quote, body, sent_at, sent_to, created_at";

pub(crate) async fn comments(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Vec<Comment>> {
    sqlx::query_as::<_, Comment>(&format!(
        "SELECT {COLS} FROM preview_comments WHERE run_id = $1 ORDER BY n"
    ))
    .bind(run_id)
    .fetch_all(ctx.app()?)
    .await
    .map_err(db_err)
}

pub(crate) async fn add(
    ctx: &Arc<Ctx>,
    run_id: &str,
    anchor: Option<&str>,
    quote: Option<&str>,
    body: &str,
) -> AppResult<Comment> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::invalid("comment is empty"));
    }
    let pool = ctx.app()?;
    let run = model::get(pool, run_id).await?;
    let mut tx = pool.begin().await.map_err(db_err)?;
    tting_os_db::advisory_xact_lock(&mut tx, &format!("preview_n:{}", run.task_id)).await?;
    let c = sqlx::query_as::<_, Comment>(&format!(
        "INSERT INTO preview_comments (id, task_id, n, run_id, anchor, quote, body, created_at)
         VALUES ($1, $2, (SELECT COALESCE(max(n),0)+1 FROM preview_comments WHERE task_id = $2), $3, $4, $5, $6, now())
         RETURNING {COLS}"
    ))
    .bind(new_id())
    .bind(&run.task_id)
    .bind(run_id)
    .bind(anchor.filter(|s| !s.is_empty()))
    .bind(quote.filter(|s| !s.is_empty()))
    .bind(tting_os_scrub::scrub(body))
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    Ok(c)
}

/// 안 보낸 코멘트를 `preview-comments-message` 로 Run 세션에 보낸다.
pub(crate) async fn send(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Value> {
    let unsent: Vec<Comment> = comments(ctx, run_id)
        .await?
        .into_iter()
        .filter(|c| c.sent_at.is_none())
        .collect();
    if unsent.is_empty() {
        return Err(AppError::invalid("no comments to send"));
    }
    let lines: Vec<String> = unsent
        .iter()
        .map(|c| {
            let mut l = format!("- c{}", c.n);
            if let Some(a) = &c.anchor {
                l.push_str(&format!(" [data-anchor=\"{a}\"]"));
            }
            if let Some(q) = &c.quote {
                l.push_str(&format!(" 「{q}」"));
            }
            l.push_str(&format!(": {}", c.body));
            l
        })
        .collect();
    let msg = ctx.skills.get().render(
        "delegated-runs/preview-comments-message",
        "message",
        &slots! {"comments" => lines.join("\n")},
    )?;
    service(ctx).reply(run_id, &msg).await?;
    let ids: Vec<String> = unsent.iter().map(|c| c.id.clone()).collect();
    sqlx::query("UPDATE preview_comments SET sent_at = now(), sent_to = $2 WHERE id = ANY($1)")
        .bind(&ids)
        .bind(format!("run:{run_id}"))
        .execute(ctx.app()?)
        .await
        .map_err(db_err)?;
    Ok(json!({"sent": ids.len()}))
}

/// 시안 HTML (스크립트 제거본) + 반영된 코멘트(`data-addressed="c{n}"`).
pub(crate) async fn html(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Value> {
    let run = model::get(ctx.app()?, run_id).await?;
    let p = run
        .preview
        .ok_or_else(|| AppError::not_found("this run has no preview"))?;
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| AppError::not_found(format!("preview file {p}: {e}")))?;
    let addressed: Vec<String> = regex::Regex::new(r#"data-addressed="(c\d+)""#)
        .expect("re")
        .captures_iter(&raw)
        .map(|c| c[1].to_string())
        .collect();
    Ok(json!({"html": crate::rules::strip_scripts(&raw), "path": p, "addressed": addressed}))
}
