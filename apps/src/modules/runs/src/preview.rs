//! 디자인 시안 미리보기 · 앵커 코멘트.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult, ids::new_id};
use tting_os_db::rusqlite::{Row, params};
use tting_os_db::{Json, Ms, RowExt, all, exec, first};
use tting_os_runtime::Ctx;
use tting_os_skills::slots;

use crate::model;
use crate::service::service;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Comment {
    pub id: String,
    pub task_id: String,
    pub n: i64,
    pub run_id: String,
    pub anchor: Option<String>,
    pub quote: Option<String>,
    pub body: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub sent_to: Option<String>,
    pub created_at: DateTime<Utc>,
}

const COLS: &str = "id, task_id, n, run_id, anchor, quote, body, sent_at, sent_to, created_at";

impl Comment {
    fn from_row(r: &Row<'_>) -> tting_os_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            task_id: r.get("task_id")?,
            n: r.get("n")?,
            run_id: r.get("run_id")?,
            anchor: r.get("anchor")?,
            quote: r.get("quote")?,
            body: r.get("body")?,
            sent_at: r.time_opt("sent_at")?,
            sent_to: r.get("sent_to")?,
            created_at: r.time("created_at")?,
        })
    }
}

pub(crate) async fn comments(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Vec<Comment>> {
    let run_id = run_id.to_owned();
    ctx.app_sqlite()?
        .read(move |c| {
            all(
                c,
                &format!("SELECT {COLS} FROM preview_comments WHERE run_id = ?1 ORDER BY n"),
                [&run_id],
                Comment::from_row,
            )
        })
        .await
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
    let args = (
        run_id.to_owned(),
        anchor.filter(|s| !s.is_empty()).map(str::to_owned),
        quote.filter(|s| !s.is_empty()).map(str::to_owned),
        tting_os_scrub::scrub(body),
    );
    ctx.app_sqlite()?
        .write(move |tx| {
            let (run_id, anchor, quote, body) = args;
            let run = model::get_in(tx, &run_id)?;
            first(
                tx,
                &format!(
                    "INSERT INTO preview_comments (id, task_id, n, run_id, anchor, quote, body, created_at)
                     VALUES (?1, ?2, (SELECT COALESCE(max(n),0)+1 FROM preview_comments WHERE task_id = ?2), ?3, ?4, ?5, ?6, ?7)
                     RETURNING {COLS}"
                ),
                params![new_id(), run.task_id, run_id, anchor, quote, body, Ms::now()],
                Comment::from_row,
            )?
            .ok_or_else(|| AppError::internal("insert returned no row"))
        })
        .await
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
    let args = (Json(ids.clone()), format!("run:{run_id}"), Ms::now());
    ctx.app_sqlite()?
        .write(move |tx| {
            exec(
                tx,
                "UPDATE preview_comments SET sent_at = ?3, sent_to = ?2 WHERE id IN (SELECT value FROM json_each(?1))",
                args,
            )
        })
        .await?;
    Ok(json!({"sent": ids.len()}))
}

/// 시안 HTML (스크립트 제거본) + 반영된 코멘트(`data-addressed="c{n}"`).
pub(crate) async fn html(ctx: &Arc<Ctx>, run_id: &str) -> AppResult<Value> {
    let run = model::get(ctx.app_sqlite()?, run_id).await?;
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
