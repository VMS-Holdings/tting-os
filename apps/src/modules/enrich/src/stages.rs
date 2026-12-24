//! E1~E8 단계. 모델은 무도구 JSON 만 돌려주고, DB·Vault 쓰기는 여기 코드가 한다.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::str_arg;
use tting_task_manager_model::ModelCall;
use tting_task_manager_store::items::{self, Item, NewAsk};
use tting_task_manager_store::{ops, query};

use crate::env::EnrichEnv;
use crate::schema;

/// 의미 1줄(`meta.summary`) 대상 = 저장되는 원문 전부 (원문 + 프로젝트). 마지막 `project` 만 원문이 아니다.
pub const MEANING_KINDS: [&str; 7] = [
    "message", "issue", "doc", "mail", "event", "commit", "project",
];
const SOURCE_KINDS: &[&str] = MEANING_KINDS.split_last().unwrap().1;
const BODY_MAX: usize = 4000;
const KNOWN_SHOWN: usize = 5;
const KNOWN_QUERY_MAX: usize = 300;
const TOPICS_SHOWN: usize = 60;
/// 원문 언어로 나온 글을 앱 언어로 옮겨 쓰게 하는 지침 (지식 추출과 같이 쓴다).
const RETELL_SKILL: &str = "knowledge/knowledge-retell";

/// `<domain>:<subject>.<attribute>` 꼴인가. 아니면 앱이 후보를 통째로 거절하니 키만 뺀다.
fn is_fact_key(k: &str) -> bool {
    let ok = |s: &str, extra: &[char]| {
        s.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || extra.contains(&c))
    };
    k.split_once(':')
        .is_some_and(|(d, rest)| ok(d, &['.', '_', '-']) && ok(rest, &['.', '_', '-', '/']))
}
/// 모델 한 번의 시간 제한.
const MODEL_TIMEOUT: Duration = Duration::from_secs(300);

/// 단계 한 번 결과 (enrich_runs 한 행).
#[derive(Debug, Clone, Default, Serialize)]
pub struct StageReport {
    pub stage: String,
    pub status: String,
    pub calls: i32,
    pub cost_usd: f64,
    pub counts: BTreeMap<String, i64>,
    pub note: Option<String>,
}

impl StageReport {
    pub(crate) fn bump(&mut self, k: &str, n: i64) {
        *self.counts.entry(k.into()).or_default() += n;
    }
}

/// 모델 한 번. 호출 수 · 비용은 `rep` 에 더한다.
async fn ask(
    env: &EnrichEnv,
    rep: &mut StageReport,
    model: &str,
    system: &str,
    input: &str,
    schema: &Value,
) -> AppResult<Value> {
    let out = env
        .model
        .run(ModelCall {
            model,
            system,
            input,
            schema,
            timeout: MODEL_TIMEOUT,
            language: &env.lang,
        })
        .await?;
    rep.calls += 1;
    rep.cost_usd += out.cost_usd;
    Ok(out.value)
}

/// 배치 자동 분할 후 호출. 반환: (원래 인덱스, 결과 원소).
#[allow(clippy::too_many_arguments)]
async fn batched(
    env: &EnrichEnv,
    rep: &mut StageReport,
    batch: &str,
    model: &str,
    skill: &str,
    ctx: Value,
    inputs: Vec<Value>,
    schema: &Value,
) -> AppResult<Vec<(usize, Value)>> {
    if inputs.is_empty() {
        return Ok(vec![]);
    }
    let system = env.system(skill)?;
    let sizes: Vec<usize> = inputs.iter().map(|v| v.to_string().len()).collect();
    let chunks = tting_task_manager_model::split_batches(&sizes, env.config.batch(batch));
    let mut out = Vec::new();
    for ch in chunks {
        let local: Vec<Value> = ch
            .indices
            .iter()
            .enumerate()
            .map(|(li, &gi)| {
                let mut v = inputs[gi].clone();
                v["i"] = json!(li);
                v
            })
            .collect();
        let input = json!({"context": ctx, "items": local}).to_string();
        let v = ask(env, rep, model, &system, &input, schema).await?;
        for r in v
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let Some(li) = r.get("i").and_then(Value::as_u64).map(|x| x as usize) else {
                continue;
            };
            if let Some(&gi) = ch.indices.get(li) {
                out.push((gi, r));
            }
        }
    }
    Ok(out)
}

fn roster_ctx(env: &EnrichEnv) -> Value {
    json!({
        "me": env.config.me().map(|p| p.handle.clone()),
        "people": env.config.people.iter().map(|p| json!({"handle": p.handle, "name": p.name})).collect::<Vec<_>>(),
        "today": tting_task_manager_base::time::today_kst().to_string(),
    })
}

async fn author_handle(env: &EnrichEnv, id: &str) -> AppResult<Option<String>> {
    Ok(items::author_of(&env.store, id).await?.map(|p| {
        p.meta_str("handle")
            .map(str::to_string)
            .unwrap_or_else(|| p.source_id.clone())
    }))
}

async fn item_input(env: &EnrichEnv, it: &Item) -> AppResult<Value> {
    Ok(json!({
        "kind": it.kind, "source": it.source, "title": it.title,
        "body": clip(it.body.as_deref().unwrap_or(""), BODY_MAX),
        "author": author_handle(env, &it.id).await?,
        "channel": it.meta.get("channel_name"), "at": it.created_at,
    }))
}

fn parse_due(v: &Value) -> Option<NaiveDate> {
    str_arg(v, "due").and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
}

pub async fn e1_summary(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    let pending = items::pending_enrich(&env.store, &MEANING_KINDS, limit).await?;
    let mut inputs = Vec::new();
    for it in &pending {
        inputs.push(item_input(env, it).await?);
    }
    let res = batched(
        env,
        rep,
        "enrich",
        &env.config.models.batch,
        "summary-ask",
        roster_ctx(env),
        inputs,
        &schema::SUMMARY,
    )
    .await?;
    for (gi, r) in res {
        let it = &pending[gi];
        // 의미 1줄: 비어 있으면 제목으로
        let raw = str_arg(&r, "summary")
            .or(it.title.as_deref())
            .unwrap_or(it.kind.as_str());
        let summary = clip_line(&tting_task_manager_scrub::scrub(raw), 200);
        items::merge_meta(
            &env.store,
            &it.id,
            &json!({"summary": summary, "enriched_at": Utc::now()}),
        )
        .await?;
        rep.bump("summarized", 1);
        if r.get("is_ask").and_then(Value::as_bool) == Some(true)
            && save_ask_from(env, it, &r, str_arg(&r, "assignee")).await?
        {
            rep.bump("asks", 1);
        }
    }
    Ok(())
}

/// 담당자가 명부 사람이면 열린 요청 저장. 스레드마다 하나.
async fn save_ask_from(
    env: &EnrichEnv,
    it: &Item,
    r: &Value,
    assignee_handle: Option<&str>,
) -> AppResult<bool> {
    let Some(h) = assignee_handle else {
        return Ok(false);
    };
    let Some(assignee) = items::person_by_handle(&env.store, h).await? else {
        return Ok(false);
    };
    let requester = items::author_of(&env.store, &it.id).await?.map(|p| p.id);
    if requester.as_deref() == Some(assignee.as_str()) {
        return Ok(false); // 스스로에게 한 말
    }
    let title = str_arg(r, "ask_title")
        .or(str_arg(r, "title"))
        .map(str::to_string)
        .unwrap_or_else(|| it.title.clone().unwrap_or_default());
    let (_, created) = items::save_ask(
        &env.store,
        NewAsk {
            origin_item_id: it.id.clone(),
            thread_key: query::thread_key_of(it),
            title: tting_task_manager_scrub::scrub(&title),
            body: it.url.clone(),
            requester,
            assignee: Some(assignee),
            due: parse_due(r),
            account: it.account.clone(),
            quote: str_arg(r, "quote").map(str::to_string),
        },
    )
    .await?;
    Ok(created)
}

pub async fn e3_digest(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    let docs: Vec<Item> = items::pending_flag(&env.store, &["doc"], "meeting", "digest", limit)
        .await?
        .into_iter()
        .filter(|d| {
            d.meta.get("meeting").and_then(Value::as_bool) == Some(true)
                && d.body.as_deref().is_some_and(|b| !b.trim().is_empty())
        })
        .collect();
    let mut inputs = Vec::new();
    for d in &docs {
        inputs.push(json!({"title": d.title, "body": clip(d.body.as_deref().unwrap_or(""), 30_000), "at": d.updated_at}));
    }
    let res = batched(
        env,
        rep,
        "digest",
        &env.config.models.batch,
        "meeting-digest",
        roster_ctx(env),
        inputs,
        &schema::DIGEST,
    )
    .await?;
    for (gi, r) in res {
        let mut d = r.clone();
        if let Some(m) = d.as_object_mut() {
            m.remove("i");
        }
        items::merge_meta(
            &env.store,
            &docs[gi].id,
            &json!({"digest": tting_task_manager_scrub::scrub_value(&d), "digest_at": Utc::now()}),
        )
        .await?;
        rep.bump("digests", 1);
    }
    Ok(())
}

/// 설정에서 지식을 뽑지 않기로 한 이슈인가 (제목 · 프로젝트 · 저장소 이름).
async fn skipped_issue(env: &EnrichEnv, it: &Item) -> AppResult<bool> {
    let cfg = &env.config.knowledge;
    if it.kind != "issue" || cfg.skip_issues.is_empty() {
        return Ok(false);
    }
    let links = items::links_of(&env.store, &it.id).await?;
    let projects = links
        .iter()
        .filter(|l| l.dir == "out" && l.other_kind == "project")
        .filter_map(|l| l.other_title.as_deref());
    let own = [
        it.title.as_deref(),
        it.meta_str("project"),
        it.meta_str("repo"),
    ];
    Ok(cfg.skips_issue(own.into_iter().flatten().chain(projects)))
}

/// 이 항목과 비슷한 확정 지식과 엔티티 사전 (앱의 검색). 모델이 같은 대상이면 그 키를, 같은 엔티티면 그 이름을 그대로 쓰게 보여 준다.
async fn known_knowledge(env: &EnrichEnv, it: &Item) -> AppResult<(Vec<Value>, Vec<Value>)> {
    let query = [it.title.as_deref(), it.meta_str("summary")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if query.trim().is_empty() {
        return Ok(Default::default());
    }
    let args = json!({"query": clip_line(&query, KNOWN_QUERY_MAX), "audience": "personal", "limit": KNOWN_SHOWN * 2, "quiet": true, "entities": true});
    let found = env.app.call_tool("search_knowledge", args).await?;
    let entities = found["entities"].as_array().cloned().unwrap_or_default();
    let known = found
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|k| k["bucket"] == "knowledge" && k["truth"] != "deprecated")
        .take(KNOWN_SHOWN)
        .map(|k| json!({"urn_id": k["urn_id"], "type": k["type"], "title": k["title"], "now": k["snippet"], "fact_key": k["fact_key"], "topic": k["topic"]}))
        .collect();
    Ok((known, entities))
}

/// 모델이 낸 엔티티를 `remember` 의 관계로: 사전에서 고른 `id` 는 그 엔티티의 이름으로, 새 제안은 종류와 이름으로.
fn mention_relations(shown: &[Value], fact: &Value) -> Vec<Value> {
    fact["entities"]
        .as_array()
        .into_iter()
        .flatten()
        .take(schema::MAX_ENTITIES)
        .filter_map(|e| {
            let picked = e["id"]
                .as_str()
                .and_then(|id| id.trim().strip_prefix('e')?.parse::<usize>().ok())
                .and_then(|i| shown.get(i));
            let written = e["name"].as_str().map(str::trim).filter(|n| !n.is_empty());
            let (typ, name, what, picked) = match picked {
                // 사전에서 고른 것을 원문이 다른 이름으로 적었으면 그 이름도 넘긴다: 같은 것인지는 앱이 판정한다
                Some(p) => {
                    let canon = p["name"].as_str()?;
                    match written.filter(|w| !w.eq_ignore_ascii_case(canon)) {
                        Some(w) => (p["type"].as_str()?, w, None, Some(canon)),
                        None => (p["type"].as_str()?, canon, None, None),
                    }
                }
                None => (
                    e["type"]
                        .as_str()
                        .filter(|t| schema::ENTITY_TYPES.contains(t))?,
                    written?,
                    e["what"].as_str(),
                    None,
                ),
            };
            Some(json!({"rel": "mentions", "to": format!("{typ}:{name}"), "what": what, "picked": picked}))
        })
        .collect()
}

/// 주제 폴더(계정의 vault 마다 많이 쓰인 것부터)와 프로젝트 이름. 모델이 주제를 여기서 고른다.
fn topic_ctx(env: &EnrichEnv) -> Value {
    let root = env.paths.vault_root();
    let mut topics: Vec<String> = Vec::new();
    for v in env.config.vaults.keys() {
        for (t, _) in tting_task_manager_vault::okf::knowledge_topics(&root.join(v)) {
            if topics.len() < TOPICS_SHOWN && !topics.contains(&t) {
                topics.push(t);
            }
        }
    }
    let mut projects: Vec<&str> = env
        .config
        .workspaces
        .iter()
        .flat_map(|w| &w.projects)
        .map(|p| p.name.as_str())
        .collect();
    projects.sort_unstable();
    projects.dedup();
    json!({"topics": topics, "projects": projects})
}

/// 제목 · 글이 원문 언어로 나온 사실을 앱 언어로 한 번 옮겨 쓰게 한다. 그래도 아니면 그대로 넘긴다.
async fn facts_in_app_language(
    env: &EnrichEnv,
    rep: &mut StageReport,
    mut res: Vec<(usize, Value)>,
) -> Vec<(usize, Value)> {
    use tting_task_manager_model::retell;
    let mut slots: Vec<(usize, usize, &str)> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (ri, (_, r)) in res.iter().enumerate() {
        for (fi, f) in r["facts"].as_array().into_iter().flatten().enumerate() {
            let said = |k: &str| str_arg(f, k).unwrap_or_default();
            if !retell::needed(&env.lang, &[said("title"), said("text")]) {
                continue;
            }
            for k in ["title", "text"]
                .into_iter()
                .filter(|k| !said(k).is_empty())
            {
                slots.push((ri, fi, k));
                texts.push(said(k).to_string());
            }
        }
    }
    if texts.is_empty() {
        return res;
    }
    let language = tting_task_manager_i18n::language_label(&env.lang);
    let system = env.skills.render(
        RETELL_SKILL,
        "system",
        &tting_task_manager_skills::slots! {"language" => language},
    );
    let asked = match system {
        Ok(system) => {
            let input = retell::request(&env.lang, &texts);
            ask(
                env,
                rep,
                &env.config.models.batch,
                &system,
                &input,
                &retell::SCHEMA,
            )
            .await
        }
        Err(e) => Err(e),
    };
    match asked {
        Ok(v) => {
            for ((ri, fi, k), t) in slots.into_iter().zip(retell::replies(&v, texts.len())) {
                if let Some(t) = t {
                    res[ri].1["facts"][fi][k] = json!(t);
                }
            }
            rep.bump("retold", 1);
        }
        Err(e) => tracing::debug!(error = %e, "retelling extracted knowledge skipped"),
    }
    res
}

pub async fn e4_knowledge(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    let mut pending = Vec::new();
    let mut inputs = Vec::new();
    let mut said = Vec::new();
    let mut shown: Vec<Vec<Value>> = Vec::new();
    for it in items::pending_flag(&env.store, SOURCE_KINDS, "summary", "e4_at", limit).await? {
        if skipped_issue(env, &it).await? {
            items::merge_meta(&env.store, &it.id, &json!({"e4_at": Utc::now()})).await?;
            rep.bump("skipped", 1);
            continue;
        }
        let mut input = item_input(env, &it).await?;
        // 인용문은 이 원문에서 온 것만 받는다 (모델에게 함께 보여 주는 `known` 은 원문이 아니다)
        said.push(tting_task_manager_scrub::scrub(
            &tting_task_manager_base::text::strings_of(&input),
        ));
        input["known"] = match known_knowledge(env, &it).await {
            Ok((k, entities)) => {
                input["entities"] = entities
                    .iter()
                    .enumerate()
                    .map(|(i, e)| json!({"id": format!("e{i}"), "type": e["type"], "name": e["name"], "aliases": e["aliases"]}))
                    .collect();
                shown.push(entities);
                json!(k)
            }
            // 앱 서버가 꺼져 있으면 모델을 부르기 전에 멈추고 다음에 다시
            Err(AppError::Unavailable(e)) => {
                rep.note = Some(format!(
                    "앱 서버 없음 — 건너뜀: {}",
                    tting_task_manager_scrub::scrubbed_line(&e.text, 120)
                ));
                return Ok(());
            }
            Err(e) => {
                tracing::debug!(error = %e, "known knowledge lookup skipped");
                shown.push(Vec::new());
                json!([])
            }
        };
        inputs.push(input);
        pending.push(it);
    }
    let mut ctx = roster_ctx(env);
    let lists = topic_ctx(env);
    ctx["topics"] = lists["topics"].clone();
    ctx["projects"] = lists["projects"].clone();
    let language = tting_task_manager_i18n::language_label(&env.lang);
    ctx["write_in"] = json!(language);
    let res = batched(
        env,
        rep,
        "knowledge",
        &env.config.models.batch,
        "knowledge-extract",
        ctx,
        inputs,
        &schema::knowledge(&language),
    )
    .await?;
    let res = facts_in_app_language(env, rep, res).await;
    let vault_of = |acc: Option<&str>| {
        acc.and_then(|a| env.config.accounts.get(a))
            .and_then(|a| a.vault.clone())
    };
    for (gi, r) in res {
        let it = &pending[gi];
        let mut sent = 0;
        for f in r
            .get("facts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            // 원문에 없는 인용을 단 것은 모델이 지어낸 것으로 보고 저장하지 않는다
            let quote = tting_task_manager_scrub::scrub(str_arg(&f, "quote").unwrap_or(""));
            if !tting_task_manager_base::text::quoted_in(&quote, &said[gi]) {
                rep.bump("unquoted", 1);
                continue;
            }
            let now = str_arg(&f, "text").unwrap_or("");
            let text = match str_arg(&f, "title") {
                Some(title) if title != now => format!("{title}\n{now}"),
                _ => now.to_string(),
            };
            let mut relations = f["relations"].as_array().cloned().unwrap_or_default();
            relations.extend(mention_relations(&shown[gi], &f));
            let args = json!({
                "text": tting_task_manager_scrub::scrub(&text),
                "kind": str_arg(&f, "kind").unwrap_or("fact"),
                "subject": str_arg(&f, "subject"),
                "topic": str_arg(&f, "topic"),
                "fact_key": str_arg(&f, "fact_key").filter(|k| is_fact_key(k)),
                "value": str_arg(&f, "fact_key").filter(|k| is_fact_key(k)).and(str_arg(&f, "value")),
                "same_as": str_arg(&f, "same_as"),
                "relations": relations,
                "quote": quote,
                "source_url": it.url,
                "source_ref": format!("memory:{}", it.id),
                "vault": vault_of(it.account.as_deref()),
                "origin": "enrich",
                "phenomenon_at": it.created_at,
            });
            match env.app.call_tool("remember", args).await {
                Ok(_) => sent += 1,
                // 앱 서버가 꺼져 있으면 이번 회차는 멈추고 다음에 다시
                Err(AppError::Unavailable(e)) => {
                    rep.note = Some(format!(
                        "앱 서버 없음 — 건너뜀: {}",
                        tting_task_manager_scrub::scrubbed_line(&e.text, 120)
                    ));
                    return Ok(());
                }
                Err(e) => tracing::debug!(error = %e, "remember rejected"),
            }
        }
        items::merge_meta(
            &env.store,
            &it.id,
            &json!({"e4_at": Utc::now(), "e4_facts": sent}),
        )
        .await?;
        rep.bump("remembered", sent);
        rep.bump("checked", 1);
    }
    Ok(())
}

pub async fn late_mentions(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    let list = items::with_meta_key(&env.store, "late_addressed", limit).await?;
    let mut inputs = Vec::new();
    let mut handles = Vec::new();
    for it in &list {
        let pid = it.meta_str("late_addressed").unwrap_or("").to_string();
        let h = match items::get_item(&env.store, &pid).await {
            Ok(p) => Some(
                p.meta_str("handle")
                    .map(str::to_string)
                    .unwrap_or(p.source_id),
            ),
            Err(_) => None,
        };
        let mut v = item_input(env, it).await?;
        v["addressed"] = json!(h);
        inputs.push(v);
        handles.push(h);
    }
    let res = batched(
        env,
        rep,
        "enrich",
        &env.config.models.batch,
        "addressed-request",
        roster_ctx(env),
        inputs,
        &schema::ADDRESSED,
    )
    .await?;
    for (gi, r) in &res {
        if r.get("is_ask").and_then(Value::as_bool) == Some(true)
            && save_ask_from(env, &list[*gi], r, handles[*gi].as_deref()).await?
        {
            rep.bump("asks", 1);
        }
    }
    for it in &list {
        items::clear_meta_keys(&env.store, &it.id, &["late_addressed"]).await?;
    }
    rep.bump("rechecked", list.len() as i64);
    Ok(())
}

pub async fn rejudge_threads(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    let asks = items::open_asks(&env.store, None, limit).await?;
    let mut targets = Vec::new();
    let mut inputs = Vec::new();
    for a in asks {
        let tk = a.meta_str("thread_key").unwrap_or("").to_string();
        let since = a
            .meta
            .get("rejudged_at")
            .and_then(Value::as_str)
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.with_timezone(&Utc))
            .or(a.created_at)
            .unwrap_or_else(Utc::now);
        let msgs = items::thread_messages_after(&env.store, &tk, since, 30).await?;
        if msgs.is_empty() {
            continue;
        }
        let assignee = a.meta_str("assignee").map(str::to_string);
        let mut lines = Vec::new();
        for m in &msgs {
            let author = items::author_of(&env.store, &m.id).await?;
            lines.push(json!({
                "author": author.as_ref().map(|p| p.title.clone()),
                "is_assignee": author.as_ref().map(|p| Some(&p.id) == assignee.as_ref()),
                "text": clip(m.body.as_deref().unwrap_or(""), 1500), "at": m.created_at,
            }));
        }
        inputs.push(json!({"ask": a.title, "replies": lines}));
        targets.push(a);
    }
    let res = batched(
        env,
        rep,
        "enrich",
        &env.config.models.batch,
        "thread-rejudge",
        roster_ctx(env),
        inputs,
        &schema::THREADS,
    )
    .await?;
    let mut judged = vec![false; targets.len()];
    for (gi, r) in res {
        judged[gi] = true;
        if r.get("answered").and_then(Value::as_bool) == Some(true) {
            items::close_ask(
                &env.store,
                &targets[gi].id,
                str_arg(&r, "quote").unwrap_or("answered"),
                true,
            )
            .await?;
            rep.bump("auto_closed", 1);
        } else {
            items::merge_meta(
                &env.store,
                &targets[gi].id,
                &json!({"rejudged_at": Utc::now()}),
            )
            .await?;
        }
    }
    rep.bump("judged", judged.iter().filter(|x| **x).count() as i64);
    Ok(())
}

fn day_dir(env: &EnrichEnv, day: NaiveDate) -> Option<std::path::PathBuf> {
    let v = env.config.default_vault()?;
    Some(
        env.paths
            .vault_dir(v)
            .join("episodic")
            .join("day")
            .join(day.to_string()),
    )
}

fn slug(s: &str) -> String {
    let x: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    x.trim_matches('-').to_string()
}

async fn write_digest(
    env: &EnrichEnv,
    rep: &mut StageReport,
    path: &std::path::Path,
    heading: &str,
    rows: &[Item],
) -> AppResult<bool> {
    let marker = format!(
        "<!-- items: {} -->",
        &sha256_hex(
            rows.iter()
                .map(|i| format!("{}{:?}", i.id, i.updated_at))
                .collect::<String>()
        )[..12]
    );
    if std::fs::read_to_string(path).is_ok_and(|t| t.contains(&marker)) {
        return Ok(false);
    }
    let mut inputs = Vec::new();
    for it in rows {
        inputs.push(json!({"kind": it.kind, "source": it.source, "title": it.title, "summary": it.meta.get("summary"), "body": clip(it.body.as_deref().unwrap_or(""), 600), "author": author_handle(env, &it.id).await?, "channel": it.meta.get("channel_name")}));
    }
    let system = env.system("day-digest")?;
    let sizes: Vec<usize> = inputs.iter().map(|v| v.to_string().len()).collect();
    let mut lines = Vec::new();
    for ch in tting_task_manager_model::split_batches(&sizes, env.config.batch("digest")) {
        let local: Vec<Value> = ch
            .indices
            .iter()
            .enumerate()
            .map(|(li, &gi)| {
                let mut v = inputs[gi].clone();
                v["i"] = json!(li);
                v
            })
            .collect();
        let input =
            json!({"context": roster_ctx(env), "heading": heading, "items": local}).to_string();
        let v = ask(
            env,
            rep,
            &env.config.models.batch,
            &system,
            &input,
            &schema::DAY,
        )
        .await?;
        for l in v
            .get("lines")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
        {
            let refs: Vec<String> = l
                .get("refs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|r| {
                    r.as_u64()
                        .and_then(|x| ch.indices.get(x as usize))
                        .and_then(|&gi| rows[gi].url.clone())
                })
                .map(|u| format!("[↗]({u})"))
                .collect();
            lines.push(
                format!(
                    "- {} {}",
                    tting_task_manager_scrub::scrub(str_arg(&l, "text").unwrap_or("")),
                    refs.join(" ")
                )
                .trim_end()
                .to_string(),
            );
        }
    }
    let text = format!("{marker}\n# {heading}\n\n{}\n", lines.join("\n"));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
    }
    std::fs::write(path, text).map_err(AppError::internal)?;
    Ok(true)
}

pub async fn day_digest(env: &EnrichEnv, rep: &mut StageReport, day: NaiveDate) -> AppResult<()> {
    let Some(dir) = day_dir(env, day) else {
        rep.note = Some("기본 vault 없음 — 하루 요약 건너뜀".into());
        return Ok(());
    };
    let rows: Vec<Item> = query::items_on_day(&env.store, day, 400)
        .await?
        .into_iter()
        .filter(|i| i.kind != "task")
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    if write_digest(
        env,
        rep,
        &dir.join("digest.md"),
        &format!("{day} 하루 요약"),
        &rows,
    )
    .await?
    {
        rep.bump("day_files", 1);
    }
    // E6 소식 채널
    let channels: Vec<String> = env
        .config
        .accounts
        .values()
        .filter(|a| a.source == "slack")
        .flat_map(|a| a.channels.clone())
        .map(|c| c.trim_start_matches('#').to_string())
        .collect();
    let mut by_ch: BTreeMap<String, Vec<Item>> = BTreeMap::new();
    for it in rows.iter().filter(|i| i.kind == "message") {
        let cid = it.meta_str("channel_id").unwrap_or("");
        if channels.iter().any(|c| c == cid) {
            let name = it.meta_str("channel_name").unwrap_or(cid).to_string();
            by_ch.entry(name).or_default().push(it.clone());
        }
    }
    for (name, msgs) in by_ch {
        if write_digest(
            env,
            rep,
            &dir.join(format!("channel-{}.md", slug(&name))),
            &format!("{day} #{name}"),
            &msgs,
        )
        .await?
        {
            rep.bump("channel_files", 1);
        }
    }
    Ok(())
}

pub async fn topics(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    for t in items::list_topics(&env.store, limit).await? {
        let members = items::topic_items(&env.store, &t.id, 40).await?;
        if members.is_empty() {
            continue;
        }
        let hash = sha256_hex(
            members
                .iter()
                .map(|i| format!("{}{:?}", i.id, i.updated_at))
                .collect::<String>(),
        )[..16]
            .to_string();
        if t.meta_str("summary_hash") == Some(hash.as_str()) {
            continue;
        }
        let srcs: Vec<Value> = members
            .iter()
            .enumerate()
            .map(|(i, m)| json!({"i": i, "kind": m.kind, "title": m.title, "summary": m.meta.get("summary"), "body": clip(m.body.as_deref().unwrap_or(""), 800)}))
            .collect();
        let input = json!({"topic": t.title, "items": srcs}).to_string();
        let v = ask(
            env,
            rep,
            &env.config.models.batch,
            &env.system("topic-summary")?,
            &input,
            &schema::TOPIC,
        )
        .await?;
        let claims: Vec<Value> = v
            .get("claims")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // 근거 검증 (judge)
        let g_inputs: Vec<Value> = claims
            .iter()
            .map(|c| {
                let src = c.get("ref").and_then(Value::as_u64).and_then(|r| members.get(r as usize));
                json!({"claim": c.get("text"), "source": src.map(|m| clip(m.body.as_deref().or(m.title.as_deref()).unwrap_or(""), 3000))})
            })
            .collect();
        let judged = batched(
            env,
            rep,
            "grounding",
            &env.config.models.judge,
            "grounding",
            json!({"topic": t.title}),
            g_inputs,
            &schema::GROUNDING,
        )
        .await?;
        let mut kept = Vec::new();
        for (gi, r) in judged {
            if r.get("grounded").and_then(Value::as_bool) == Some(true) {
                let c = &claims[gi];
                let url = c
                    .get("ref")
                    .and_then(Value::as_u64)
                    .and_then(|r| members.get(r as usize))
                    .and_then(|m| m.url.clone());
                kept.push(json!({"text": c.get("text"), "quote": c.get("quote"), "url": url}));
            }
        }
        rep.bump("claims", claims.len() as i64);
        rep.bump("grounded", kept.len() as i64);
        let patch = json!({"summary": tting_task_manager_scrub::scrub(str_arg(&v, "summary").unwrap_or("")), "claims": tting_task_manager_scrub::scrub_value(&json!(kept)), "grounded_at": Utc::now(), "summary_hash": hash});
        items::merge_meta(&env.store, &t.id, &patch).await?;
        rep.bump("topics", 1);
    }
    Ok(())
}

/// 단계 실행 + enrich_runs 기록.
pub async fn run_stage(env: &EnrichEnv, stage: &str) -> AppResult<StageReport> {
    if !ORDER.contains(&stage) {
        return Err(AppError::invalid(format!(
            "unknown stage: {stage} (summary|digest|knowledge|late|threads|day|topics|layers)"
        )));
    }
    let run = ops::start_enrich_run(&env.store, stage).await?;
    let mut rep = StageReport {
        stage: stage.into(),
        status: "ok".into(),
        ..Default::default()
    };
    let res = match stage {
        "summary" => e1_summary(env, &mut rep, 200).await,
        "digest" => e3_digest(env, &mut rep, 20).await,
        "knowledge" => e4_knowledge(env, &mut rep, 100).await,
        "late" => late_mentions(env, &mut rep, 50).await,
        "threads" => rejudge_threads(env, &mut rep, 50).await,
        "day" => day_digest(env, &mut rep, tting_task_manager_base::time::today_kst()).await,
        "topics" => topics(env, &mut rep, 30).await,
        "layers" => crate::layers::layers(env, &mut rep).await,
        _ => Ok(()),
    };
    if let Err(e) = res {
        rep.status = if matches!(e, AppError::Unavailable(_)) {
            "skipped".into()
        } else {
            "error".into()
        };
        rep.note = Some(tting_task_manager_scrub::scrubbed_line(&e.to_string(), 300));
    }
    let note = match (&rep.note, rep.counts.is_empty()) {
        (Some(n), _) => Some(format!("{n} {}", json!(rep.counts))),
        (None, false) => Some(json!(rep.counts).to_string()),
        _ => None,
    };
    ops::finish_enrich_run(
        &env.store,
        run,
        rep.calls,
        rep.cost_usd,
        &rep.status,
        note.as_deref(),
    )
    .await?;
    Ok(rep)
}

/// 순서: 요약 → 늦은 멘션 → 스레드 → 회의록 → 지식 → 하루 → 주제 → vault 층.
pub const ORDER: [&str; 8] = [
    "summary",
    "late",
    "threads",
    "digest",
    "knowledge",
    "day",
    "topics",
    "layers",
];
