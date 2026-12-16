//! E1~E8 단계. 모델은 무도구 JSON 만 돌려주고, DB·Vault 쓰기는 여기 코드가 한다.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use tting_os_base::hash::sha256_hex;
use tting_os_base::text::{clip, clip_line};
use tting_os_base::{AppError, AppResult};
use tting_os_mcp::str_arg;
use tting_os_model::ModelCall;
use tting_os_store::items::{self, Item, NewAsk};
use tting_os_store::{ops, query};

use crate::env::EnrichEnv;

/// 의미 1줄(`meta.summary`) 대상 = 저장되는 원문 전부 (원문 + 프로젝트). 마지막 `project` 만 원문이 아니다.
pub const MEANING_KINDS: [&str; 7] = [
    "message", "issue", "doc", "mail", "event", "commit", "project",
];
const SOURCE_KINDS: &[&str] = MEANING_KINDS.split_last().unwrap().1;
const BODY_MAX: usize = 4000;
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

fn obj(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

/// `{items:[{i, ...}]}` 스키마.
fn items_schema(item_props: Value, required: &[&str]) -> Value {
    let mut props = item_props;
    props["i"] = json!({"type": "integer"});
    let mut req = vec!["i"];
    req.extend_from_slice(required);
    obj(
        json!({"items": {"type": "array", "items": obj(props, &req)}}),
        &["items"],
    )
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
    let chunks = tting_os_model::split_batches(&sizes, env.config.batch(batch));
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
        "today": tting_os_base::time::today_kst().to_string(),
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

/// E1/E2 요약 + 요청 감지 스키마.
pub fn summary_schema() -> Value {
    items_schema(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "summary": {"type": "string"},
            "is_ask": {"type": "boolean"}, "ask_title": {"type": "string"},
            "assignee": {"type": ["string", "null"]}, "due": {"type": ["string", "null"]},
        }),
        &["quote", "reasoning", "summary", "is_ask"],
    )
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
        &summary_schema(),
    )
    .await?;
    for (gi, r) in res {
        let it = &pending[gi];
        // 의미 1줄: 비어 있으면 제목으로
        let raw = str_arg(&r, "summary")
            .or(it.title.as_deref())
            .unwrap_or(it.kind.as_str());
        let summary = clip_line(&tting_os_scrub::scrub(raw), 200);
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
            title: tting_os_scrub::scrub(&title),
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

/// E3 회의록 요지 스키마.
pub fn digest_schema() -> Value {
    items_schema(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"}, "summary": {"type": "string"},
            "decisions": {"type": "array", "items": {"type": "string"}},
            "action_items": {"type": "array", "items": obj(json!({"owner": {"type": ["string","null"]}, "text": {"type": "string"}, "due": {"type": ["string","null"]}}), &["text"])},
        }),
        &["quote", "reasoning", "summary", "decisions", "action_items"],
    )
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
        &digest_schema(),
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
            &json!({"digest": tting_os_scrub::scrub_value(&d), "digest_at": Utc::now()}),
        )
        .await?;
        rep.bump("digests", 1);
    }
    Ok(())
}

/// E4 결정·약속·사람 정보 → 앱 remember 스키마.
pub fn knowledge_schema() -> Value {
    let fact = obj(
        json!({
            "quote": {"type": "string"}, "reasoning": {"type": "string"},
            "kind": {"type": "string", "enum": ["decision", "promise", "fact", "preference", "rule"]},
            "text": {"type": "string"}, "subject": {"type": ["string", "null"]},
        }),
        &["quote", "reasoning", "kind", "text"],
    );
    items_schema(
        json!({"facts": {"type": "array", "items": fact}}),
        &["facts"],
    )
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

pub async fn e4_knowledge(env: &EnrichEnv, rep: &mut StageReport, limit: i64) -> AppResult<()> {
    let mut pending = Vec::new();
    let mut inputs = Vec::new();
    for it in items::pending_flag(&env.store, SOURCE_KINDS, "summary", "e4_at", limit).await? {
        if skipped_issue(env, &it).await? {
            items::merge_meta(&env.store, &it.id, &json!({"e4_at": Utc::now()})).await?;
            rep.bump("skipped", 1);
            continue;
        }
        inputs.push(item_input(env, &it).await?);
        pending.push(it);
    }
    let res = batched(
        env,
        rep,
        "knowledge",
        &env.config.models.batch,
        "knowledge-extract",
        roster_ctx(env),
        inputs,
        &knowledge_schema(),
    )
    .await?;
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
            let args = json!({
                "text": tting_os_scrub::scrub(str_arg(&f, "text").unwrap_or("")),
                "kind": str_arg(&f, "kind").unwrap_or("fact"),
                "subject": str_arg(&f, "subject"),
                "quote": tting_os_scrub::scrub(str_arg(&f, "quote").unwrap_or("")),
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
                        tting_os_scrub::scrubbed_line(&e.text, 120)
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

/// 늦게 붙은 멘션 재추출 스키마.
pub fn addressed_schema() -> Value {
    items_schema(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "is_ask": {"type": "boolean"}, "title": {"type": "string"}, "due": {"type": ["string","null"]}}),
        &["quote", "reasoning", "is_ask"],
    )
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
        &addressed_schema(),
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

/// 열린 요청 스레드 재판정 (자동 닫기) 스키마.
pub fn threads_schema() -> Value {
    items_schema(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "answered": {"type": "boolean"}}),
        &["quote", "reasoning", "answered"],
    )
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
        &threads_schema(),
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

/// E5/E6 하루 · 채널 요약 → Vault 스키마.
pub fn day_schema() -> Value {
    let line = obj(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "text": {"type": "string"}, "refs": {"type": "array", "items": {"type": "integer"}}}),
        &["quote", "reasoning", "text", "refs"],
    );
    obj(
        json!({"lines": {"type": "array", "items": line}}),
        &["lines"],
    )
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
    for ch in tting_os_model::split_batches(&sizes, env.config.batch("digest")) {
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
            &day_schema(),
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
                    tting_os_scrub::scrub(str_arg(&l, "text").unwrap_or("")),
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

/// E8 주제 요약 + 근거 검증 스키마.
pub fn topic_schema() -> Value {
    let claim = obj(
        json!({"quote": {"type": "string"}, "text": {"type": "string"}, "ref": {"type": "integer"}}),
        &["quote", "text", "ref"],
    );
    obj(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "summary": {"type": "string"}, "claims": {"type": "array", "items": claim}}),
        &["quote", "reasoning", "summary", "claims"],
    )
}

pub fn grounding_schema() -> Value {
    items_schema(
        json!({"quote": {"type": "string"}, "reasoning": {"type": "string"}, "grounded": {"type": "boolean"}}),
        &["quote", "reasoning", "grounded"],
    )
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
            &topic_schema(),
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
            &grounding_schema(),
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
        let patch = json!({"summary": tting_os_scrub::scrub(str_arg(&v, "summary").unwrap_or("")), "claims": tting_os_scrub::scrub_value(&json!(kept)), "grounded_at": Utc::now(), "summary_hash": hash});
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
        "day" => day_digest(env, &mut rep, tting_os_base::time::today_kst()).await,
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
        rep.note = Some(tting_os_scrub::scrubbed_line(&e.to_string(), 300));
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
