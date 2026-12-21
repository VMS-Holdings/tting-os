//! memory MCP 도구 (읽기 전용: get_ · search_ · list_). 설명은 `skills/app-sessions/memory-mcp-tools/SKILL.md`.

use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, boolean, enumeration, limit_arg, list_limit, req, require_str,
    str_arg, string,
};
use tting_task_manager_runtime::Ctx;

use crate::items::{self, Item};
use crate::rel::ITEM_KINDS;
use crate::{ops, query};

fn title(i: &Item) -> String {
    i.title.clone().unwrap_or_else(|| i.source_id.clone())
}

/// 레지스트리는 `read_only()` 로 만들어진다.
pub fn memory_tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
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
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let q = require_str(&a, "q")?;
            let text = tting_task_manager_index::read_text(&c.paths.index_dir());
            let rows = query::search_items(
                store,
                text.as_deref(),
                q,
                str_arg(&a, "kind"),
                str_arg(&a, "source"),
                list_limit(&a),
            )
            .await?;
            Ok(ToolOutput::new(
                format!("{} source items for `{q}`", rows.len()),
                json!({"items": query::briefs(&rows)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_item",
        vec![req("id", string())],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let id = require_str(&a, "id")?;
            let it = match items::get_item(store, id).await {
                Ok(i) => i,
                Err(AppError::NotFound(_)) => items::find_by_url(store, id)
                    .await?
                    .ok_or_else(|| AppError::not_found(format!("item {id}")))?,
                Err(e) => return Err(e),
            };
            let links = items::links_of(store, &it.id).await?;
            let tk = query::thread_key_of(&it);
            let thread = items::thread_messages(store, &tk, 30).await?;
            let refs = ops::link_refs_of(store, &it.id).await?;
            let sum = format!(
                "{} [{}] · {} links · {} thread messages",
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
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            // 피드 모드: 받은 사람(target) · 커서(after) 가 있으면 seq 오름차순
            if a.get("target").is_some() || a.get("after").is_some() {
                let target = match str_arg(&a, "target") {
                    Some("me") => Some(
                        items::me_person(store)
                            .await?
                            .ok_or_else(|| AppError::not_found("me in people"))?
                            .id,
                    ),
                    Some(p) => Some(
                        query::resolve_person(store, p)
                            .await?
                            .ok_or_else(|| AppError::not_found(format!("person {p}")))?
                            .id,
                    ),
                    None => None,
                };
                let after = a.get("after").and_then(Value::as_i64).unwrap_or(0);
                let rows = query::activity_feed(
                    store,
                    target.as_deref(),
                    str_arg(&a, "verb"),
                    after,
                    list_limit(&a),
                )
                .await?;
                let next = rows.last().map(|r| r.seq).unwrap_or(after);
                return Ok(ToolOutput::new(
                    format!("{} activities (next cursor {next})", rows.len()),
                    json!({"items": rows, "next": next}),
                ));
            }
            let person = match str_arg(&a, "person") {
                Some(p) => Some(
                    query::resolve_person(store, p)
                        .await?
                        .ok_or_else(|| AppError::not_found(format!("person {p}")))?
                        .id,
                ),
                None => None,
            };
            let day = str_arg(&a, "day")
                .map(tting_task_manager_base::time::parse_day)
                .transpose()?;
            let rows = query::activities(
                store,
                person.as_deref(),
                day,
                str_arg(&a, "verb"),
                list_limit(&a),
            )
            .await?;
            Ok(ToolOutput::new(
                format!("{} activities", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_open_asks",
        vec![arg("person", string()), limit_arg()],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let person = match str_arg(&a, "person") {
                Some(p) => Some(
                    query::resolve_person(store, p)
                        .await?
                        .ok_or_else(|| AppError::not_found(format!("person {p}")))?
                        .id,
                ),
                None => None,
            };
            let rows = items::open_asks(store, person.as_deref(), list_limit(&a)).await?;
            let out: Vec<Value> = rows.iter().map(|i| json!({"ask": i.brief(), "thread_key": i.meta.get("thread_key"), "requester": i.meta.get("requester"), "assignee": i.meta.get("assignee"), "origin": i.meta.get("origin"), "due": i.due})).collect();
            Ok(ToolOutput::new(
                format!("{} open asks", rows.len()),
                json!({"items": out}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_thread",
        vec![req("key", string()), limit_arg()],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let key = require_str(&a, "key")?;
            // 원문 id 를 주면 그 스레드로
            let tk = match items::get_item(store, key).await {
                Ok(i) => query::thread_key_of(&i),
                Err(_) => key.to_string(),
            };
            let msgs = items::thread_messages(store, &tk, list_limit(&a)).await?;
            let ask = items::open_ask_for_thread(store, &tk).await?;
            let watched = ops::watched_threads(store, false, 500)
                .await?
                .into_iter()
                .find(|w| tk == format!("slack:{}:{}", w.channel_id, w.thread_ts));
            Ok(ToolOutput::new(
                format!("Thread {tk}: {} messages", msgs.len()),
                json!({"thread_key": tk, "messages": query::briefs(&msgs), "open_ask": ask.map(|i| i.brief()), "watch": watched}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_people",
        vec![arg("q", string()), limit_arg()],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let rows = query::list_kind(store, "person", str_arg(&a, "q"), list_limit(&a)).await?;
            let roster = c.config().people;
            let mut out = Vec::new();
            for p in &rows {
                let ids = items::identities_of(store, &p.id).await?;
                let handle = p.meta.get("handle").and_then(Value::as_str);
                let group = roster
                    .iter()
                    .find(|x| Some(x.handle.as_str()) == handle)
                    .and_then(|x| x.group.as_deref());
                out.push(json!({"id": p.id, "name": p.title, "handle": handle, "group": group, "me": p.meta.get("me"), "identities": ids}));
            }
            Ok(ToolOutput::new(
                format!("{} people", out.len()),
                json!({"items": out}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_person",
        vec![req("person", string()), limit_arg()],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let key = require_str(&a, "person")?;
            let p = query::resolve_person(store, key)
                .await?
                .ok_or_else(|| AppError::not_found(format!("person {key}")))?;
            let lim = list_limit(&a);
            let ids = items::identities_of(store, &p.id).await?;
            let rel_items = query::person_items(store, &p.id, lim).await?;
            let acts = query::activities(store, Some(&p.id), None, None, lim).await?;
            let asks = items::open_asks(store, Some(&p.id), lim).await?;
            let related: Vec<Value> = rel_items
                .iter()
                .map(|(r, i)| json!({"rel": r, "item": i.brief()}))
                .collect();
            Ok(ToolOutput::new(
                format!(
                    "{} — {} source items · {} activities · {} open asks",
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
        |c, a, _| async move {
            let rows =
                query::list_with_children(c.memory_sqlite()?, "topic", list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("{} topics", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_topic",
        vec![req("topic", string()), limit_arg()],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let key = require_str(&a, "topic")?;
            let t = match items::get_item(store, key).await {
                Ok(t) if t.kind == "topic" => t,
                _ => items::find_by_source(store, "agent", &format!("topic:{key}"))
                    .await?
                    .ok_or_else(|| AppError::not_found(format!("topic {key}")))?,
            };
            let members = items::topic_items(store, &t.id, list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("{} — {} source items", title(&t), members.len()),
                json!({"topic": t.brief(), "summary": t.meta.get("summary"), "claims": t.meta.get("claims"), "grounded_at": t.meta.get("grounded_at"), "items": query::briefs(&members)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_projects",
        vec![limit_arg()],
        |c, a, _| async move {
            let rows =
                query::list_with_children(c.memory_sqlite()?, "project", list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("{} projects", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "search_channel_messages",
        vec![req("channel", string()), arg("q", string()), limit_arg()],
        |c, a, _| async move {
            let ch = require_str(&a, "channel")?;
            let text = tting_task_manager_index::read_text(&c.paths.index_dir());
            let rows = query::channel_messages(
                c.memory_sqlite()?,
                text.as_deref(),
                ch,
                str_arg(&a, "q"),
                list_limit(&a),
            )
            .await?;
            Ok(ToolOutput::new(
                format!("{ch}: {} messages", rows.len()),
                json!({"items": query::briefs(&rows)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_recent_changes",
        vec![
            arg("hours", tting_task_manager_mcp::integer()),
            arg("kind", kinds),
            limit_arg(),
        ],
        |c, a, _| async move {
            let hours = a
                .get("hours")
                .and_then(Value::as_i64)
                .unwrap_or(24)
                .clamp(1, 24 * 30);
            let since = Utc::now() - Duration::hours(hours);
            let rows = query::recent_changes(
                c.memory_sqlite()?,
                since,
                str_arg(&a, "kind"),
                list_limit(&a),
            )
            .await?;
            Ok(ToolOutput::new(
                format!("{} source items changed in the last {hours}h", rows.len()),
                json!({"since": since, "items": query::briefs(&rows)}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_day_digest",
        vec![arg("day", string())],
        |c, a, _| async move {
            let store = c.memory_sqlite()?;
            let day = match str_arg(&a, "day") {
                Some(d) => tting_task_manager_base::time::parse_day(d)?,
                None => tting_task_manager_base::time::today_kst(),
            };
            let rows = query::items_on_day(store, day, 500).await?;
            let mut counts = serde_json::Map::new();
            for i in &rows {
                let n = counts.get(&i.kind).and_then(Value::as_i64).unwrap_or(0);
                counts.insert(i.kind.clone(), json!(n + 1));
            }
            let files = read_day_files(&c, &day.to_string());
            let asks: Vec<Value> = rows
                .iter()
                .filter(|i| i.kind == "task" && i.tags.iter().any(|t| t == "ask"))
                .map(Item::brief)
                .collect();
            Ok(ToolOutput::new(
                format!(
                    "{day} — {} source items · {} summary files",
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
        |c, a, _| async move {
            let active = a
                .get("active_only")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let rows = ops::watched_threads(c.memory_sqlite()?, active, list_limit(&a)).await?;
            Ok(ToolOutput::new(
                format!("{} watched threads", rows.len()),
                json!({"items": rows}),
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "get_collect_status",
        vec![],
        |c, _a, _| async move {
            let snap = ops::status_snapshot(c.memory_sqlite()?).await?;
            let n = snap["subscriptions"].as_array().map(Vec::len).unwrap_or(0);
            Ok(ToolOutput::new(
                format!(
                    "{n} subscriptions · {} waiting for enrichment",
                    snap["enrich_pending"]
                ),
                snap,
            ))
        },
    )?;

    reg.define_with(
        &ctx,
        s,
        "list_subscriptions",
        vec![arg("source", string()), limit_arg()],
        |c, a, _| async move {
            let rows =
                ops::list_subscriptions(c.memory_sqlite()?, str_arg(&a, "source"), list_limit(&a))
                    .await?;
            Ok(ToolOutput::new(
                format!("{} subscriptions", rows.len()),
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
