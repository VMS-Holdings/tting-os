//! 앱 MCP 도구 8종 — 설명은 `skills/app-sessions/app-mcp-tools-knowledge/SKILL.md`.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, object, req, require_str,
    str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_search::fetch::QualCtx;

use crate::memory::RememberArgs;
use crate::queries::{TeamMemoryArgs, TraceArgs};
use crate::service;

fn audience(a: &Value) -> AppResult<String> {
    let v = str_arg(a, "audience").unwrap_or("team");
    if !["personal", "team", "external"].contains(&v) {
        return Err(AppError::invalid("audience must be personal|team|external"));
    }
    Ok(v.to_string())
}

pub fn register(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    let kinds = [
        "decision",
        "rule",
        "policy",
        "fact",
        "promise",
        "claim",
        "preference",
        "feedback",
        "proposal",
        "goal",
        "request",
    ];

    reg.define_with(
        &ctx,
        &skills,
        "remember",
        vec![
            req("text", string()),
            arg("kind", enumeration(&kinds)),
            arg("subject", string()),
            arg("topic", string()),
            arg("quote", string()),
            arg("source_url", string()),
            arg("source_ref", string()),
            arg("vault", string()),
            arg(
                "origin",
                enumeration(&["remember", "run", "output", "enrich"]),
            ),
            arg("fact_key", string()),
            arg("value", string()),
            arg("qualifiers", object()),
            arg("phenomenon_at", string()),
            arg("relations", array_of(object())),
            arg("same_as", string()),
        ],
        |c, a, _| async move {
            let args: RememberArgs = serde_json::from_value(a)?;
            let r = service::remember(&c, &args).await?;
            let summary = match r.status.as_str() {
                "merged" => "Merged the source into an existing memory".to_string(),
                "disputed" => format!(
                    "Saved as a candidate, but it conflicts with existing knowledge ({})",
                    r.stage1.join(", ")
                ),
                _ => "Saved as a candidate memory (it becomes knowledge by itself unless it conflicts with what is already known)".to_string(),
            };
            Ok(ToolOutput::new(summary, r))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "review_knowledge",
        vec![
            req("id", string()),
            req("verdict", enumeration(&["confirm", "reject", "pin"])),
        ],
        |c, a, _| async move {
            let r =
                service::review(&c, require_str(&a, "id")?, require_str(&a, "verdict")?).await?;
            let s = match &r.file_path {
                Some(p) => format!("Confirmed: {p}"),
                None => format!("Reviewed: {}", r.status),
            };
            Ok(ToolOutput::new(s, r))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "resolve_conflict",
        vec![
            req("id", string()),
            req(
                "resolution",
                enumeration(&["keep_a", "keep_b", "coexist", "dismiss"]),
            ),
        ],
        |c, a, _| async move {
            let r = service::resolve(&c, require_str(&a, "id")?, require_str(&a, "resolution")?)
                .await?;
            Ok(ToolOutput::new(
                format!(
                    "Resolved the conflict ({})",
                    r["verdict"].as_str().unwrap_or("")
                ),
                r,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "check_duplicate_work",
        vec![
            req("title", string()),
            arg("description", string()),
            arg("repo", string()),
            arg("topic", string()),
            arg("origin_urls", array_of(string())),
        ],
        |c, a, _| async move {
            let d: crate::cq1::WorkDraft = serde_json::from_value(a)?;
            let r = service::check_duplicate(&c, &d, "team").await?;
            let s = match r.matches.first() {
                Some(m) => format!(
                    "{:?}: {} ({}, {:.2})",
                    r.verdict, m.title, m.reference, m.score
                ),
                None => "No overlapping work (new)".to_string(),
            };
            Ok(ToolOutput::new(s, r))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "get_team_memory",
        vec![
            arg("repo", string()),
            arg("topic", string()),
            arg("env", string()),
            arg("query", string()),
            arg("audience", enumeration(&["personal", "team", "external"])),
            tting_task_manager_mcp::limit_arg(),
        ],
        |c, a, _| async move {
            let aud = audience(&a)?;
            let mut args: TeamMemoryArgs = serde_json::from_value(a.clone())?;
            args.audience = Some(aud);
            args.limit = Some(tting_task_manager_mcp::list_limit(&a));
            let mut r = service::team_memory(&c, &args).await?;
            if let Some(confirmed) = r.get_mut("confirmed").and_then(Value::as_array_mut) {
                service::add_history(&c, confirmed);
            }
            let n = |k: &str| r[k].as_array().map(|x| x.len()).unwrap_or(0);
            Ok(ToolOutput::new(
                format!(
                    "{} confirmed · {} candidates · {} disputed",
                    n("confirmed"),
                    n("candidates"),
                    n("disputed")
                ),
                r,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "trace_history",
        vec![
            arg("query", string()),
            arg("node_key", string()),
            arg("as_of", string()),
            tting_task_manager_mcp::limit_arg(),
        ],
        |c, a, _| async move {
            let mut args: TraceArgs = serde_json::from_value(a.clone())?;
            args.limit = Some(tting_task_manager_mcp::list_limit(&a));
            let r = service::trace(&c, &args, "team").await?;
            let n = r["timeline"].as_array().map(|x| x.len()).unwrap_or(0);
            Ok(ToolOutput::new(format!("{n} history entries"), r))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "memory_health",
        vec![],
        |c, _a, _| async move {
            let r = service::health(&c).await?;
            let s = format!(
                "{} concepts · {} validation errors · {} open conflicts · embeddings {:.0}%",
                r["completeness"]["total_concepts"],
                r["accuracy"]["validation_errors"],
                r["accuracy"]["open_conflicts"],
                r["completeness"]["embedding_coverage_rate"]
                    .as_f64()
                    .unwrap_or(0.0)
                    * 100.0
            );
            Ok(ToolOutput::new(s, r))
        },
    )?;

    reg.define_with(
        &ctx,
        &skills,
        "search_knowledge",
        vec![
            req("query", string()),
            arg("audience", enumeration(&["personal", "team", "external"])),
            arg("repo", string()),
            arg("env", string()),
            arg("semantic", boolean()),
            arg("quiet", boolean()),
            arg("entities", boolean()),
            tting_task_manager_mcp::limit_arg(),
        ],
        |c, a, _| async move {
            let q = require_str(&a, "query")?.to_string();
            let entities = match a.get("entities").and_then(Value::as_bool) {
                Some(true) => Some(crate::entity_work::shown_for(&c, &q).await?),
                _ => None,
            };
            let out = service::hybrid_search(
                &c,
                &service::SearchReq {
                    q,
                    limit: tting_task_manager_mcp::list_limit(&a).min(20) as usize,
                    semantic: a.get("semantic").and_then(Value::as_bool).unwrap_or(true),
                    audience: audience(&a)?,
                    include_app: true,
                    ctx: QualCtx {
                        scope: None,
                        env: str_arg(&a, "env").map(str::to_string),
                        repo: str_arg(&a, "repo").map(str::to_string),
                    },
                    surface: "mcp",
                    rerank: None,
                    quiet: a.get("quiet").and_then(Value::as_bool).unwrap_or(false),
                },
            )
            .await?;
            let mut items: Vec<Value> = out.items.iter().map(service::search_item).collect();
            service::add_history(&c, &mut items);
            Ok(ToolOutput::new(
                format!(
                    "{} results (semantic search {})",
                    items.len(),
                    if out.semantic { "on" } else { "off" }
                ),
                json!({"items": items, "semantic": out.semantic, "preparing": out.preparing, "entities": entities}),
            ))
        },
    )?;
    Ok(())
}
