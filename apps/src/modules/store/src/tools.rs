//! memory MCP 도구 (읽기 전용: get_ · search_ · list_). 설명은 `skills/app-sessions/memory-mcp-tools/SKILL.md`.

use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_mcp::{
    ToolOutput, ToolRegistry, arg, boolean, enumeration, limit_arg, list_limit, req, require_str,
    str_arg, string,
};
use tting_os_runtime::Ctx;

use crate::items::{self, Item};
use crate::rel::ITEM_KINDS;
use crate::{ops, query};

pub const MEMORY_TOOLS: [&str; 16] = [
    "search_items",
    "get_item",
    "list_activities",
    "list_open_asks",
    "get_thread",
    "list_people",
    "get_person",
    "list_topics",
    "get_topic",
    "list_projects",
    "search_channel_messages",
    "list_recent_changes",
    "get_day_digest",
    "list_watched_threads",
    "get_collect_status",
    "list_subscriptions",
];

fn title(i: &Item) -> String {
    i.title.clone().unwrap_or_else(|| i.source_id.clone())
}

pub fn register(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get().clone();
    let s = &skills;
    let kinds = enumeration(&ITEM_KINDS);

    reg.define_with(
        &ctx,
        s,
        "search_items",
        vec![
            req("q", string()),
            arg("kind", kinds.clone()),
            arg("source", string()),
            limit_arg(),
        ],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let q = require_str(&a, "q")?;
            let rows = query::search_items(
                pool,
                q,
                str_arg(&a, "kind"),
                str_arg(&a, "source"),
                list_limit(&a),
            )
            .await?;
            Ok(ToolOutput::new(
                format!("`{q}` 원문 {}건", rows.len()),
                json!({"items": query::briefs(&rows)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_item",
        vec![req("id", string())],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let id = require_str(&a, "id")?;
            let it = match items::get_item(pool, id).await {
                Ok(i) => i,
                Err(AppError::NotFound(_)) => items::find_by_url(pool, id)
                    .await?
                    .ok_or_else(|| AppError::not_found(format!("item {id}")))?,
                Err(e) => return Err(e),
            };
            let links = items::links_of(pool, &it.id).await?;
            let tk = query::thread_key_of(&it);
            let thread = items::thread_messages(pool, &tk, 30).await?;
            let refs = ops::link_refs_of(pool, &it.id).await?;
            let sum = format!(
                "{} [{}] 링크 {} · 스레드 {}",
                title(&it),
                it.kind,
                links.len(),
                thread.len()
            );
            Ok(ToolOutput::new(
                sum,
                json!({"item": it, "links": links, "thread_key": tk, "thread": query::briefs(&thread), "link_refs": refs}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_activities",
        vec![
            arg("person", string()),
            arg("day", string()),
            arg("verb", string()),
            arg("target", string()),
            arg("after", json!({"type": "integer", "minimum": 0})),
            limit_arg(),
        ],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            // 피드 모드: 받은 사람(target) · 커서(after) 가 있으면 seq 오름차순
            if a.get("target").is_some() || a.get("after").is_some() {
                let target = match str_arg(&a, "target") {
                    Some("me") => Some(
                        items::me_person(pool)
                            .await?
                            .ok_or_else(|| AppError::not_found("me in people"))?
                            .id,
                    ),
                    Some(p) => Some(
                        query::resolve_person(pool, p)
                            .await?
                            .ok_or_else(|| AppError::not_found(format!("person {p}")))?
                            .id,
                    ),
                    None => None,
                };
                let after = a.get("after").and_then(Value::as_i64).unwrap_or(0);
                let rows = query::activity_feed(
                    pool,
                    target.as_deref(),
                    str_arg(&a, "verb"),
                    after,
                    list_limit(&a),
                )
                .await?;
                let next = rows.last().map(|r| r.seq).unwrap_or(after);
                return Ok(ToolOutput::new(
                    format!("활동 {}건 (다음 커서 {next})", rows.len()),
                    json!({"items": rows, "next": next}),
                ));
            }
            let person = match str_arg(&a, "person") {
                Some(p) => Some(
                    query::resolve_person(pool, p)
                        .await?
                        .ok_or_else(|| AppError::not_found(format!("person {p}")))?
                        .id,
                ),
                None => None,
            };
            let day = str_arg(&a, "day").map(query::parse_day).transpose()?;
            let rows = query::activities(
                pool,
                person.as_deref(),
                day,
                str_arg(&a, "verb"),
                list_limit(&a),
            )
            .await?;
            Ok(ToolOutput::new(
                format!("활동 {}건", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_open_asks",
        vec![arg("person", string()), limit_arg()],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let person = match str_arg(&a, "person") {
                Some(p) => Some(
                    query::resolve_person(pool, p)
                        .await?
                        .ok_or_else(|| AppError::not_found(format!("person {p}")))?
                        .id,
                ),
                None => None,
            };
            let rows = items::open_asks(pool, person.as_deref(), list_limit(&a)).await?;
            let out: Vec<Value> = rows.iter().map(|i| json!({"ask": i.brief(), "thread_key": i.meta.get("thread_key"), "requester": i.meta.get("requester"), "assignee": i.meta.get("assignee"), "origin": i.meta.get("origin"), "due": i.due})).collect();
            Ok(ToolOutput::new(
                format!("열린 요청 {}건", rows.len()),
                json!({"items": out}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_thread",
        vec![req("key", string()), limit_arg()],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let key = require_str(&a, "key")?;
            // 원문 id 를 주면 그 스레드로
            let tk = match items::get_item(pool, key).await {
                Ok(i) => query::thread_key_of(&i),
                Err(_) => key.to_string(),
            };
            let msgs = items::thread_messages(pool, &tk, list_limit(&a)).await?;
            let ask = items::open_ask_for_thread(pool, &tk).await?;
            let watched = ops::watched_threads(pool, false, 500)
                .await?
                .into_iter()
                .find(|w| tk == format!("slack:{}:{}", w.channel_id, w.thread_ts));
            Ok(ToolOutput::new(
                format!("스레드 {tk} 글 {}건", msgs.len()),
                json!({"thread_key": tk, "messages": query::briefs(&msgs), "open_ask": ask.map(|i| i.brief()), "watch": watched}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_people",
        vec![arg("q", string()), limit_arg()],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let rows = query::list_kind(pool, "person", str_arg(&a, "q"), list_limit(&a)).await?;
            let mut out = Vec::new();
            for p in &rows {
                let ids = items::identities_of(pool, &p.id).await?;
                out.push(json!({"id": p.id, "name": p.title, "handle": p.meta.get("handle"), "me": p.meta.get("me"), "identities": ids}));
            }
            Ok(ToolOutput::new(
                format!("사람 {}명", out.len()),
                json!({"items": out}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_person",
        vec![req("person", string()), limit_arg()],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let key = require_str(&a, "person")?;
            let p = query::resolve_person(pool, key)
                .await?
                .ok_or_else(|| AppError::not_found(format!("person {key}")))?;
            let lim = list_limit(&a);
            let ids = items::identities_of(pool, &p.id).await?;
            let rel_items = query::person_items(pool, &p.id, lim).await?;
            let acts = query::activities(pool, Some(&p.id), None, None, lim).await?;
            let asks = items::open_asks(pool, Some(&p.id), lim).await?;
            let related: Vec<Value> = rel_items
                .iter()
                .map(|(r, i)| json!({"rel": r, "item": i.brief()}))
                .collect();
            Ok(ToolOutput::new(
                format!(
                    "{} — 원문 {} · 활동 {} · 열린 요청 {}",
                    title(&p),
                    related.len(),
                    acts.len(),
                    asks.len()
                ),
                json!({"person": p, "identities": ids, "items": related, "activities": acts, "open_asks": query::briefs(&asks)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_topics",
        vec![limit_arg()],
        |ctx, a, _| async move {
            let rows = query::list_with_children(ctx.memory()?, "topic", list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("주제 {}개", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_topic",
        vec![req("topic", string()), limit_arg()],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let key = require_str(&a, "topic")?;
            let t = match items::get_item(pool, key).await {
                Ok(t) if t.kind == "topic" => t,
                _ => items::find_by_source(pool, "agent", &format!("topic:{key}"))
                    .await?
                    .ok_or_else(|| AppError::not_found(format!("topic {key}")))?,
            };
            let members = items::topic_items(pool, &t.id, list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("{} — 원문 {}건", title(&t), members.len()),
                json!({"topic": t.brief(), "summary": t.meta.get("summary"), "claims": t.meta.get("claims"), "grounded_at": t.meta.get("grounded_at"), "items": query::briefs(&members)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_projects",
        vec![limit_arg()],
        |ctx, a, _| async move {
            let rows = query::list_with_children(ctx.memory()?, "project", list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("프로젝트 {}개", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "search_channel_messages",
        vec![req("channel", string()), arg("q", string()), limit_arg()],
        |ctx, a, _| async move {
            let ch = require_str(&a, "channel")?;
            let rows = query::channel_messages(ctx.memory()?, ch, str_arg(&a, "q"), list_limit(&a))
                .await?;
            Ok(ToolOutput::new(
                format!("{ch} 글 {}건", rows.len()),
                json!({"items": query::briefs(&rows)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_recent_changes",
        vec![
            arg("hours", tting_os_mcp::integer()),
            arg("kind", kinds.clone()),
            limit_arg(),
        ],
        |ctx, a, _| async move {
            let hours = a
                .get("hours")
                .and_then(Value::as_i64)
                .unwrap_or(24)
                .clamp(1, 24 * 30);
            let since = Utc::now() - Duration::hours(hours);
            let rows =
                query::recent_changes(ctx.memory()?, since, str_arg(&a, "kind"), list_limit(&a))
                    .await?;
            Ok(ToolOutput::new(
                format!("최근 {hours}시간 바뀐 원문 {}건", rows.len()),
                json!({"since": since, "items": query::briefs(&rows)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_day_digest",
        vec![arg("day", string())],
        |ctx, a, _| async move {
            let pool = ctx.memory()?;
            let day = match str_arg(&a, "day") {
                Some(d) => query::parse_day(d)?,
                None => tting_os_base::time::today_kst(),
            };
            let rows = query::items_on_day(pool, day, 500).await?;
            let mut counts = serde_json::Map::new();
            for i in &rows {
                let n = counts.get(&i.kind).and_then(Value::as_i64).unwrap_or(0);
                counts.insert(i.kind.clone(), json!(n + 1));
            }
            let files = read_day_files(&ctx, &day.to_string());
            let asks: Vec<Value> = rows
                .iter()
                .filter(|i| i.kind == "task" && i.tags.iter().any(|t| t == "ask"))
                .map(Item::brief)
                .collect();
            Ok(ToolOutput::new(
                format!(
                    "{day} — 원문 {}건 · 요약 파일 {}개",
                    rows.len(),
                    files.len()
                ),
                json!({"day": day, "counts": counts, "files": files, "asks": asks}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_watched_threads",
        vec![arg("active_only", boolean()), limit_arg()],
        |ctx, a, _| async move {
            let active = a
                .get("active_only")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let rows = ops::watched_threads(ctx.memory()?, active, list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("감시 스레드 {}개", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_collect_status",
        vec![],
        |ctx, _a, _| async move {
            let snap = ops::status_snapshot(ctx.memory()?).await?;
            let n = snap["subscriptions"].as_array().map(Vec::len).unwrap_or(0);
            Ok(ToolOutput::new(
                format!("구독 {n}개 · 보강 대기 {}", snap["enrich_pending"]),
                snap,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_subscriptions",
        vec![arg("source", string()), limit_arg()],
        |ctx, a, _| async move {
            let rows =
                ops::list_subscriptions(ctx.memory()?, str_arg(&a, "source"), list_limit(&a))
                    .await?;
            Ok(ToolOutput::new(
                format!("구독 {}개", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    Ok(())
}

/// 기본 vault 의 `episodic/day/{day}/*.md` (그날 요약 파일).
fn read_day_files(ctx: &Ctx, day: &str) -> Vec<Value> {
    let Some(vault) = ctx.config().default_vault().map(str::to_string) else {
        return vec![];
    };
    let dir = ctx
        .paths
        .vault_dir(&vault)
        .join("episodic")
        .join("day")
        .join(day);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return vec![];
    };
    let mut out: Vec<Value> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            Some(json!({"name": e.file_name().to_string_lossy(), "vault": vault, "text": text}))
        })
        .collect();
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    out
}
