//! 바깥 에이전트용 MCP(`/mcp/connect`): 할 일 · 대화 · Run 을 자원별 도구로 낸다.
//! 동작은 전부 기존 RPC(`app.*` · `chat.*` · `runs.*`)를 부른다. 설명은 `skills/app-sessions/connect-mcp-tools/SKILL.md`.

mod chat;
mod shared;

pub use shared::shared_tools;

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    Arg, GuideHook, ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, integer,
    limit_arg, list_limit, req, require_str, str_arg, string,
};
use tting_task_manager_model::catalog;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;
use tting_task_manager_skills::Skills;

const PRIORITIES: [&str; 4] = ["P0", "P1", "P2", "P3"];
/// 바깥에서 고를 수 있는 처리 결정 (끝내기는 `report_task(kind=done)`).
const DECIDE_ACTIONS: [&str; 4] = ["tomorrow", "date", "today", "ignore"];
/// `app.search` 섹션 중 RPC 가 직접 채우는 것.
const SEARCH_SECTIONS: [&str; 6] = ["tasks", "runs", "chats", "days", "memos", "pages"];
const ROOM_KINDS: [&str; 3] = ["app", "run", "all"];
const CHAT_ACTIONS: [&str; 9] = [
    "set_done",
    "set_model",
    "set_topic",
    "resume",
    "leave_interrupted",
    "delete",
    "create_topic",
    "rename_topic",
    "delete_topic",
];

#[derive(Clone)]
struct Connect {
    ctx: Arc<Ctx>,
    rpc: Arc<Rpc>,
}

type Summary = fn(&Value) -> String;
/// RPC 하나를 인자 그대로 부르는 도구: (도구, RPC, 인자, 요약).
type Forward = (&'static str, &'static str, Vec<Arg>, Summary);

/// 활동 기록에 사람이 아니라 AI 가 한 일로 남게 한다.
fn signed(mut a: Value) -> Value {
    if let Some(m) = a.as_object_mut() {
        m.insert("_via".into(), json!({"agent": true}));
    }
    a
}

fn count(v: &Value) -> usize {
    v["items"].as_array().map_or(0, Vec::len)
}

fn item_line(v: &Value) -> String {
    format!(
        "{} {} [{}]",
        v["ref"].as_str().unwrap_or_default(),
        v["title"].as_str().unwrap_or_default(),
        v["status"].as_str().unwrap_or("-")
    )
}

fn run_line(v: &Value) -> String {
    format!(
        "Run {} ({})",
        v["id"].as_str().unwrap_or_default(),
        v["state"].as_str().unwrap_or("-")
    )
}

fn forwards() -> Vec<Forward> {
    let task = || req("ref", string());
    let session = || req("session", string());
    let run = || req("run", string());
    let statuses = || enumeration(&tting_task_manager_app::tasks::STATUSES);
    vec![
        (
            "list_tasks",
            "app.tasks",
            vec![
                arg("workspace", string()),
                arg("project", string()),
                arg("kind", enumeration(&["task", "note"])),
                arg("status", string()),
                arg("topic", string()),
                arg("q", string()),
                limit_arg(),
            ],
            |v| format!("{} tasks", count(v)),
        ),
        ("get_task", "app.item", vec![task()], |v| {
            let live = v["live_runs"].as_array().map_or(0, Vec::len);
            format!("{} · {live} live runs", item_line(&v["item"]))
        }),
        (
            "get_today",
            "app.today",
            vec![arg("workspace", string())],
            |v| {
                let s = &v["summary"];
                format!(
                    "Requests {} · Check {} · Waiting {}",
                    s["requests"], s["check"], s["waiting"]
                )
            },
        ),
        (
            "create_task",
            "app.capture",
            vec![
                req("title", string()),
                arg("body", string()),
                arg("status", statuses()),
                arg("priority", enumeration(&PRIORITIES)),
                arg("due", string()),
                arg("tags", array_of(string())),
                arg("kind", enumeration(&["task", "note"])),
                arg("workspace", string()),
                arg("project", string()),
                arg("assignee", string()),
            ],
            |v| format!("Created: {}", item_line(v)),
        ),
        (
            "update_task",
            "app.update",
            vec![
                task(),
                arg("title", string()),
                arg("body", string()),
                arg("priority", string()),
                arg("due", string()),
                arg("tags", array_of(string())),
                arg("project", string()),
                arg("assignee", string()),
            ],
            |v| format!("Updated: {}", item_line(v)),
        ),
        (
            "move_task",
            "app.move",
            vec![task(), req("status", statuses())],
            |v| format!("Moved: {}", item_line(v)),
        ),
        (
            "decide_task",
            "app.decide",
            vec![
                task(),
                req("action", enumeration(&DECIDE_ACTIONS)),
                arg("until", string()),
                arg("reason", string()),
            ],
            |v| format!("Decided: {}", item_line(&v["item"])),
        ),
        (
            "report_task",
            "app.report",
            vec![
                task(),
                req(
                    "kind",
                    enumeration(&tting_task_manager_app::finish::REPORT_KINDS),
                ),
                req("text", string()),
            ],
            |v| {
                let n = v["outputs"].as_array().map_or(0, Vec::len);
                format!("Reported: {} · {n} outputs queued", item_line(&v["item"]))
            },
        ),
        (
            "search_all",
            "app.search",
            vec![
                req("q", string()),
                arg("sections", array_of(enumeration(&SEARCH_SECTIONS))),
                limit_arg(),
            ],
            |v| {
                let counts: Vec<String> = v["sections"]
                    .as_object()
                    .map(|m| {
                        m.iter()
                            .filter_map(|(k, x)| x.as_array().map(|a| format!("{k} {}", a.len())))
                            .collect()
                    })
                    .unwrap_or_default();
                format!("Search: {}", counts.join(" · "))
            },
        ),
        (
            "create_chat",
            "chat.create",
            vec![
                arg("task", string()),
                arg("model", string()),
                arg("title", string()),
                arg("workspace", string()),
                arg("topic", string()),
            ],
            |v| {
                format!(
                    "Chat {} (model {})",
                    v["id"].as_str().unwrap_or_default(),
                    v["model"].as_str().unwrap_or("-")
                )
            },
        ),
        ("stop_chat", "chat.stop", vec![session()], |v| {
            if v["stopped"] == true {
                "Stopped the reply".into()
            } else {
                "No reply is running".into()
            }
        }),
        (
            "answer_approval",
            "chat.approve",
            vec![
                session(),
                req("request_id", string()),
                req("allow", boolean()),
            ],
            |_| "Answered the approval request".into(),
        ),
        (
            "list_runs",
            "runs.list",
            vec![arg("task", string()), arg("state", string()), limit_arg()],
            |v| format!("{} runs", count(v)),
        ),
        (
            "start_run",
            "runs.start",
            vec![
                req("task", string()),
                req("note", string()),
                arg("role", string()),
                arg("model", string()),
            ],
            run_line,
        ),
        (
            "reply_run",
            "runs.reply",
            vec![run(), req("text", string())],
            run_line,
        ),
        ("stop_run", "runs.stop", vec![run()], run_line),
        ("restart_run", "runs.restart", vec![run()], run_line),
        ("accept_run", "runs.accept", vec![run()], run_line),
        ("discard_run", "runs.discard", vec![run()], run_line),
    ]
}

fn register_forwards(
    c: &Connect,
    skills: &Skills,
    reg: &mut ToolRegistry,
    list: Vec<Forward>,
) -> AppResult<()> {
    for (name, method, args, summarize) in list {
        let limited = args.iter().any(|a| a.name == "limit");
        reg.define_with(c, skills, name, args, move |c, mut a, _| async move {
            let n = list_limit(&a);
            if limited && let Some(m) = a.as_object_mut() {
                m.insert("limit".into(), json!(n));
            }
            let v = c.rpc.call(method, signed(a)).await?;
            Ok(ToolOutput::new(summarize(&v), v))
        })?;
    }
    Ok(())
}

/// 바깥 에이전트에게 앱 언어를 알리는 글.
pub fn guide(ctx: &Arc<Ctx>) -> GuideHook {
    let ctx = ctx.clone();
    Arc::new(move || {
        let slots = tting_task_manager_skills::slots! {"language" => ctx.lang_label()};
        let skills = ctx.skills.get();
        skills
            .render("app-sessions/connect-mcp-tools", "guide", &slots)
            .inspect_err(|e| tracing::warn!(error = %e, "connect guide missing"))
            .ok()
    })
}

/// `/mcp/connect` 도구. `rpc` 는 앱 서버가 만든 것(`app.*` · `chat.*` · `runs.*` 포함)을 받는다.
pub fn tools(ctx: Arc<Ctx>, rpc: Arc<Rpc>, reg: &mut ToolRegistry) -> AppResult<()> {
    let c = Connect {
        ctx: ctx.clone(),
        rpc,
    };
    let skills = ctx.skills.get();

    register_forwards(&c, &skills, reg, forwards())?;

    reg.define_with(
        &c,
        &skills,
        "edit_chat",
        vec![
            arg("session", string()),
            req("action", enumeration(&CHAT_ACTIONS)),
            arg("done", boolean()),
            arg("model", string()),
            arg("topic", string()),
            arg("title", string()),
            arg("workspace", string()),
        ],
        |c, a, _| async move {
            let session = || require_str(&a, "session");
            let topic = || require_str(&a, "topic");
            let title = || require_str(&a, "title");
            let (method, args) = match require_str(&a, "action")? {
                "set_done" => {
                    let done = a["done"].as_bool().unwrap_or(true);
                    (
                        "chat.set_done",
                        json!({"session": session()?, "done": done}),
                    )
                }
                "set_model" => (
                    "chat.set_model",
                    json!({"session": session()?, "model": require_str(&a, "model")?}),
                ),
                "set_topic" => (
                    "chat.set_topic",
                    json!({"session": session()?, "topic": str_arg(&a, "topic")}),
                ),
                "resume" => ("chat.resume", json!({"session": session()?})),
                "leave_interrupted" => ("chat.leave_interrupted", json!({"session": session()?})),
                "delete" => ("chat.delete", json!({"session": session()?})),
                "create_topic" => (
                    "chat.save_topic",
                    json!({"title": title()?, "workspace": str_arg(&a, "workspace")}),
                ),
                "rename_topic" => (
                    "chat.save_topic",
                    json!({"id": topic()?, "title": title()?}),
                ),
                "delete_topic" => ("chat.delete_topic", json!({"id": topic()?})),
                x => return Err(AppError::invalid(format!("unknown action: {x}"))),
            };
            let v = c.rpc.call(method, args).await?;
            Ok(ToolOutput::new("Changed the chat", v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_chats",
        vec![
            arg("task", string()),
            arg("date", string()),
            arg("kind", enumeration(&ROOM_KINDS)),
            limit_arg(),
        ],
        |c, mut a, _| async move {
            a["limit"] = json!(list_limit(&a));
            let of_task = str_arg(&a, "task").is_some();
            let mut v = c.rpc.call("chat.rooms", a).await?;
            if !of_task {
                v["topics"] = c.rpc.call("chat.topics", json!({})).await?["items"].take();
            }
            Ok(ToolOutput::new(format!("{} chats", count(&v)), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "get_run",
        vec![req("run", string()), limit_arg()],
        |c, a, _| async move {
            let mut v = c
                .rpc
                .call("runs.get", json!({"run": require_str(&a, "run")?}))
                .await?;
            if let Some(msgs) = v["messages"].as_array_mut() {
                let keep = usize::try_from(list_limit(&a)).unwrap_or(msgs.len());
                let drop = msgs.len().saturating_sub(keep);
                msgs.drain(..drop);
            }
            Ok(ToolOutput::new(run_line(&v), v))
        },
    )?;
    reg.define_with(&c, &skills, "list_models", vec![], |c, _, _| async move {
        let m = c.ctx.config().models;
        let (chat, system) = (catalog::choices(&m), catalog::system(&m));
        let line = format!(
            "{} chat models · default {}",
            chat.len(),
            system.conversation
        );
        let v = json!({
            "chat_models": chat,
            "model_efforts": catalog::current().efforts(),
            "system_models": system,
        });
        Ok(ToolOutput::new(line, v))
    })?;
    reg.define_with(
        &c,
        &skills,
        "get_chat",
        vec![
            req("session", string()),
            arg("before_seq", integer()),
            limit_arg(),
        ],
        |c, a, _| async move { chat::get(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "send_chat_message",
        vec![
            req("session", string()),
            req("text", string()),
            arg("wait", boolean()),
            arg("timeout_secs", integer()),
        ],
        |c, a, _| async move { chat::send(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_approvals",
        vec![arg("session", string())],
        |c, a, _| async move { chat::approvals(&c, str_arg(&a, "session")).await },
    )?;
    Ok(())
}
