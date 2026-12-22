//! 앱 MCP 의 Run 도구: `run_request` · `list_runs` + Run 세션 6종 + 결과물 `preview_add` · `comments_answer`.
//! 설명은 `skills/app-sessions/app-mcp-tools-runs/SKILL.md`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult, refs::to_ref};
use tting_task_manager_mcp::{
    ToolCtx, ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, integer, limit_arg,
    list_limit, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;
use tting_task_manager_skills::slots;

use crate::model::{self, NewRun, Run};
use crate::preview;
use crate::rules;
use crate::service::service;

fn questions_schema() -> Value {
    array_of(json!({
        "type": "object",
        "properties": {"question": {"type": "string"}, "why": {"type": "string"}, "assumed": {"type": "string"}},
        "required": ["question", "why", "assumed"],
    }))
}

/// `run` 인자의 Run. 다른 세션의 Run 이면 거부한다.
async fn run_of(ctx: &Arc<Ctx>, a: &Value, tc: &ToolCtx) -> AppResult<Run> {
    let id = require_str(a, "run")?;
    let run = model::get(ctx.app_sqlite()?, id).await?;
    if let (Some(s), Some(rs)) = (&tc.session_id, &run.session_id)
        && s != rs
    {
        return Err(AppError::forbidden(format!(
            "not a run of this session: {id}"
        )));
    }
    if !matches!(run.state.as_str(), "planning" | "working" | "waiting") {
        return Err(AppError::conflict(format!(
            "run {id} is {} and can no longer change",
            run.state
        )));
    }
    Ok(run)
}

fn optional_text(a: &Value, k: &str) -> Option<String> {
    str_arg(a, k)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 할 일에 이미 티켓이 있으면 Run 이 물려받는다.
async fn adopt_ticket(ctx: &Arc<Ctx>, run: &Run) -> AppResult<Run> {
    if run.ticket_ref.is_some() {
        return Ok(run.clone());
    }
    let task = tasks::get(ctx.app_sqlite()?, &run.task_id).await?;
    let tref = task
        .meta
        .get("ticket_ref")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    // Linear 이슈에서 온 할 일은 그 이슈가 티켓이다 (댓글에서 온 것은 `T-1#comment-…`)
    let own = (task.source == "linear" && !task.source_id.contains('#'))
        .then_some(task.source_id.as_str());
    match tref.or(own) {
        Some(t) => {
            let url = task.meta.get("ticket_url").and_then(Value::as_str);
            let url = url.or(task.url.as_deref().filter(|_| tref.is_none()));
            model::patch(
                ctx.app_sqlite()?,
                &run.id,
                &json!({"ticket_ref": t, "ticket_url": url}),
            )
            .await
        }
        None => Ok(run.clone()),
    }
}

pub(crate) fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "run_request",
        vec![
            req("ref", string()),
            req("note", string()),
            arg("role", string()),
            arg("model", string()),
        ],
        run_request,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "list_runs",
        vec![arg("task", string()), arg("state", string()), limit_arg()],
        |c, a, _| list_runs(c, a),
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "run_plan",
        vec![
            req("run", string()),
            req("kind", enumeration(&rules::KINDS)),
            req("estimate_minutes", integer()),
            req("plan", string()),
            arg("project", string()),
        ],
        run_plan,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "run_ticket",
        vec![
            req("run", string()),
            req("title", string()),
            req("description", string()),
        ],
        run_ticket,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "run_workspace",
        vec![
            req("run", string()),
            req("project", string()),
            req("branch", string()),
        ],
        run_workspace,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "run_draft",
        vec![
            req("run", string()),
            req("title", string()),
            req("body", string()),
            arg("preview", string()),
            arg("outputs", array_of(string())),
            arg("questions", questions_schema()),
        ],
        run_draft,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "run_pr",
        vec![
            req("run", string()),
            req("pr_url", string()),
            req("summary", string()),
            arg("questions", questions_schema()),
        ],
        run_pr,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "run_done",
        vec![
            req("run", string()),
            req("summary", string()),
            arg("unfinished", boolean()),
            arg("cancel_task", boolean()),
            arg("outputs", array_of(string())),
            arg("questions", questions_schema()),
        ],
        run_done,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "preview_add",
        vec![
            req("path", string()),
            arg("action", enumeration(&["add", "remove"])),
            arg("ref", string()),
        ],
        preview_add,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "comments_answer",
        vec![
            req(
                "items",
                array_of(json!({
                    "type": "object",
                    "properties": {
                        "n": {"type": "integer"},
                        "state": {"type": "string", "enum": ["addressed", "declined"]},
                        "note": {"type": "string"},
                    },
                    "required": ["n", "state", "note"],
                })),
            ),
            arg("ref", string()),
        ],
        comments_answer,
    )?;
    Ok(())
}

/// `outputs` 인자의 경로들. 하나라도 틀리면 아무것도 넣지 않고 거절한다.
fn outputs_of(a: &Value) -> AppResult<Vec<String>> {
    let list: Vec<String> = a
        .get("outputs")
        .and_then(Value::as_array)
        .map(|v| {
            v.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    for p in &list {
        preview::check_output(p)?;
    }
    Ok(list)
}

async fn hand_outputs(c: &Arc<Ctx>, run: &Run, paths: &[String], tc: &ToolCtx) -> AppResult<()> {
    let seq = preview::last_seq(c, tc.session_id.as_deref()).await?;
    for p in paths {
        preview::hand(
            c,
            preview::Source {
                task_id: &run.task_id,
                run_id: Some(&run.id),
                session_id: None,
                seq,
            },
            p,
        )
        .await?;
    }
    Ok(())
}

/// 도구를 부른 세션의 할 일 (`ref` 가 있으면 그것).
async fn task_for(c: &Arc<Ctx>, a: &Value, tc: &ToolCtx) -> AppResult<String> {
    if let Some(r) = optional_text(a, "ref") {
        return tting_task_manager_base::refs::parse_ref(&r);
    }
    let Some(s) = tc.session_id.as_deref() else {
        return Err(AppError::invalid("ref is required outside a task session"));
    };
    preview::task_of_session(c, s)
        .await?
        .ok_or_else(|| AppError::invalid("this session has no task; pass ref"))
}

async fn preview_add(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let task_id = task_for(&c, &a, &tc).await?;
    let path = require_str(&a, "path")?;
    match optional_text(&a, "action").as_deref() {
        None | Some("add") => {}
        Some("remove") => {
            let id = preview::remove_path(&c, &task_id, path).await?;
            return Ok(ToolOutput::new(
                format!("Output removed from {}: {path}", to_ref(&task_id)),
                json!({"preview": id, "task": to_ref(&task_id), "removed": true}),
            ));
        }
        Some(x) => return Err(AppError::invalid(format!("unknown action: {x}"))),
    }
    let run_id = match tc.session_id.as_deref() {
        Some(s) => preview::run_of_session(&c, s).await?,
        None => None,
    };
    let seq = preview::last_seq(&c, tc.session_id.as_deref()).await?;
    let p = preview::hand(
        &c,
        preview::Source {
            task_id: &task_id,
            run_id: run_id.as_deref(),
            session_id: if run_id.is_some() {
                None
            } else {
                tc.session_id.as_deref()
            },
            seq,
        },
        path,
    )
    .await?;
    Ok(ToolOutput::new(
        format!("Output added to {}: {}", to_ref(&task_id), p.path),
        json!({"preview": p.id, "kind": p.kind, "task": to_ref(&task_id)}),
    ))
}

async fn comments_answer(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let task_id = task_for(&c, &a, &tc).await?;
    let items: Vec<preview::Answer> =
        serde_json::from_value(a.get("items").cloned().unwrap_or(Value::Null))
            .map_err(|e| AppError::invalid(format!("items: {e}")))?;
    let v = preview::answer(&c, &task_id, items).await?;
    let missing = v["missing"].as_array().map(Vec::len).unwrap_or(0);
    let summary = if missing > 0 {
        format!("Answers saved; unknown comment numbers: {}", v["missing"])
    } else {
        "Answers saved".to_string()
    };
    Ok(ToolOutput::new(summary, v))
}

async fn run_request(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let task_id = tting_task_manager_base::refs::parse_ref(require_str(&a, "ref")?)?;
    let run = service(&c)
        .request(NewRun {
            task_id: task_id.clone(),
            note: require_str(&a, "note")?.to_string(),
            role: optional_text(&a, "role"),
            model: optional_text(&a, "model"),
            origin: if tc.session_id.is_some() {
                "session".into()
            } else {
                "app".into()
            },
            ..Default::default()
        })
        .await?;
    // 자유 대화에서 맡겼으면 그 대화를 할 일에 붙인다
    if let Some(s) = &tc.session_id
        && let Err(e) =
            tting_task_manager_chat::store::link_task(c.app_sqlite()?, s, &task_id).await
    {
        tracing::warn!(session = %s, task = %task_id, error = %e, "link chat to task failed");
    }
    Ok(ToolOutput::new(
        format!("Run {} queued for {}", run.id, to_ref(&task_id)),
        json!({"run": run.id, "task": to_ref(&task_id), "state": run.state}),
    ))
}

async fn list_runs(c: Arc<Ctx>, a: Value) -> AppResult<ToolOutput> {
    let f = model::ListFilter {
        task: optional_text(&a, "task"),
        state: optional_text(&a, "state"),
        limit: Some(list_limit(&a)),
    };
    let items: Vec<Value> = model::list(c.app_sqlite()?, &f)
        .await?
        .iter()
        .map(|r| {
            json!({"id": r.id, "task": to_ref(&r.task_id), "state": r.state, "role": r.role, "kind": r.kind,
               "note": r.note.as_deref().map(|n| clip(n, 400)), "summary": r.summary, "pr_url": r.pr_url, "prs": r.prs,
               "waiting_for": r.waiting_for, "pending_result": r.pending_result, "started_at": r.started_at})
        })
        .collect();
    Ok(ToolOutput::new(
        format!("{} runs", items.len()),
        json!({"items": items}),
    ))
}

async fn run_plan(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let run = run_of(&c, &a, &tc).await?;
    let kind = require_str(&a, "kind")?;
    if !rules::KINDS.contains(&kind) {
        return Err(AppError::invalid(format!("unknown kind: {kind}")));
    }
    let est = a
        .get("estimate_minutes")
        .and_then(Value::as_i64)
        .ok_or_else(|| AppError::invalid("estimate_minutes is required"))?;
    if est < 0 {
        return Err(AppError::invalid("estimate_minutes must be 0 or more"));
    }
    let project = optional_text(&a, "project");
    if let Some(r) = &project {
        rules::check_project(r)?;
    }
    let pool = c.app_sqlite()?;
    let mut patch =
        json!({"kind": kind, "estimate_minutes": est, "plan": require_str(&a, "plan")?});
    if let Some(r) = project {
        patch["project"] = json!(r);
    }
    model::patch(pool, &run.id, &patch).await?;
    let run = if run.state == "planning" {
        model::set_state(pool, &run.id, "working", None).await?
    } else {
        model::get(pool, &run.id).await?
    };
    let run = adopt_ticket(&c, &run).await?;
    service(&c).emit(&run);
    let next = if rules::needs_ticket(run.estimate_minutes, run.ticket_ref.is_some(), &run.origin) {
        Some(c.skills.get().render(
            "delegated-runs/run-next-step-ticket-first",
            "message",
            &slots! {"run" => run.id.as_str()},
        )?)
    } else {
        None
    };
    let summary = match &next {
        Some(n) => format!("Plan received (working). Next: {n}"),
        None => "Plan received (working)".into(),
    };
    Ok(ToolOutput::new(
        summary,
        json!({"run": run.id, "state": run.state, "ticket_ref": run.ticket_ref, "next": next}),
    ))
}

/// outputs 큐에 Linear 이슈를 넣고 `ticket_wait` 동안 결과를 기다린다.
async fn run_ticket(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let run = adopt_ticket(&c, &run_of(&c, &a, &tc).await?).await?;
    if let Some(t) = &run.ticket_ref {
        return Ok(ToolOutput::new(
            format!("A ticket already exists: {t}"),
            json!({"ticket_ref": t, "ticket_url": run.ticket_url, "created": false}),
        ));
    }
    let pool = c.app_sqlite()?;
    let payload = json!({"title": tting_task_manager_scrub::scrub(require_str(&a, "title")?), "description": tting_task_manager_scrub::scrub(require_str(&a, "description")?)});
    let out_id = tting_task_manager_outputs::enqueue(
        pool,
        &tting_task_manager_outputs::NewOutput {
            target: "linear".into(),
            kind: "linear_create".into(),
            task_id: Some(run.task_id.clone()),
            run_id: Some(run.id.clone()),
            account: None,
            payload,
            idempotency_key: format!("run_ticket:{}", run.id),
            held: false,
        },
    )
    .await?;
    let wait = service(&c).ticket_wait;
    let t0 = Instant::now();
    loop {
        let row = tting_task_manager_outputs::get(pool, &out_id).await?;
        match (row.state.as_str(), row.result) {
            ("sent", Some(res)) => {
                let ident = res
                    .get("identifier")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let url = res.get("url").and_then(Value::as_str).map(String::from);
                let tref = format!("memory:issue/{ident}");
                model::patch(
                    pool,
                    &run.id,
                    &json!({"ticket_ref": tref, "ticket_url": url}),
                )
                .await?;
                tasks::set_meta(pool, &run.task_id, "ticket_ref", Some(json!(ident))).await?;
                if let Some(u) = &url {
                    tasks::set_meta(pool, &run.task_id, "ticket_url", Some(json!(u))).await?;
                }
                return Ok(ToolOutput::new(
                    format!("Created ticket {ident}"),
                    json!({"ticket_ref": tref, "ticket_url": url, "created": true}),
                ));
            }
            ("failed" | "canceled", _) => {
                return Err(AppError::unavailable(format!(
                    "ticket creation failed: {}",
                    row.last_error.unwrap_or(row.state)
                )));
            }
            _ => {}
        }
        if t0.elapsed() >= wait {
            return Ok(ToolOutput::new(
                format!(
                    "Ticket creation is still pending (output {out_id}). Continue without a ticket and mention this in the result tool"
                ),
                json!({"pending": true, "output": out_id, "enabled": c.config().outputs.enabled}),
            ));
        }
        tokio::time::sleep(Duration::from_secs(1).min(wait)).await;
    }
}

async fn run_workspace(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let run = adopt_ticket(&c, &run_of(&c, &a, &tc).await?).await?;
    if rules::needs_ticket(run.estimate_minutes, run.ticket_ref.is_some(), &run.origin) {
        return Err(AppError::conflict(
            "work over 60 minutes needs a ticket first (run_ticket)",
        ));
    }
    let project = require_str(&a, "project")?;
    let branch = require_str(&a, "branch")?;
    let path =
        crate::workspace::ensure_worktree(&c.paths, &c.config(), project, &run.id, branch).await?;
    let branch = crate::workspace::use_branch(&path, branch).await;
    let path_s = path.to_string_lossy().to_string();
    let run = model::patch(
        c.app_sqlite()?,
        &run.id,
        &json!({"project": project, "branch": branch, "worktree": path_s}),
    )
    .await?;
    service(&c).emit(&run);
    Ok(ToolOutput::new(
        format!(
            "Work folder: {path_s} (branch {branch}). Make every change in this folder with absolute paths"
        ),
        json!({"worktree": path_s, "project": project, "branch": branch}),
    ))
}

async fn run_draft(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let run = run_of(&c, &a, &tc).await?;
    let qs = rules::check_questions(a.get("questions"))?;
    let preview = optional_text(&a, "preview");
    if let Some(p) = &preview {
        rules::check_preview(p)?;
    }
    let mut outputs = outputs_of(&a)?;
    if let Some(p) = &preview {
        outputs.insert(0, p.clone());
    }
    let pool = c.app_sqlite()?;
    model::patch(
        pool,
        &run.id,
        &json!({"draft_title": require_str(&a, "title")?, "draft_body": require_str(&a, "body")?, "preview": preview, "questions": qs, "before_reply": null}),
    )
    .await?;
    hand_outputs(&c, &run, &outputs, &tc).await?;
    let run = model::set_state(pool, &run.id, "waiting", Some("draft")).await?;
    service(&c).emit(&run);
    c.events.notice_about(
        &format!("run:{}:waiting", run.id),
        NoticeLevel::Info,
        "server.notice.run_draft",
        json!({}),
        Some(json!({"screen": "rooms", "task": to_ref(&run.task_id)})),
    );
    Ok(ToolOutput::new(
        "Draft received (waiting: draft). Wait for the user's answer or comments",
        json!({"run": run.id, "state": run.state}),
    ))
}

async fn run_pr(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let run = run_of(&c, &a, &tc).await?;
    let qs = rules::check_questions(a.get("questions"))?;
    let url = require_str(&a, "pr_url")?.trim();
    rules::check_pr_url(url)?;
    let pool = c.app_sqlite()?;
    // 새로 한 일 없이 같은 PR 을 다시 냈다: 새 결과가 아니다
    if let Some(before) = &run.before_reply
        && run.pr_url.as_deref().map(|u| u.trim_end_matches('/')) == Some(url.trim_end_matches('/'))
        && !crate::follow::worked_since(&c, &run, before).await?
    {
        let run = service(&c).back_to_result(&run, before).await?;
        return Ok(ToolOutput::new(
            "This PR is already the result of this run and nothing new was made since, so the result stays as it was. Answer follow-up questions in plain text, without a result tool",
            json!({"run": run.id, "state": run.state, "pending_result": run.pending_result, "repeated": true}),
        ));
    }
    let summary = require_str(&a, "summary")?;
    crate::prs::add(pool, &run.id, url).await?;
    model::patch(
        pool,
        &run.id,
        &json!({"pr_url": url, "summary": summary, "questions": qs, "before_reply": null}),
    )
    .await?;
    model::set_state(pool, &run.id, "done", None).await?;
    let run = service(&c).settle(&run.id).await?;
    crate::workspace::cleanup(&c, &run);
    Ok(done_output(&run))
}

async fn run_done(c: Arc<Ctx>, a: Value, tc: ToolCtx) -> AppResult<ToolOutput> {
    let run = run_of(&c, &a, &tc).await?;
    let qs = rules::check_questions(a.get("questions"))?;
    let outputs = outputs_of(&a)?;
    hand_outputs(&c, &run, &outputs, &tc).await?;
    let flag = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
    let pool = c.app_sqlite()?;
    model::patch(
        pool,
        &run.id,
        &json!({"summary": require_str(&a, "summary")?, "questions": qs, "before_reply": null}),
    )
    .await?;
    let done = model::set_state(pool, &run.id, "done", None).await?;
    let svc = service(&c);
    let run = if flag("cancel_task") {
        tting_task_manager_app::finish::move_to(pool, &run.task_id, "canceled").await?;
        c.events.changed("tasks");
        svc.emit(&done);
        done
    } else if flag("unfinished") {
        svc.release_task(&done).await?;
        svc.emit(&done);
        done
    } else {
        svc.settle(&run.id).await?
    };
    crate::workspace::cleanup_if_clean(&c, &run);
    Ok(done_output(&run))
}

fn done_output(run: &Run) -> ToolOutput {
    let summary = if run.pending_result {
        "Run finished. Another run of the same task is still going, so the result is held"
    } else {
        "Run finished"
    };
    ToolOutput::new(
        summary,
        json!({"run": run.id, "state": run.state, "pending_result": run.pending_result}),
    )
}
