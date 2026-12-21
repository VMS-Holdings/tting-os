//! 앱 MCP 도구 — 설명은 `skills/app-sessions/app-mcp-tools-tasks/SKILL.md`.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::refs::parse_ref;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, array_of, enumeration, limit_arg, list_limit, req, require_str,
    str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::actions::{
    CaptureArgs, DecideArgs, ReportArgs, assignee_handle, capture, decide_ref, project_ref,
    report_ref, today, workspace_or_default,
};
use crate::activity::{self, Who};
use crate::tasks::{self, ListFilter, Patch};
use crate::{finish, item, search};

/// MCP `search` 의 섹션당 기본 개수.
const SEARCH_LIMIT_DEFAULT: i64 = 10;

fn str_list(a: &Value, k: &str) -> Option<Vec<String>> {
    a.get(k).and_then(Value::as_array).map(|v| {
        v.iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    })
}

fn brief(v: &Value) -> Value {
    json!({
        "ref": v["ref"], "title": v["title"], "status": v["status"], "priority": v["priority"],
        "due": v["due"], "source": v["source"], "url": v["url"],
        "decision": v.get("decision").cloned().unwrap_or(Value::Null),
        "auto_closed": v.get("auto_closed").cloned().unwrap_or(Value::Null),
    })
}

pub(crate) fn register(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();

    reg.define_with(
        &ctx,
        &skills,
        "get_item",
        vec![req("ref", string())],
        |c, a, _| async move {
            let id = parse_ref(require_str(&a, "ref")?)?;
            let d = item::detail(&c, &id).await?;
            let live = d["live_runs"].as_array().map(Vec::len).unwrap_or(0);
            let summary = format!(
                "{} {} [{}] · {live} live runs",
                d["item"]["ref"].as_str().unwrap_or_default(),
                d["item"]["title"].as_str().unwrap_or_default(),
                d["item"]["status"].as_str().unwrap_or("-"),
            );
            Ok(ToolOutput::new(summary, d))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "list_tasks",
        vec![
            arg("workspace", string()),
            arg("project", string()),
            arg("kind", enumeration(&["task", "note"])),
            arg("status", string()),
            arg("topic", string()),
            arg("q", string()),
            limit_arg(),
        ],
        |c, a, _| async move {
            let ws = workspace_or_default(&c, str_arg(&a, "workspace").map(Into::into));
            let f = ListFilter {
                kind: str_arg(&a, "kind").map(Into::into),
                project: str_arg(&a, "project").map(|p| project_ref(&c, &ws, p.into())),
                workspace: Some(ws),
                status: str_arg(&a, "status").map(Into::into),
                topic: str_arg(&a, "topic").map(Into::into),
                q: str_arg(&a, "q").map(Into::into),
                limit: Some(list_limit(&a)),
                requests: None,
            };
            let items: Vec<Value> = tasks::list(c.app_sqlite()?, &f)
                .await?
                .iter()
                .map(|i| brief(&i.to_json()))
                .collect();
            Ok(ToolOutput::new(
                format!("{} tasks", items.len()),
                json!({"items": items}),
            ))
        },
    )?;

    reg.define_with(&ctx, &skills, "today", vec![arg("workspace", string())], |c, a, _| async move {
            let t = today(&c, str_arg(&a, "workspace").map(Into::into)).await?;
            let col = |v: &Vec<Value>| v.iter().map(brief).collect::<Vec<_>>();
            let summary = format!(
                "Requests {} · Check {} · Waiting {} · Todo {} · In progress {} · In review {}",
                t.summary.requests,
                t.summary.check,
                t.summary.waiting,
                t.counts.get("todo").copied().unwrap_or(0),
                t.counts.get("in_progress").copied().unwrap_or(0),
                t.counts.get("in_review").copied().unwrap_or(0),
            );
            Ok(ToolOutput::new(
                summary,
                json!({
                    "summary": t.summary, "counts": t.counts,
                    "board": {"backlog": col(&t.board.backlog), "todo": col(&t.board.todo), "in_progress": col(&t.board.in_progress),
                              "in_review": col(&t.board.in_review), "done": col(&t.board.done)},
                    "waiting": col(&t.waiting),
                }),
            ))
        })?;

    reg.define_with(
        &ctx,
        &skills,
        "capture",
        vec![
            req("title", string()),
            arg("body", string()),
            arg("kind", enumeration(&["task", "note"])),
            arg("priority", enumeration(&["P0", "P1", "P2", "P3"])),
            arg("due", string()),
            arg("tags", array_of(string())),
            arg("context_ref", string()),
            arg("workspace", string()),
            arg("project", string()),
            arg("assignee", string()),
        ],
        |c, a, _| async move {
            let args = CaptureArgs {
                workspace: str_arg(&a, "workspace").map(Into::into),
                project: str_arg(&a, "project").map(Into::into),
                kind: str_arg(&a, "kind").map(Into::into),
                title: require_str(&a, "title")?.to_string(),
                body: str_arg(&a, "body").map(Into::into),
                priority: str_arg(&a, "priority").map(Into::into),
                due: str_arg(&a, "due").map(Into::into),
                tags: str_list(&a, "tags"),
                context_ref: str_arg(&a, "context_ref").map(Into::into),
                assignee: str_arg(&a, "assignee").map(Into::into),
                ..Default::default()
            };
            let it = capture(&c, args, "agent").await?;
            Ok(ToolOutput::new(
                format!(
                    "Created {}: {}",
                    it.r#ref(),
                    it.title.as_deref().unwrap_or_default()
                ),
                it.to_json(),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "update_item",
        vec![
            req("ref", string()),
            arg("title", string()),
            arg("body", string()),
            arg("priority", string()),
            arg("due", string()),
            arg("tags", array_of(string())),
            arg("project", string()),
            arg("assignee", string()),
            arg("status", enumeration(&tasks::STATUSES)),
        ],
        |c, a, _| async move {
            let pool = c.app_sqlite()?;
            let id = parse_ref(require_str(&a, "ref")?)?;
            // 빈 문자열은 priority·due·project·assignee 를 지운다 (str_arg 는 빈 문자열을 버리므로 따로 읽는다).
            let raw = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
            let p = Patch {
                title: str_arg(&a, "title").map(Into::into),
                body: raw("body"),
                priority: raw("priority"),
                due: raw("due"),
                tags: str_list(&a, "tags"),
                project: match raw("project") {
                    Some(p) => {
                        let ws = tasks::get(pool, &id).await?.workspace;
                        Some(project_ref(&c, &ws, p))
                    }
                    None => None,
                },
                assignee: raw("assignee")
                    .map(|h| assignee_handle(&c, &h))
                    .transpose()?,
                ..Default::default()
            };
            let mut it = tasks::update(pool, &id, &p).await?;
            let agent = Who::agent();
            if !p.fields().is_empty() {
                let fields = json!({"fields": p.fields()});
                activity::record(pool, &id, "update", &agent, fields).await?;
            }
            if let Some(st) = str_arg(&a, "status") {
                if st == "done" {
                    return Err(AppError::invalid(
                        "finish with report(kind=done) or decide(action=done)",
                    ));
                }
                let from = tasks::status_of(&it).to_string();
                it = finish::move_to(pool, &id, st).await?;
                let detail = json!({"from": from, "to": st});
                activity::record(pool, &id, "move", &agent, detail).await?;
            }
            c.events.changed("tasks");
            Ok(ToolOutput::new(
                format!("Updated {}", it.r#ref()),
                it.to_json(),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "decide",
        vec![
            req("ref", string()),
            req("action", enumeration(&crate::decide::ACTIONS)),
            arg("until", string()),
            arg("reason", string()),
        ],
        |c, a, _| async move {
            let d = DecideArgs {
                r: require_str(&a, "ref")?.to_string(),
                action: require_str(&a, "action")?.to_string(),
                until: str_arg(&a, "until").map(Into::into),
                reason: str_arg(&a, "reason").map(Into::into),
                via: Default::default(),
            };
            let action = d.action.clone();
            let v = decide_ref(&c, d, &Who::agent()).await?;
            Ok(ToolOutput::new(
                format!(
                    "{} → {action} (status {})",
                    v["item"]["ref"].as_str().unwrap_or_default(),
                    v["item"]["status"].as_str().unwrap_or("-")
                ),
                v,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "report",
        vec![
            req("ref", string()),
            req("kind", enumeration(&finish::REPORT_KINDS)),
            req("text", string()),
        ],
        |c, a, _| async move {
            let kind = require_str(&a, "kind")?.to_string();
            let r = ReportArgs {
                r: require_str(&a, "ref")?.to_string(),
                kind: kind.clone(),
                text: require_str(&a, "text")?.to_string(),
                via: Default::default(),
            };
            let f = report_ref(&c, r, &Who::agent()).await?;
            let n = f.outputs.len();
            Ok(ToolOutput::new(
                format!(
                    "{} {kind} report · {n} outputs queued",
                    f.item["ref"].as_str().unwrap_or_default()
                ),
                f,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "search",
        vec![
            req("q", string()),
            arg("sections", array_of(enumeration(&search::SECTIONS[1..]))),
            limit_arg(),
        ],
        |c, a, _| async move {
            let sections = str_list(&a, "sections");
            let limit = a
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(SEARCH_LIMIT_DEFAULT)
                .clamp(1, 100);
            let v = search::search(&c, require_str(&a, "q")?, sections, limit, None).await?;
            let counts: Vec<String> = v["sections"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter(|(k, _)| *k != "knowledge")
                        .map(|(k, x)| format!("{k} {}", x.as_array().map(Vec::len).unwrap_or(0)))
                        .collect()
                })
                .unwrap_or_default();
            Ok(ToolOutput::new(
                format!("Search: {}", counts.join(" · ")),
                v,
            ))
        },
    )?;
    Ok(())
}
