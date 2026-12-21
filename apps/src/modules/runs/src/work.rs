//! Work Delegation: 외부 에이전트가 Run·Chat·Task 를 보고 움직이는 도구.
//! 같은 동작을 MCP(`/mcp/work` · `/mcp`) · RPC(`work.*`) 로 낸다. `call` 은 MCP 만.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_app::tasks;
use tting_task_manager_base::{AppError, AppResult, refs::to_ref};
use tting_task_manager_config::WorkArea;
use tting_task_manager_mcp::{
    Arg, ToolOutput, ToolRegistry, arg, boolean, enumeration, limit_arg, object, req, require_str,
    str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

use crate::model::{self, NewRun};
use crate::service::service;

const RUN_ACTIONS: [&str; 12] = [
    "list",
    "of_task",
    "start",
    "reply",
    "stop",
    "restart",
    "restart_session",
    "approve",
    "accept",
    "discard",
    "delete",
    "undelete",
];
const CHAT_ACTIONS: [&str; 10] = [
    "rooms",
    "processes",
    "create",
    "room_of_task",
    "send",
    "stop",
    "approve",
    "set_model",
    "set_done",
    "delete",
];

async fn messages(ctx: &Arc<Ctx>, session: &str, limit: i64) -> AppResult<Value> {
    Ok(json!(
        tting_task_manager_chat::store::messages(ctx.app_sqlite()?, session, None, limit).await?
    ))
}

async fn overview(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let m = ctx.config().models;
    let runs: Vec<Value> = model::list(pool, &model::ListFilter { state: Some("live".into()), limit: Some(100), ..Default::default() })
        .await?
        .iter()
        .map(|r| json!({"id": r.id, "task": to_ref(&r.task_id), "state": r.state, "role": r.role, "session": r.session_id, "waiting_for": r.waiting_for}))
        .collect();
    let rooms: Vec<Value> = tting_task_manager_chat::store::list(pool, &tting_task_manager_chat::store::RoomFilter { limit: Some(20), ..Default::default() })
        .await?
        .iter()
        .map(|s| json!({"id": s.id, "title": s.title, "task": s.task_id.as_deref().map(to_ref), "model": s.model, "turns": s.turns, "last_at": s.last_at}))
        .collect();
    let today: Vec<Value> = tasks::list(pool, &tasks::ListFilter { status: Some("open".into()), limit: Some(50), ..Default::default() })
        .await?
        .iter()
        .map(|t| json!({"ref": t.r#ref(), "title": t.title, "status": t.status, "priority": t.priority, "due": t.due}))
        .collect();
    Ok(json!({
        "system_models": m.system(),
        "processes": tting_task_manager_chat::engine(ctx).processes(),
        "runs": runs, "rooms": rooms, "tasks": today,
    }))
}

async fn inspect(ctx: &Arc<Ctx>, a: &Value) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let target = require_str(a, "target")?;
    let limit = a.get("limit").and_then(Value::as_i64).unwrap_or(100);
    let id = target.trim_start_matches('#');
    if let Ok(run) = model::get(pool, id).await {
        let msgs = match &run.session_id {
            Some(sid) => messages(ctx, sid, limit).await?,
            None => json!([]),
        };
        let mut v = json!({"type": "run", "run": run.to_json(), "messages": msgs});
        if let (Some(t), Some(sid)) = (str_arg(a, "trace"), &run.session_id) {
            v["trace"] = tting_task_manager_chat::trace_of(ctx, sid, t).await?;
        }
        return Ok(v);
    }
    if let Ok(sess) = tting_task_manager_chat::store::get(pool, id).await {
        let mut v = json!({"type": "session", "session": tting_task_manager_chat::session_json(ctx, &sess), "messages": messages(ctx, id, limit).await?});
        if let Some(t) = str_arg(a, "trace") {
            v["trace"] = tting_task_manager_chat::trace_of(ctx, id, t).await?;
        }
        return Ok(v);
    }
    let task = tasks::resolve(pool, target).await?;
    let runs: Vec<Value> = model::list(
        pool,
        &model::ListFilter {
            task: Some(task.id.clone()),
            limit: Some(50),
            ..Default::default()
        },
    )
    .await?
    .iter()
    .map(|r| r.to_json())
    .collect();
    let chat = tting_task_manager_chat::store::task_chat(pool, &task.id).await?;
    let chat_msgs = match &chat {
        Some(c) => messages(ctx, &c.id, limit).await?,
        None => json!([]),
    };
    Ok(
        json!({"type": "task", "task": task.to_json(), "runs": runs, "chat": chat.map(|c| c.to_json()), "chat_messages": chat_msgs}),
    )
}

fn engine_cmd(ctx: &Arc<Ctx>, a: &Value) -> AppResult<Value> {
    let effort = || ctx.config().effort_for(WorkArea::Run, None);
    match str_arg(a, "action").unwrap_or("get") {
        "get" => {
            let m = ctx.config().models;
            Ok(
                json!({"run": m.run_model(), "configured": m.run, "conversation": m.conversation, "effort": effort()}),
            )
        }
        "set" => {
            let model = str_arg(a, "model").unwrap_or("");
            tting_task_manager_chat::set_system_model(ctx, "run", model, None)?;
            Ok(json!({"run": ctx.config().models.run_model(), "effort": effort()}))
        }
        x => Err(AppError::invalid(format!("unknown action: {x}"))),
    }
}

/// Claude Run/Chat → 다른 엔진(보통 `agy:<id>`)으로 이월.
async fn handoff(ctx: &Arc<Ctx>, a: &Value) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let target = require_str(a, "target")?.trim_start_matches('#');
    let model = require_str(a, "model")?;
    if !tting_task_manager_base::chat_models::is_valid_model_setting(model) {
        return Err(AppError::invalid(format!("invalid model: {model}")));
    }
    let svc = service(ctx);
    let (session, run) = match model::get(pool, target).await {
        Ok(r) => (
            r.session_id
                .clone()
                .ok_or_else(|| AppError::conflict("the run has not started yet"))?,
            Some(r),
        ),
        Err(_) => (
            tting_task_manager_chat::store::get(pool, target).await?.id,
            None,
        ),
    };
    svc.driver().handoff(&session, model).await?;
    let msg = ctx.skills.get().render(
        "delegated-runs/run-handoff-message",
        "message",
        &tting_task_manager_skills::slots! {"model" => model},
    )?;
    match run {
        Some(r) => {
            model::patch(pool, &r.id, &json!({"model": model})).await?;
            if !r.is_live() || r.state == "waiting" {
                svc.reply(&r.id, &msg).await?;
            } else {
                svc.driver()
                    .send(&session, &msg, json!({"auto": "handoff", "run": r.id}))
                    .await?;
            }
        }
        None => {
            svc.driver()
                .send(&session, &msg, json!({"auto": "handoff"}))
                .await?
        }
    }
    Ok(json!({"session": session, "model": model, "carried_over": true}))
}

async fn run_control(ctx: &Arc<Ctx>, a: &Value) -> AppResult<Value> {
    let svc = service(ctx);
    let pool = ctx.app_sqlite()?;
    let action = require_str(a, "action")?;
    let run = || require_str(a, "run");
    Ok(match action {
        "list" => {
            json!({"items": model::list(pool, &model::ListFilter { state: str_arg(a, "state").map(String::from), limit: a.get("limit").and_then(Value::as_i64), ..Default::default() }).await?})
        }
        "of_task" => {
            json!({"items": model::list(pool, &model::ListFilter { task: Some(require_str(a, "task")?.into()), limit: Some(100), ..Default::default() }).await?})
        }
        "start" => svc
            .request(NewRun {
                task_id: tting_task_manager_base::refs::parse_ref(require_str(a, "task")?)?,
                note: require_str(a, "note")?.into(),
                role: str_arg(a, "role").map(String::from),
                model: str_arg(a, "model").map(String::from),
                origin: "app".into(),
                ..Default::default()
            })
            .await?
            .to_json(),
        "reply" => svc.reply(run()?, require_str(a, "text")?).await?.to_json(),
        "stop" => svc.stop(run()?).await?.to_json(),
        "restart" => svc.restart(run()?).await?.to_json(),
        "restart_session" => svc.restart_session(run()?).await?,
        "accept" => svc.accept(run()?).await?.to_json(),
        "discard" => svc.discard(run()?).await?.to_json(),
        "delete" => {
            svc.delete(run()?).await?;
            json!({"ok": true})
        }
        "undelete" => svc.undelete(run()?).await?.to_json(),
        "approve" => {
            let r = model::get(pool, run()?).await?;
            let sid = r
                .session_id
                .ok_or_else(|| AppError::conflict("no session"))?;
            tting_task_manager_chat::engine(ctx).approve(
                &sid,
                require_str(a, "request_id")?,
                a.get("allow").and_then(Value::as_bool).unwrap_or(true),
            )?;
            json!({"ok": true})
        }
        x => {
            return Err(AppError::invalid(format!(
                "unknown action: {x} ({})",
                RUN_ACTIONS.join("|")
            )));
        }
    })
}

async fn chat_control(ctx: &Arc<Ctx>, a: &Value) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let eng = tting_task_manager_chat::engine(ctx);
    let action = require_str(a, "action")?;
    let session = || require_str(a, "session");
    Ok(match action {
        "rooms" => {
            let items: Vec<Value> = tting_task_manager_chat::store::list(
                pool,
                &tting_task_manager_chat::store::RoomFilter {
                    limit: a.get("limit").and_then(Value::as_i64),
                    ..Default::default()
                },
            )
            .await?
            .iter()
            .map(|x| tting_task_manager_chat::session_json(ctx, x))
            .collect();
            json!({"items": items})
        }
        "processes" => json!({"items": eng.processes()}),
        "create" => tting_task_manager_chat::session_json(
            ctx,
            &tting_task_manager_chat::create_room(
                ctx,
                str_arg(a, "task"),
                str_arg(a, "model"),
                str_arg(a, "title"),
                str_arg(a, "workspace"),
            )
            .await?,
        ),
        "room_of_task" => {
            let t = tting_task_manager_base::refs::parse_ref(require_str(a, "task")?)?;
            match tting_task_manager_chat::store::task_chat(pool, &t).await? {
                Some(x) => tting_task_manager_chat::session_json(ctx, &x),
                None => Value::Null,
            }
        }
        "send" => {
            eng.send(session()?, require_str(a, "text")?, json!({"via": "work"}))
                .await?;
            json!({"ok": true})
        }
        "stop" => json!({"stopped": eng.stop(session()?)}),
        "approve" => {
            eng.approve(
                session()?,
                require_str(a, "request_id")?,
                a.get("allow").and_then(Value::as_bool).unwrap_or(true),
            )?;
            json!({"ok": true})
        }
        "set_model" => tting_task_manager_chat::session_json(
            ctx,
            &tting_task_manager_chat::set_model(ctx, session()?, require_str(a, "model")?).await?,
        ),
        "set_done" => {
            tting_task_manager_chat::store::set_done(
                pool,
                session()?,
                a.get("done").and_then(Value::as_bool).unwrap_or(true),
            )
            .await?;
            json!({"ok": true})
        }
        "delete" => {
            tting_task_manager_chat::delete_room(ctx, session()?).await?;
            json!({"ok": true})
        }
        x => {
            return Err(AppError::invalid(format!(
                "unknown action: {x} ({})",
                CHAT_ACTIONS.join("|")
            )));
        }
    })
}

async fn task_board(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let items = tasks::list(
        ctx.app_sqlite()?,
        &tasks::ListFilter {
            status: Some("open".into()),
            limit: Some(500),
            ..Default::default()
        },
    )
    .await?;
    let mut board = serde_json::Map::new();
    for col in ["backlog", "todo", "in_progress", "in_review"] {
        let v: Vec<Value> = items
            .iter()
            .filter(|t| tasks::status_of(t) == col)
            .map(|t| json!({"ref": t.r#ref(), "title": t.title, "priority": t.priority, "due": t.due, "finish_ask": t.meta.get("finish_ask")}))
            .collect();
        board.insert(col.into(), Value::Array(v));
    }
    Ok(Value::Object(board))
}

async fn dispatch(ctx: &Arc<Ctx>, name: &str, a: Value) -> AppResult<Value> {
    match name {
        "overview" => overview(ctx).await,
        "inspect" => inspect(ctx, &a).await,
        "trace" => {
            tting_task_manager_chat::trace_of(
                ctx,
                require_str(&a, "session")?,
                require_str(&a, "tool_id")?,
            )
            .await
        }
        "engine" => engine_cmd(ctx, &a),
        "handoff" => handoff(ctx, &a).await,
        "run_control" => run_control(ctx, &a).await,
        "chat_control" => chat_control(ctx, &a).await,
        "task_board" => task_board(ctx).await,
        x => Err(AppError::not_found(format!("work tool {x}"))),
    }
}

fn specs() -> Vec<(&'static str, Vec<Arg>)> {
    vec![
        ("overview", vec![]),
        (
            "inspect",
            vec![req("target", string()), arg("trace", string()), limit_arg()],
        ),
        (
            "trace",
            vec![req("session", string()), req("tool_id", string())],
        ),
        (
            "engine",
            vec![
                arg("action", enumeration(&["get", "set"])),
                arg("model", string()),
            ],
        ),
        (
            "handoff",
            vec![req("target", string()), req("model", string())],
        ),
        (
            "run_control",
            vec![
                req("action", enumeration(&RUN_ACTIONS)),
                arg("run", string()),
                arg("task", string()),
                arg("text", string()),
                arg("note", string()),
                arg("role", string()),
                arg("model", string()),
                arg("state", string()),
                arg("request_id", string()),
                arg("allow", boolean()),
                limit_arg(),
            ],
        ),
        (
            "chat_control",
            vec![
                req("action", enumeration(&CHAT_ACTIONS)),
                arg("session", string()),
                arg("task", string()),
                arg("text", string()),
                arg("model", string()),
                arg("title", string()),
                arg("request_id", string()),
                arg("allow", boolean()),
                arg("done", boolean()),
                limit_arg(),
            ],
        ),
        ("task_board", vec![]),
    ]
}

/// `/mcp/work` 도구. `work_call` 은 앱 서버의 RPC 를 그대로 부른다.
pub fn work_tools(ctx: Arc<Ctx>, rpc: Arc<Rpc>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    for (name, args) in specs() {
        reg.define_with(
            &ctx,
            &skills,
            &format!("work_{name}"),
            args,
            move |c, a, _| async move {
                let v = dispatch(&c, name, a).await?;
                Ok(ToolOutput::new(format!("work_{name} done"), v))
            },
        )?;
    }
    reg.define_with(
        &ctx,
        &skills,
        "work_call",
        vec![req("method", string()), arg("args", object())],
        move |_, a, _| {
            let rpc = rpc.clone();
            async move {
                let method = require_str(&a, "method")?;
                let args = a.get("args").cloned().unwrap_or(json!({}));
                let v = rpc.call(method, args).await?;
                Ok(ToolOutput::new("work_call done", v))
            }
        },
    )
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    for (name, _) in specs() {
        r.handle(
            ctx,
            &format!("work.{name}"),
            move |c, a: Value| async move { dispatch(&c, name, a).await },
        );
    }
}
