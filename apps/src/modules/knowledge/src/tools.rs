//! 앱 MCP 도구 8종 — 설명은 `skills/app-sessions/app-mcp-tools-knowledge/SKILL.md`.

use std::sync::Arc;

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_mcp::{
    ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, object, req, require_str,
    str_arg, string,
};
use tting_os_runtime::Ctx;
use tting_os_search::fetch::QualCtx;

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
        ],
        |c, a, _| async move {
            let args: RememberArgs = serde_json::from_value(a)?;
            let r = service::remember(&c, &args).await?;
            let summary = match r.status.as_str() {
                "merged" => "이미 있는 기억에 출처를 합쳤습니다".to_string(),
                "disputed" => format!(
                    "후보로 넣었지만 기존 지식과 충돌합니다 ({})",
                    r.stage1.join(", ")
                ),
                _ => "후보 기억으로 넣었습니다 (Today 의 Check 에서 확정)".to_string(),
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
                Some(p) => format!("확정했습니다: {p}"),
                None => format!("처리했습니다: {}", r.status),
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
                    "충돌을 정리했습니다 ({})",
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
                None => "겹치는 일이 없습니다 (new)".to_string(),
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
            tting_os_mcp::limit_arg(),
        ],
        |c, a, _| async move {
            let aud = audience(&a)?;
            let mut args: TeamMemoryArgs = serde_json::from_value(a.clone())?;
            args.audience = Some(aud);
            args.limit = Some(tting_os_mcp::list_limit(&a));
            let r = service::team_memory(&c, &args).await?;
            let n = |k: &str| r[k].as_array().map(|x| x.len()).unwrap_or(0);
            Ok(ToolOutput::new(
                format!(
                    "확정 {} · 후보 {} · 충돌 {}",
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
            tting_os_mcp::limit_arg(),
        ],
        |c, a, _| async move {
            let mut args: TraceArgs = serde_json::from_value(a.clone())?;
            args.limit = Some(tting_os_mcp::list_limit(&a));
            let r = service::trace(&c, &args, "team").await?;
            let n = r["timeline"].as_array().map(|x| x.len()).unwrap_or(0);
            Ok(ToolOutput::new(format!("계보 {n}건"), r))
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
                "개념 {} · 검증 오류 {} · 열린 충돌 {} · 임베딩 {:.0}%",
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
            tting_os_mcp::limit_arg(),
        ],
        |c, a, _| async move {
            let q = require_str(&a, "query")?.to_string();
            let out = service::hybrid_search(
                &c,
                &service::SearchReq {
                    q,
                    limit: tting_os_mcp::list_limit(&a).min(20) as usize,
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
                },
            )
            .await?;
            let items: Vec<Value> = out.items.iter().map(service::search_item).collect();
            Ok(ToolOutput::new(
                format!(
                    "{}건 (시맨틱 {})",
                    items.len(),
                    if out.semantic { "켜짐" } else { "꺼짐" }
                ),
                json!({"items": items, "semantic": out.semantic, "preparing": out.preparing}),
            ))
        },
    )?;
    Ok(())
}
