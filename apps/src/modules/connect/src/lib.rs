//! 바깥 에이전트용 MCP(`/mcp/connect`): 할 일 · 대화 · Run 을 자원별 도구로 낸다.
//! 동작은 전부 기존 RPC(`app.*` · `chat.*` · `runs.*`)를 부른다. 설명은 `skills/app-sessions/connect-mcp-tools/SKILL.md`.

mod chat;

use std::sync::Arc;

use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_mcp::{
    Arg, ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, integer, limit_arg,
    list_limit, req, require_str, str_arg, string,
};
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

const TOOL_SKILL: &str = "app-sessions/connect-mcp-tools";
const PRIORITIES: [&str; 4] = ["P0", "P1", "P2", "P3"];
/// 바깥에서 고를 수 있는 처리 결정 (끝내기는 `report_task(kind=done)`).
const DECIDE_ACTIONS: [&str; 4] = ["tomorrow", "date", "today", "ignore"];
/// `app.search` 섹션 중 RPC 가 직접 채우는 것.
const SEARCH_SECTIONS: [&str; 5] = ["tasks", "runs", "chats", "days", "memos"];
const ROOM_KINDS: [&str; 3] = ["app", "run", "all"];

/// 도구 상태: RPC 묶음 + 대화 이벤트를 기다릴 Ctx.
#[derive(Clone)]
struct Connect {
    ctx: Arc<Ctx>,
    rpc: Arc<Rpc>,
}

impl Connect {
    async fn call(&self, method: &str, args: Value) -> AppResult<Value> {
        self.rpc.call(method, args).await
    }
}

type Summary = fn(&Value) -> String;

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

/// RPC 하나를 인자 그대로 부르는 도구: (도구, RPC, 인자, 요약).
fn forwards() -> Vec<(&'static str, &'static str, Vec<Arg>, Summary)> {
    let task = || req("ref", string());
    let session = || req("session", string());
    let run = || req("run", string());
    let statuses = || enumeration(&tting_os_app::tasks::STATUSES);
    vec![
        (
            "list_tasks",
            "app.tasks",
            vec![
                arg("status", string()),
                arg("topic", string()),
                arg("q", string()),
                limit_arg(),
            ],
            |v| format!("할 일 {}건", count(v)),
        ),
        ("get_task", "app.item", vec![task()], |v| {
            let live = v["live_runs"].as_array().map_or(0, Vec::len);
            format!("{} · 살아 있는 Run {live}개", item_line(&v["item"]))
        }),
        ("get_today", "app.today", vec![], |v| {
            let s = &v["summary"];
            format!(
                "요청 {} · 확인 {} · 기다림 {}",
                s["requests"], s["check"], s["waiting"]
            )
        }),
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
            ],
            |v| format!("만듦: {}", item_line(v)),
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
            ],
            |v| format!("고침: {}", item_line(v)),
        ),
        (
            "move_task",
            "app.move",
            vec![task(), req("status", statuses())],
            |v| format!("옮김: {}", item_line(v)),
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
            |v| format!("결정: {}", item_line(&v["item"])),
        ),
        (
            "report_task",
            "app.report",
            vec![
                task(),
                req("kind", enumeration(&tting_os_app::finish::REPORT_KINDS)),
                req("text", string()),
            ],
            |v| {
                let n = v["outputs"].as_array().map_or(0, Vec::len);
                format!("보고: {} · 외부 출력 {n}건", item_line(&v["item"]))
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
                format!("검색: {}", counts.join(" · "))
            },
        ),
        (
            "list_chats",
            "chat.rooms",
            vec![
                arg("task", string()),
                arg("date", string()),
                arg("kind", enumeration(&ROOM_KINDS)),
                limit_arg(),
            ],
            |v| format!("대화방 {}개", count(v)),
        ),
        (
            "create_chat",
            "chat.create",
            vec![
                arg("task", string()),
                arg("model", string()),
                arg("title", string()),
            ],
            |v| {
                format!(
                    "대화방 {} (모델 {})",
                    v["id"].as_str().unwrap_or_default(),
                    v["model"].as_str().unwrap_or("-")
                )
            },
        ),
        ("stop_chat", "chat.stop", vec![session()], |v| {
            if v["stopped"] == true {
                "응답을 멈췄습니다".into()
            } else {
                "돌고 있는 응답이 없습니다".into()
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
            |_| "승인 요청에 답했습니다".into(),
        ),
        (
            "list_runs",
            "runs.list",
            vec![arg("task", string()), arg("state", string()), limit_arg()],
            |v| format!("Run {}개", count(v)),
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

/// `/mcp/connect` 도구. 도구 설명 스킬을 레지스트리에 더한다.
pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    if !reg.skill_ids.iter().any(|s| s == TOOL_SKILL) {
        reg.skill_ids.push(TOOL_SKILL.into());
    }
    let mut rpc = Rpc::new();
    rpc.merge(tting_os_app::rpc(ctx.clone()))
        .merge(tting_os_chat::rpc(ctx.clone()))
        .merge(tting_os_runs::rpc(ctx.clone()));
    let c = Connect {
        ctx: ctx.clone(),
        rpc: Arc::new(rpc),
    };
    let skills = ctx.skills.get();

    for (name, method, args, summarize) in forwards() {
        let limited = args.iter().any(|a| a.name == "limit");
        reg.define_with(&c, &skills, name, args, move |c, mut a, _| async move {
            let n = list_limit(&a);
            if limited && let Some(m) = a.as_object_mut() {
                m.insert("limit".into(), json!(n));
            }
            let v = c.call(method, a).await?;
            Ok(ToolOutput::new(summarize(&v), v))
        })?;
    }

    reg.define_with(
        &c,
        &skills,
        "get_run",
        vec![req("run", string()), limit_arg()],
        |c, a, _| async move {
            let mut v = c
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
        let v = json!({
            "chat_models": m.chat,
            "system_models": {"conversation": m.conversation, "run": m.run_model(), "judge": m.judge, "batch": m.batch},
        });
        Ok(ToolOutput::new(
            format!("대화 모델 {}개 · 기본 {}", m.chat.len(), m.conversation),
            v,
        ))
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
