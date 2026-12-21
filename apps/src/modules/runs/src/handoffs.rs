//! Slack 🤖 맡기기: memory 수집기가 앱 MCP `slack_handoff` 를 부른다.
//!
//! `<channel>/<ts>` 로 멱등 (1글 1회). 결과: `queued`(할 일 + Run) · `baseline`(처음 읽을 때 이미 달려 있던 반응, Run 없음)
//! · `direct`(그 글의 할 일에 살아 있는 Run 이 있어 거기로 바로 넘김).

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_app::tasks::{self, NewTask};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult, refs::to_ref};
use tting_task_manager_db::rusqlite::Connection;
use tting_task_manager_db::{Store, exec, first, scalar};
use tting_task_manager_mcp::{ToolOutput, ToolRegistry, arg, boolean, req, string};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;
use tting_task_manager_skills::slots;

use crate::model::{self, NewRun};
use crate::service::service;

#[derive(Debug, Clone, Deserialize)]
struct HandoffArgs {
    channel: String,
    ts: String,
    url: Option<String>,
    #[serde(default)]
    text: String,
    author: Option<String>,
    #[serde(default)]
    baseline: bool,
}

type Handled = (String, Option<String>, Option<String>);

fn existing(c: &Connection, key: &str) -> AppResult<Option<Handled>> {
    first(
        c,
        "SELECT outcome, task_id, run_id FROM slack_handoffs WHERE key = ?1",
        [key],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
}

/// 이미 처리한 맡기기면 `Err(그 결과)`, 처음이면 `pending` 으로 선점한다.
async fn claim(db: &Store, key: &str) -> AppResult<Result<(), Handled>> {
    let key = key.to_owned();
    db.write(move |tx| {
        if let Some(h) = existing(tx, &key)? {
            return Ok(Err(h));
        }
        exec(
            tx,
            "INSERT INTO slack_handoffs (key, outcome) VALUES (?1, 'pending')",
            [&key],
        )?;
        Ok(Ok(()))
    })
    .await
}

fn answer(outcome: &str, task: Option<&str>, run: Option<&str>, duplicate: bool) -> Value {
    json!({"outcome": outcome, "task": task.map(to_ref), "task_id": task, "run": run, "duplicate": duplicate})
}

/// 맡기기 하나. 같은 글은 다시 와도 처음 결과를 돌려준다.
async fn handoff(ctx: &Arc<Ctx>, a: HandoffArgs) -> AppResult<Value> {
    let channel = a.channel.trim();
    let ts = a.ts.trim();
    if channel.is_empty() || ts.is_empty() {
        return Err(AppError::invalid("channel and ts are required"));
    }
    if channel.starts_with('D') {
        return Err(AppError::forbidden("direct messages are not handed off"));
    }
    let pool = ctx.app_sqlite()?;
    let key = format!("{channel}/{ts}");
    // 먼저 차지한다 (동시에 와도 하나만)
    if let Err((o, t, r)) = claim(pool, &key).await? {
        return Ok(answer(&o, t.as_deref(), r.as_deref(), true));
    }
    match run_handoff(ctx, channel, ts, &a).await {
        Ok((outcome, task, run)) => {
            let args = (key.clone(), outcome, task.clone(), run.clone());
            pool.write(move |tx| {
                exec(
                    tx,
                    "UPDATE slack_handoffs SET outcome = ?2, task_id = ?3, run_id = ?4 WHERE key = ?1",
                    args,
                )
            })
            .await?;
            if outcome != "baseline" {
                ctx.events.changed("tasks");
                ctx.events.notice(
                    NoticeLevel::Info,
                    "server.notice.handoff_received",
                    json!({}),
                    Some(json!({"screen": "rooms", "task": task.as_deref().map(to_ref)})),
                );
            }
            Ok(answer(outcome, task.as_deref(), run.as_deref(), false))
        }
        Err(e) => {
            // 다음에 다시 할 수 있게 차지를 푼다
            let undo = pool
                .write(move |tx| {
                    exec(
                        tx,
                        "DELETE FROM slack_handoffs WHERE key = ?1 AND outcome = 'pending'",
                        [&key],
                    )
                })
                .await;
            if let Err(u) = undo {
                tracing::warn!(error = %u, "release handoff claim failed");
            }
            Err(e)
        }
    }
}

async fn run_handoff(
    ctx: &Arc<Ctx>,
    channel: &str,
    ts: &str,
    a: &HandoffArgs,
) -> AppResult<(&'static str, Option<String>, Option<String>)> {
    if a.baseline {
        return Ok(("baseline", None, None));
    }
    let pool = ctx.app_sqlite()?;
    let source_id = format!("{channel}:{ts}");
    let sid = source_id.clone();
    let (found, tomb): (Option<String>, bool) = pool
        .read(move |c| {
            let found = first(
                c,
                "SELECT id FROM items WHERE source = 'slack' AND source_id = ?1 AND kind = 'task' AND invalid_at IS NULL",
                [&sid],
                |r| r.get(0),
            )?;
            let tomb = scalar(
                c,
                "SELECT EXISTS (SELECT 1 FROM task_tombstones WHERE source = 'slack' AND source_id = ?1)",
                [&sid],
            )?;
            Ok((found, tomb))
        })
        .await?;
    let svc = service(ctx);
    if let Some(tid) = &found {
        let task = tasks::get(pool, tid).await?;
        if task.is_open() {
            let live = model::list(
                pool,
                &model::ListFilter {
                    task: Some(tid.clone()),
                    state: Some("live".into()),
                    limit: Some(10),
                },
            )
            .await?;
            if let Some(r) = live.first() {
                // 이미 일하는 Run 에 그 글을 그대로 넘긴다
                if r.session_id.is_some() && r.state != "queued" {
                    let msg = note(ctx, a)?;
                    svc.reply(&r.id, &msg).await?;
                }
                return Ok(("direct", Some(tid.clone()), Some(r.id.clone())));
            }
        }
    }
    if tomb && found.is_none() {
        return Err(AppError::conflict(
            "this belongs to a deleted (merged) task",
        ));
    }
    let task_id = match found {
        Some(tid) => {
            let t = tasks::get(pool, &tid).await?;
            if !t.is_open() {
                tasks::set_status(pool, &tid, "todo").await?;
            }
            tid
        }
        None => {
            let first = a
                .text
                .lines()
                .find(|l| !l.trim().is_empty())
                .map(|l| clip(l.trim(), 80))
                .unwrap_or_else(|| format!("Slack 맡기기 {}", a.author.as_deref().unwrap_or("")));
            tasks::create(
                pool,
                NewTask {
                    title: tting_task_manager_scrub::scrub(&first),
                    // 글은 Run 명세(note)로만 넘긴다 (설명·원문 칸에 두 번 넣지 않는다)
                    body: None,
                    source: Some("slack".into()),
                    source_id: Some(source_id.clone()),
                    url: a.url.clone(),
                    workspace: Some(ctx.config().default_workspace().to_string()),
                    tags: vec!["handoff".into()],
                    meta: Some(json!({
                        "channel": channel, "ts": ts, "author": a.author,
                        "source_ref": format!("slack:{channel}/{ts}"),
                        "handoff": true,
                    })),
                    ..Default::default()
                },
            )
            .await?
            .id
        }
    };
    let run = svc
        .request(NewRun {
            task_id: task_id.clone(),
            note: note(ctx, a)?,
            origin: "slack".into(),
            ..Default::default()
        })
        .await?;
    Ok(("queued", Some(task_id), Some(run.id)))
}

/// Run 명세: 맡긴 글 (데이터로 구분).
fn note(ctx: &Ctx, a: &HandoffArgs) -> AppResult<String> {
    ctx.skills.get().render(
        "delegated-runs/slack-handoff-note",
        "note",
        &slots! {
            "author" => a.author.clone(),
            "url" => a.url.clone(),
            "text" => clip(&tting_task_manager_scrub::scrub(&a.text), crate::rules::START_NOTE_CHARS),
        },
    )
}

pub(crate) fn register(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "slack_handoff",
        vec![
            req("channel", string()),
            req("ts", string()),
            arg("url", string()),
            req("text", string()),
            arg("author", string()),
            arg("baseline", boolean()),
        ],
        |c, a, _| slack_handoff(c, a),
    )
}

async fn slack_handoff(c: Arc<Ctx>, a: Value) -> AppResult<ToolOutput> {
    let args: HandoffArgs = serde_json::from_value(a)
        .map_err(|e| AppError::invalid(format!("slack_handoff arguments: {e}")))?;
    let v = handoff(&c, args).await?;
    let dup = if v["duplicate"] == true {
        " (already handled)"
    } else {
        ""
    };
    Ok(ToolOutput::new(
        format!("Handoff {}{dup}", v["outcome"].as_str().unwrap_or("")),
        v,
    ))
}
