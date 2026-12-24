//! kg sync · 임베딩 · 검색 · 기억 수명주기를 `Ctx` 위에서 조립한다. RPC·도구·루프가 함께 쓴다.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use chrono::Utc;
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::time::today_kst;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_index::{IndexSet, Indexes, Status, index_set};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_search::fetch::QualCtx;
use tting_task_manager_search::{FuseOpts, Scored};
use tting_task_manager_vault::okf::{bundle_md_files, vault_bundles};

use crate::embed::{self, EmbedReport};
use crate::entity_link::LinkReport;
use crate::fetch::KgQuery;
use crate::kg::{self, SyncReport};
use crate::memory::{self, Judge, RememberArgs, ReviewCtx};
use crate::meta;
use crate::ontology::TBox;
use crate::queries;

const EXTRACT_SKILL: &str = "knowledge/knowledge-extract";
const CONFLICT_SKILL: &str = "knowledge/knowledge-conflict";
const RELEVANCE_SKILL: &str = "knowledge/knowledge-relevance";
const REWRITE_SKILL: &str = "knowledge/knowledge-rewrite";
const RETELL_SKILL: &str = "knowledge/knowledge-retell";
const PER_CHANNEL: usize = 30;
const SEMANTIC_HINTS: usize = 10;
const SEMANTIC_HINT_MIN: f32 = 0.5;
const VAULT_FINGERPRINT: &str = "vault_fingerprint";
const ENTITY_PAIRS_PER_DAY: usize = 200;

pub fn tbox(ctx: &Ctx) -> AppResult<TBox> {
    TBox::load(&ctx.paths.ontology_file())
}

pub(crate) fn judge(ctx: &Ctx) -> Judge {
    Judge::live(
        ctx.config().models.judge,
        Duration::from_secs(180),
        ctx.lang(),
    )
}

fn skill_system(ctx: &Ctx, id: &str) -> AppResult<String> {
    Ok(ctx.skills.get().require_section(id, "system")?.to_string())
}

fn extract_system(ctx: &Ctx, tb: &TBox) -> AppResult<String> {
    let skills = ctx.skills.get();
    let schema = tb.schema_prompt(&skills, EXTRACT_SKILL)?;
    skills.render(
        EXTRACT_SKILL,
        "system",
        &tting_task_manager_skills::slots! {"schema" => schema, "language" => ctx.lang_label()},
    )
}

pub fn conflict_system(ctx: &Ctx) -> AppResult<String> {
    skill_system(ctx, CONFLICT_SKILL)
}

pub fn relevance_system(ctx: &Ctx) -> AppResult<String> {
    skill_system(ctx, RELEVANCE_SKILL)
}

pub(crate) fn retell_system(ctx: &Ctx) -> AppResult<String> {
    ctx.skills.get().render(
        RETELL_SKILL,
        "system",
        &tting_task_manager_skills::slots! {"language" => ctx.lang_label()},
    )
}

pub fn rewrite_system(ctx: &Ctx) -> AppResult<String> {
    ctx.skills.get().render(
        REWRITE_SKILL,
        "system",
        &tting_task_manager_skills::slots! {"language" => ctx.lang_label()},
    )
}

fn index_set_of(ctx: &Ctx) -> AppResult<Arc<IndexSet>> {
    index_set(ctx).ok_or_else(|| AppError::unavailable("search index is not open"))
}

/// kg 와 검색이 읽고 쓰는 파생 색인. 아직 없으면 `unavailable`.
pub(crate) fn index(ctx: &Ctx) -> AppResult<Arc<Indexes>> {
    index_set_of(ctx)?.current()
}

/// vault export → TBox 검증 → 추론 → `index/graph.sqlite` 적재 · 전문 검색 반영. `embed_too` 면 벡터도.
pub async fn run_kg_sync(ctx: &Ctx, embed_too: bool, force: bool) -> AppResult<SyncReport> {
    let idx = index(ctx)?;
    let tb = tbox(ctx)?;
    let ex = tting_task_manager_vault::export_all(ctx);
    let mut rep = kg::sync_export(&idx, &tb, &ex, force, Utc::now())?;
    if embed_too {
        rep.embed = Some(run_embed(ctx, false).await?);
    }
    ctx.events.changed("knowledge");
    Ok(rep)
}

/// 개념 벡터 채우기 (임베더가 없으면 임베딩 캐시만 쓰고 남은 수를 알려 준다).
pub(crate) async fn run_embed(ctx: &Ctx, force: bool) -> AppResult<EmbedReport> {
    let set = index_set_of(ctx)?;
    let idx = set.current()?;
    let texts = kg::update_embed_hashes(&idx.graph)?;
    let cfg = ctx.config();
    let e = embed::select(
        &cfg.embeddings,
        &ctx.paths.embed_models_dir(),
        Duration::from_millis(2500),
    )
    .await;
    embed::sync_embeddings(&set, &idx, e.as_deref(), &texts, force).await
}

pub struct SearchOut {
    pub items: Vec<Scored>,
    pub semantic: bool,
    /// 색인이 아직 없어 원본 제목 일치로 답했다 (화면: "검색 준비 중").
    pub preparing: bool,
    pub rerank: crate::rerank::RerankInfo,
}

#[derive(Debug, Clone, Default)]
pub struct SearchReq {
    pub q: String,
    pub limit: usize,
    pub semantic: bool,
    pub audience: String,
    /// app 버킷(할 일·Run·대화)까지.
    pub include_app: bool,
    pub ctx: QualCtx,
    pub surface: &'static str,
    /// 재정렬 강제 (None = 설정 `knowledge.rerank.enabled`).
    pub rerank: Option<bool>,
    /// 앱이 스스로 찾는 것: 검색 기록(0건 검색 집계)에 남기지 않는다.
    pub quiet: bool,
}

pub async fn hybrid_search(ctx: &Ctx, r: &SearchReq) -> AppResult<SearchOut> {
    let cfg = ctx.config();
    let ko = &cfg.knowledge;
    let vaults = queries::allowed_vaults(&cfg, &r.audience);
    let ready = index_set(ctx)
        .filter(|s| s.status() != Status::Preparing)
        .map(|s| s.current())
        .transpose()?;
    let mut cands = Vec::new();
    let mut semantic = false;
    match &ready {
        Some(idx) => {
            let qvec = if r.semantic {
                embed::try_embed_texts(
                    &cfg.embeddings,
                    &ctx.paths.embed_models_dir(),
                    std::slice::from_ref(&r.q),
                    embed::REALTIME_TIMEOUT,
                )
                .await
            } else {
                None
            };
            let index_model = idx.manifest().build.embedding_model;
            let qvec = qvec.filter(|(m, _)| index_model.as_deref() == Some(m.as_str()));
            semantic = qvec.is_some();
            let q = KgQuery {
                q: &r.q,
                qvec: qvec.as_ref().map(|(m, v)| (m.as_str(), v[0].as_slice())),
                vaults: vaults.as_deref(),
                ctx: r.ctx.clone(),
                per_channel: PER_CHANNEL,
            };
            cands.extend(crate::fetch::kg_candidates(idx, &q)?);
            if r.include_app
                && let Ok(app) = ctx.app_sqlite()
            {
                cands.extend(
                    tting_task_manager_search::fetch::app_candidates(
                        idx,
                        app,
                        &r.q,
                        q.qvec,
                        PER_CHANNEL,
                    )
                    .await?,
                );
            }
        }
        None => {
            let ex = tting_task_manager_vault::export_all(ctx);
            cands.extend(crate::fetch::vault_title_match(
                &ex,
                &r.q,
                vaults.as_deref(),
                &r.ctx,
                PER_CHANNEL,
            ));
            if r.include_app
                && let Ok(app) = ctx.app_sqlite()
            {
                cands.extend(
                    tting_task_manager_search::fetch::app_title_match(app, &r.q, PER_CHANNEL)
                        .await?,
                );
            }
        }
    }
    let mut items = tting_task_manager_search::fuse(
        cands,
        FuseOpts {
            limit: r.limit.max(1),
            ..Default::default()
        },
    );
    // 최종 히트만 vault 본문 지연 로드 (snippet)
    let root = ctx.paths.vault_root();
    for s in items.iter_mut() {
        if s.candidate.snippet.is_empty()
            && let Some(p) = s.candidate.meta.get("path").and_then(Value::as_str)
            && let Ok(t) = std::fs::read_to_string(root.join(p))
        {
            s.candidate.snippet = clip_line(tting_task_manager_vault::fm::split(&t).1, 160);
        }
    }
    // 상위 K 재정렬 (판정 모델 listwise, 엄격한 시간 제한 · 실패 시 그대로)
    let mut rinfo = crate::rerank::RerankInfo::default();
    if r.rerank.unwrap_or(ko.rerank.enabled) && items.len() > 1 {
        match skill_system(ctx, crate::rerank::SKILL) {
            Ok(sys) => {
                let j = Judge::live(
                    ko.rerank
                        .model
                        .clone()
                        .unwrap_or_else(|| cfg.models.judge.clone()),
                    Duration::from_millis(ko.rerank.timeout_ms),
                    ctx.lang(),
                );
                let (out, info) = crate::rerank::rerank(
                    &j,
                    &sys,
                    &r.q,
                    items,
                    ko.rerank.top_k,
                    Duration::from_millis(ko.rerank.timeout_ms),
                )
                .await;
                items = out;
                rinfo = info;
            }
            Err(e) => rinfo.fallback = Some(e.to_string()),
        }
    }
    if let Ok(app) = ctx.app_sqlite()
        && !r.quiet
    {
        let top: Vec<Value> = items
            .iter()
            .take(5)
            .map(|s| json!({"id": s.candidate.id, "score": s.score}))
            .collect();
        crate::search_log::log(app, r.surface, &r.q, items.len(), &Value::Array(top)).await;
    }
    Ok(SearchOut {
        items,
        semantic,
        preparing: ready.is_none(),
        rerank: rinfo,
    })
}

pub fn search_item(s: &Scored) -> Value {
    let m = &s.candidate.meta;
    json!({
        "key": s.candidate.id,
        "urn_id": m.get("urn_id"),
        "type": m.get("type"),
        "title": s.candidate.title,
        "snippet": s.candidate.snippet,
        "score": (s.score * 100000.0).round() / 100000.0,
        "channels": s.channels,
        "bucket": s.candidate.bucket.name(),
        "truth": s.candidate.truth,
        "path": m.get("path"),
        "fact_key": m.get("fact_key"),
        "topic": queries::topic_of(m.get("path").and_then(Value::as_str)),
    })
}

/// 시험 문제의 재료: 내가 볼 수 있는 vault 의 지금 맞는 진술 모두.
pub fn statements(ctx: &Ctx) -> AppResult<Vec<queries::Statement>> {
    let vaults = queries::allowed_vaults(&ctx.config(), "personal");
    let idx = index(ctx)?;
    queries::statements(&idx, &tbox(ctx)?, vaults.as_deref())
}

/// 지식 결과마다 그것이 대체한 앞의 말을 `was` 로 붙인다 (새것부터). 도구로 읽는 쪽이 지난 값을 지금 값으로 읽지 않게 한다.
pub fn add_history(ctx: &Ctx, items: &mut [Value]) {
    const SHOWN: usize = 3;
    let Ok(idx) = index(ctx) else {
        return;
    };
    for it in items {
        let Some(key) = it.get("key").and_then(Value::as_str) else {
            continue;
        };
        let earlier = match queries::earlier(&idx, key) {
            Ok(e) if !e.is_empty() => e,
            _ => continue,
        };
        let was: Vec<Value> = earlier
            .iter()
            .take(SHOWN)
            .map(|(at, said)| json!({"said": clip_line(said, 200), "at": at}))
            .collect();
        it["was"] = json!(was);
    }
}

/// CQ-1 (DB 후보 + 실시간 임베딩).
pub async fn check_duplicate(
    ctx: &Ctx,
    d: &crate::cq1::WorkDraft,
    audience: &str,
) -> AppResult<crate::cq1::DupResult> {
    let cfg = ctx.config();
    let tb = tbox(ctx)?;
    let vaults = queries::allowed_vaults(&cfg, audience);
    let mut cands = Vec::new();
    if let Ok(app) = ctx.app_sqlite() {
        cands.extend(crate::cq1::task_candidates(app, d).await);
    }
    if let Ok(idx) = index(ctx) {
        cands.extend(crate::cq1::kg_candidates(&idx, d, vaults.as_deref())?);
    }
    // 실시간 임베딩 비용 때문에 어휘 점수 상위 후보만 임베딩한다
    let mut by_lex: Vec<(usize, f64)> = cands
        .iter()
        .enumerate()
        .map(|(i, c)| (i, crate::cq1::lexical(d, c).0))
        .collect();
    by_lex.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let top: Vec<usize> = by_lex
        .iter()
        .take(crate::cq1::EMBED_TOP)
        .map(|x| x.0)
        .collect();
    let mut texts = vec![d.text()];
    texts.extend(top.iter().map(|i| cands[*i].text()));
    let vecs = if top.is_empty() {
        None
    } else {
        embed::try_embed_texts(
            &cfg.embeddings,
            &ctx.paths.embed_models_dir(),
            &texts,
            embed::REALTIME_TIMEOUT,
        )
        .await
    };
    let res = match &vecs {
        Some((_, v)) => {
            let m: BTreeMap<String, Vec<f32>> = top
                .iter()
                .zip(v.iter().skip(1))
                .map(|(i, v)| (cands[*i].id.clone(), v.clone()))
                .collect();
            crate::cq1::rank(d, &cands, Some((&v[0], &m)), Utc::now(), &tb)
        }
        None => crate::cq1::rank(d, &cands, None, Utc::now(), &tb),
    };
    Ok(res)
}

/// CQ-1 + 모호 구간 4지선다 토너먼트 (`knowledge.judge_duplicate`).
pub(crate) async fn judge_duplicate(
    ctx: &Ctx,
    d: &crate::cq1::WorkDraft,
    timeout: Duration,
) -> AppResult<crate::dupjudge::JudgedDup> {
    let base = check_duplicate(ctx, d, "personal").await?;
    let sys = skill_system(ctx, crate::dupjudge::SKILL)?;
    let j = Judge::live(ctx.config().models.judge, timeout, ctx.lang());
    Ok(crate::dupjudge::tournament(&j, &sys, d, base, timeout).await)
}

/// 커뮤니티 요약 → 목차 · kg sync.
pub async fn communities(ctx: &Ctx, judge: &crate::memory::Judge) -> AppResult<Value> {
    let cfg = ctx.config();
    let ko = &cfg.knowledge;
    let def = cfg
        .default_vault()
        .ok_or_else(|| AppError::invalid("no vault is configured"))?
        .to_string();
    let sys = skill_system(ctx, crate::community::SKILL)?;
    let root = ctx.paths.vault_root();
    let rep = crate::community::run(
        index(ctx)?.as_ref(),
        &root,
        &def,
        judge,
        &sys,
        ko.community.min_size,
        ko.community.max_summaries,
        Utc::now(),
    )
    .await?;
    for v in &rep.vaults {
        let title = cfg.vaults.get(v).and_then(|x| x.title.clone());
        tting_task_manager_vault::reindex(&root, v, title.as_deref())?;
    }
    let sync = if rep.vaults.is_empty() {
        None
    } else {
        Some(run_kg_sync(ctx, true, false).await?)
    };
    Ok(json!({"communities": rep, "sync": sync}))
}

/// 하루 한 번 하는 일: 시간 롤업 · 커뮤니티 요약 · 비슷한 엔티티 합치기 · 관계 다시 쌓기. 하나가 실패해도 나머지는 한다.
pub async fn daily_layers(ctx: &Ctx, judge: &Judge) {
    if let Err(e) = rollup(ctx).await {
        tracing::warn!(error = %e, "rollup failed");
    }
    if let Err(e) = communities(ctx, judge).await {
        tracing::warn!(error = %e, "community summary failed");
    }
    if let Err(e) = merge_entities(ctx, judge).await {
        tracing::warn!(error = %e, "entity merge failed");
    }
    if let Err(e) = reaccumulate(ctx).await {
        tracing::warn!(error = %e, "relation reaccumulation failed");
    }
}

/// 시간 롤업 (모든 vault) → 바뀌었으면 kg sync.
pub async fn rollup(ctx: &Ctx) -> AppResult<Value> {
    let cfg = ctx.config();
    let ko = &cfg.knowledge;
    let root = ctx.paths.vault_root();
    let sys = if ko.rollup.llm {
        skill_system(ctx, crate::rollup::SKILL).ok()
    } else {
        None
    };
    let j = Judge::live(
        cfg.models.batch.clone(),
        Duration::from_secs(120),
        ctx.lang(),
    );
    let mut out = serde_json::Map::new();
    let mut changed = false;
    for v in cfg.vaults.keys() {
        let r =
            crate::rollup::run_vault(&root, v, sys.as_deref().map(|s| (&j, s)), Utc::now()).await?;
        changed |= r.written > 0 || r.marked > 0;
        out.insert(v.clone(), serde_json::to_value(r)?);
    }
    let sync = if changed && index(ctx).is_ok() {
        Some(run_kg_sync(ctx, true, false).await?)
    } else {
        None
    };
    Ok(json!({"vaults": out, "sync": sync}))
}

/// 주간 진화 제안 쓰기 (자동 적용 없음).
pub async fn feedback(ctx: &Ctx) -> AppResult<crate::feedback::FeedbackReport> {
    let tb = tbox(ctx)?;
    let idx = index(ctx).ok();
    let mut rep =
        crate::feedback::collect(ctx.app_sqlite().ok(), idx.as_deref(), &tb, Utc::now()).await?;
    let date = today_kst().to_string();
    crate::feedback::write(
        &crate::feedback::proposals_dir(&ctx.paths.home),
        &date,
        &mut rep,
    )?;
    ctx.events.changed("knowledge");
    Ok(rep)
}

pub(crate) fn proposals(ctx: &Ctx) -> Value {
    crate::feedback::list(
        &crate::feedback::proposals_dir(&ctx.paths.home),
        today_kst(),
    )
}

/// app 작업 상태 → episodic 거울.
pub async fn mirror(ctx: &Ctx) -> AppResult<crate::mirror::MirrorReport> {
    let cfg = ctx.config();
    let def = cfg
        .default_vault()
        .ok_or_else(|| AppError::invalid("no vault is configured"))?
        .to_string();
    let vaults: Vec<String> = cfg.vaults.keys().cloned().collect();
    crate::mirror::run(
        ctx.app_sqlite()?,
        &ctx.paths.vault_root(),
        &def,
        &vaults,
        cfg.me().map(|p| p.handle.as_str()),
        Utc::now(),
    )
    .await
}

pub async fn team_memory(ctx: &Ctx, a: &queries::TeamMemoryArgs) -> AppResult<Value> {
    let cfg = ctx.config();
    let tb = tbox(ctx)?;
    let idx = index(ctx)?;
    let mut sem = Vec::new();
    if let Some(q) = a.query.as_deref().filter(|q| !q.is_empty())
        && let Some((m, v)) = embed::try_embed_texts(
            &cfg.embeddings,
            &ctx.paths.embed_models_dir(),
            &[q.to_string()],
            embed::REALTIME_TIMEOUT,
        )
        .await
    {
        let vaults = queries::allowed_vaults(&cfg, a.audience.as_deref().unwrap_or("team"));
        sem = crate::fetch::kg_semantic(&idx, &m, &v[0], vaults.as_deref(), SEMANTIC_HINTS)?
            .into_iter()
            .filter(|(_, s)| *s >= SEMANTIC_HINT_MIN)
            .map(|(n, _)| n.key)
            .collect();
    }
    queries::team_memory(&idx, ctx.app_sqlite().ok(), &cfg, &tb, a, &sem, Utc::now()).await
}

pub async fn trace(ctx: &Ctx, a: &queries::TraceArgs, audience: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let idx = index(ctx)?;
    let vaults = queries::allowed_vaults(&cfg, audience);
    let seeds = match (&a.node_key, &a.query) {
        (Some(k), _) => vec![k.clone()],
        (None, Some(q)) => queries::seed_nodes(&idx, q, vaults.as_deref())?,
        _ => return Err(AppError::invalid("`query` or `node_key` is required")),
    };
    queries::trace_history(&idx, a, &seeds, vaults.as_deref())
}

pub async fn health(ctx: &Ctx) -> AppResult<Value> {
    let set = index_set_of(ctx)?;
    let idx = set.current()?;
    let mut v = queries::memory_health(&set, &idx, ctx.app_sqlite().ok(), Utc::now()).await?;
    v["entities"] = crate::entity_work::health(ctx, &idx).await?;
    v["evolution"] = proposals(ctx);
    v["semantic"] = semantic_status(ctx);
    Ok(v)
}

/// 뜻으로 찾기가 무엇으로 도는가: 앱 안의 모델(받은 정도까지) · 라우터 · 꺼짐.
fn semantic_status(ctx: &Ctx) -> Value {
    let cfg = ctx.config();
    match embed::local(&cfg.embeddings, &ctx.paths.embed_models_dir()) {
        Some(local) => {
            let s = local.status();
            json!({"provider": "local", "model": tting_task_manager_embed::MODEL, "state": s.state, "received": s.received, "total": s.total})
        }
        None if cfg.embeddings.local => {
            json!({"provider": "router", "model": cfg.embeddings.router_model})
        }
        None => json!({"provider": "off"}),
    }
}

/// 한 프로세스에서 한 번: 받아 둔 모델로 빠진 벡터를 채웠는가.
static VECTORS_FILLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 앱 안의 임베딩 모델을 쓰는 설정이면 모델을 준비한다. 없으면 뒤에서 받고, 있으면 빠진 벡터를 채운다
/// (모델을 색인보다 늦게 받았거나, 채우다가 앱이 꺼졌을 때). 캐시에 있는 벡터는 다시 만들지 않는다.
pub async fn prepare_local_embeddings(ctx: &Arc<Ctx>) -> AppResult<()> {
    use std::sync::atomic::Ordering;
    let cfg = ctx.config();
    let Some(local) = embed::local(&cfg.embeddings, &ctx.paths.embed_models_dir()) else {
        return Ok(());
    };
    if !local.present() {
        // 설치본만 받는다. 개발 빌드와 시험용 홈은 받아 둔 모델이 있을 때만 쓴다.
        if !(tting_task_manager_base::RELEASE && !tting_task_manager_platform::is_dev_home()) {
            return Ok(());
        }
        let c = ctx.clone();
        local.fetch(move || {
            VECTORS_FILLED.store(false, Ordering::SeqCst);
            c.events.changed("knowledge");
        });
        return Ok(());
    }
    if VECTORS_FILLED.load(Ordering::SeqCst) {
        return Ok(());
    }
    let Some(job) = tting_task_manager_index::index_job(ctx) else {
        return Ok(());
    };
    if job.set().status() != Status::Ready {
        return Ok(());
    }
    let items = job.refill_vectors().await?;
    let concepts = run_embed(ctx, false).await?;
    VECTORS_FILLED.store(true, Ordering::SeqCst);
    tracing::info!(
        items,
        concepts = concepts.embedded,
        "vectors filled with the local model"
    );
    ctx.events.changed("knowledge");
    Ok(())
}

/// 이 말의 임베딩을 채운다: 뜻이 가까운 확정 진술을 견줄 대상으로 올리는 데 쓴다. 임베더가 없으면 그대로 둔다.
pub(crate) async fn with_vector(ctx: &Ctx, a: &RememberArgs) -> RememberArgs {
    let mut a = a.clone();
    if a.near.is_none() {
        a.near = embed::try_embed_texts(
            &ctx.config().embeddings,
            &ctx.paths.embed_models_dir(),
            &[a.embed_text()],
            embed::REALTIME_TIMEOUT,
        )
        .await
        .and_then(|(model, mut v)| v.pop().map(|v| (model, v)));
    }
    a
}

pub async fn remember(ctx: &Ctx, a: &RememberArgs) -> AppResult<memory::RememberResult> {
    let idx = index(ctx).ok();
    let a = &with_vector(ctx, a).await;
    let r = memory::remember(
        ctx.app_sqlite()?,
        idx.as_deref(),
        &ctx.config(),
        &tbox(ctx)?,
        a,
        Utc::now(),
    )
    .await?;
    ctx.events.changed("knowledge");
    Ok(r)
}

fn human(ctx: &Ctx) -> String {
    format!(
        "human:{}",
        ctx.config().me().map_or("me", |p| p.handle.as_str())
    )
}

/// 새 지식 파일이 바로 검색되게 한다 (임베딩은 vault 적재 루프가).
/// 정해진 말이 새로 들어왔으면 같은 대상의 앞선 제안 · 요청을 닫고 한 번 더 맞춘다.
async fn sync_saved(ctx: &Ctx) {
    if let Err(e) = run_kg_sync(ctx, false, false).await {
        tracing::warn!(error = %e, "kg sync after saving knowledge failed");
        return;
    }
    let closed = match (index(ctx), tbox(ctx)) {
        (Ok(idx), Ok(tb)) => memory::close_answered(&idx, &tb, &ctx.paths.vault_root()),
        _ => return,
    };
    match closed {
        Ok(0) => {}
        Ok(_) => {
            if let Err(e) = run_kg_sync(ctx, false, false).await {
                tracing::warn!(error = %e, "kg sync after closing answered proposals failed");
            }
        }
        Err(e) => tracing::warn!(error = %e, "closing answered proposals failed"),
    }
}

pub async fn review(ctx: &Ctx, id: &str, verdict: &str) -> AppResult<memory::ReviewResult> {
    let root = ctx.paths.vault_root();
    let rt = ctx.paths.runtime_dir();
    let idx = index(ctx).ok();
    let rc = ReviewCtx {
        app: ctx.app_sqlite()?,
        kg: idx.as_deref(),
        vault_root: &root,
        runtime_dir: &rt,
        verified_by: human(ctx),
        now_iso: tting_task_manager_vault::now_kst(),
        rewriter: None,
    };
    let r = memory::review(&rc, id, verdict).await?;
    if r.file_path.is_some() {
        sync_saved(ctx).await;
    }
    ctx.events.changed("knowledge");
    Ok(r)
}

pub async fn resolve(ctx: &Ctx, id: &str, resolution: &str) -> AppResult<Value> {
    let root = ctx.paths.vault_root();
    let rt = ctx.paths.runtime_dir();
    let idx = index(ctx).ok();
    let rc = ReviewCtx {
        app: ctx.app_sqlite()?,
        kg: idx.as_deref(),
        vault_root: &root,
        runtime_dir: &rt,
        verified_by: human(ctx),
        now_iso: tting_task_manager_vault::now_kst(),
        rewriter: None,
    };
    let r = memory::resolve(&rc, id, resolution).await?;
    if r["file_path"].is_string() {
        sync_saved(ctx).await;
    }
    ctx.events.changed("knowledge");
    Ok(r)
}

pub async fn pending(ctx: &Ctx) -> AppResult<Value> {
    memory::pending(ctx.app_sqlite()?, index(ctx).ok().as_deref()).await
}

/// 충돌이 없는 업무 소식을 저장한다 (1분 루프 몫, Run 을 받아들인 직후에도). 저장한 수.
pub async fn save_ready(ctx: &Ctx, max: i64) -> AppResult<usize> {
    save_ready_with(ctx, &judge(ctx), max).await
}

/// 1분 루프와 Run 을 받아들인 직후의 저장이 같은 후보를 두 번 쓰지 않게, 저장은 한 번에 하나만 돈다.
static SAVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn save_ready_with(ctx: &Ctx, judge: &Judge, max: i64) -> AppResult<usize> {
    let _one_at_a_time = SAVING.lock().await;
    let root = ctx.paths.vault_root();
    let rt = ctx.paths.runtime_dir();
    let idx = index(ctx)?;
    let (system, retell) = (rewrite_system(ctx)?, retell_system(ctx)?);
    let app = ctx.app_sqlite()?;
    crate::work::drop_discarded(app).await?;
    let rc = ReviewCtx {
        app,
        kg: Some(&idx),
        vault_root: &root,
        runtime_dir: &rt,
        verified_by: memory::AUTO_VERIFIED_BY.into(),
        now_iso: tting_task_manager_vault::now_kst(),
        rewriter: Some(memory::Rewriter {
            judge,
            system: &system,
            retell: &retell,
        }),
    };
    // 저장하기 전에 엔티티에 잇는다: 같은 엔티티 · 같은 속성의 앞선 지식과 견주려면 먼저 이어져 있어야 한다
    let linked = match crate::entity_work::settle(ctx, judge, max).await {
        Ok(r) => r.statements,
        Err(e) => {
            tracing::warn!(error = %e, "linking knowledge to entities failed");
            0
        }
    };
    if linked > 0 {
        sync_saved(ctx).await;
    }
    let n = memory::save_ready(&rc, &tbox(ctx)?, max).await?;
    if n + linked > 0 {
        // 지식이 가리키는 Run · 할 일 문서가 같은 적재에 들어가게 먼저 맞춘다
        if let Err(e) = mirror_work(ctx).await {
            tracing::debug!(error = %e, "work mirror skipped");
        }
        sync_saved(ctx).await;
        ctx.events.changed("knowledge");
    }
    Ok(n)
}

/// 이미 있던 지식을 엔티티에 잇는다 (설정을 켰을 때만). 지식 파일을 고치므로 저장과 겹치지 않게 돈다.
pub async fn link_existing(ctx: &Ctx, judge: &Judge, max: usize) -> AppResult<LinkReport> {
    let _one_at_a_time = SAVING.lock().await;
    let rep = crate::entity_work::link_existing(ctx, judge, max).await?;
    if rep.statements > 0 {
        sync_saved(ctx).await;
        ctx.events.changed("knowledge");
    }
    Ok(rep)
}

/// 비슷한 엔티티와, 수집 자료에서 본 같은 사람의 여러 계정을 견줘 같은 것은 합친다 (하루 한 번).
pub async fn merge_entities(ctx: &Ctx, judge: &Judge) -> AppResult<usize> {
    let _one_at_a_time = SAVING.lock().await;
    let n = crate::entity_work::merge_similar(ctx, judge, ENTITY_PAIRS_PER_DAY).await?;
    if let Err(e) = crate::entity_work::merge_people(ctx, judge, ENTITY_PAIRS_PER_DAY).await {
        tracing::warn!(error = %e, "people merge failed");
    }
    if n > 0 {
        sync_saved(ctx).await;
        ctx.events.changed("knowledge");
    }
    Ok(n)
}

pub async fn extract_sent(ctx: &Ctx, judge: &Judge, max: i64) -> AppResult<usize> {
    let tb = tbox(ctx)?;
    let system = extract_system(ctx, &tb)?;
    let x = crate::facts::Extract {
        ctx,
        tbox: &tb,
        judge,
        system: &system,
        now: Utc::now(),
    };
    crate::facts::extract_output_facts(&x, max).await
}

/// 끝난 작업(결과를 낸 Run · 끝낸 할 일)에서 지식 후보를 뽑는다. 뽑은 수.
pub async fn extract_work(ctx: &Ctx, judge: &Judge, max: usize) -> AppResult<usize> {
    let tb = tbox(ctx)?;
    let system = extract_system(ctx, &tb)?;
    let x = crate::facts::Extract {
        ctx,
        tbox: &tb,
        judge,
        system: &system,
        now: Utc::now(),
    };
    let n = crate::work::extract_runs(&x, max).await? + crate::work::extract_tasks(&x, max).await?;
    if n > 0 {
        ctx.events.changed("knowledge");
    }
    Ok(n)
}

pub async fn of_run(ctx: &Ctx, run: &str) -> AppResult<Value> {
    crate::work::of_run(ctx, run).await
}

/// 지식 한 건 · 엔티티 한 건 (그래프 화면의 검사 칸). 「만든 작업」에는 지금 상태를 채운다.
pub async fn node(ctx: &Ctx, key: &str) -> AppResult<Value> {
    let (idx, root) = (index(ctx)?, ctx.paths.vault_root());
    let mut v = queries::node(&idx, &root, key)?;
    let tb = tbox(ctx)?;
    if let Some(n) =
        crate::nodes::get(&idx.graph, key)?.filter(|n| crate::entity_view::is_entity(&tb, n))
    {
        crate::entity_view::fill(&idx, &root, &tb, &n, &mut v)?;
    }
    if let (Ok(app), Some(works)) = (ctx.app_sqlite(), v["works"].as_array_mut()) {
        crate::work::describe(app, works).await?;
    }
    Ok(v)
}

async fn mirror_work(ctx: &Ctx) -> AppResult<()> {
    let cfg = ctx.config();
    let def = cfg
        .default_vault()
        .ok_or_else(|| AppError::invalid("no vault is configured"))?
        .to_string();
    crate::mirror::work(
        ctx.app_sqlite()?,
        &ctx.paths.vault_root(),
        &def,
        cfg.me().map(|p| p.handle.as_str()),
        Utc::now(),
    )
    .await
    .map(drop)
}

#[derive(Debug, Serialize)]
pub struct RebuildReport {
    pub sync: SyncReport,
    pub entity_links: usize,
    pub embed: EmbedReport,
    pub judgments: usize,
}

/// vault 에서 kg 를 처음부터 다시 적재한다. 벡터는 임베딩 캐시에서만(API 0회), 재적재 간선 · 판정은 메타 파일에서.
pub async fn rebuild(ctx: &Ctx) -> AppResult<RebuildReport> {
    let set = index_set_of(ctx)?;
    let idx = set.current()?;
    let tb = tbox(ctx)?;
    let ex = tting_task_manager_vault::export_all(ctx);
    let sync = kg::sync_export(&idx, &tb, &ex, true, Utc::now())?;
    let texts = kg::update_embed_hashes(&idx.graph)?;
    let entity_links = meta::restore_entity_links(&idx, &ctx.paths.runtime_dir())?;
    let embed = embed::sync_embeddings(&set, &idx, None, &texts, false).await?;
    let judgments = match ctx.app_sqlite() {
        Ok(app) => meta::restore_judgments(app, &ctx.paths.runtime_dir()).await?,
        Err(_) => 0,
    };
    ctx.events.changed("knowledge");
    Ok(RebuildReport {
        sync,
        entity_links,
        embed,
        judgments,
    })
}

fn vault_fingerprint(ctx: &Ctx) -> String {
    let cfg = ctx.config();
    let root = ctx.paths.vault_root();
    let mut parts = Vec::new();
    for v in cfg.vaults.keys() {
        let vdir = root.join(v);
        let mut bundles = vault_bundles(&vdir);
        // episodic 생성 문서는 번들 목록에 없어도 kg 로 들어간다
        if !bundles.iter().any(|b| b == "episodic") {
            bundles.push("episodic".into());
        }
        for b in &bundles {
            for rel in bundle_md_files(&vdir, b) {
                if let Some(p) = file_stamp(&vdir.join(&rel)) {
                    parts.push(format!("{v}/{rel}:{p}"));
                }
            }
        }
    }
    parts.sort();
    sha256_hex(parts.join("\n"))
}

fn file_stamp(path: &Path) -> Option<String> {
    let md = std::fs::metadata(path).ok()?;
    let mt = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    Some(format!("{}:{mt}", md.len()))
}

#[derive(Debug, Serialize)]
pub struct VaultLoad {
    pub full: bool,
    pub sync: SyncReport,
}

/// 그래프에 kg 가 없으면 vault 전체를, vault 가 바뀌었으면 바뀐 만큼 적재한다. 그대로면 `None`.
/// 지문은 그 그래프 파일의 `kg_meta` 에 두어, 색인을 바꿔 끼우면 지문도 함께 사라진다.
pub async fn load_vault(ctx: &Ctx) -> AppResult<Option<VaultLoad>> {
    let idx = match index(ctx) {
        Ok(idx) => idx,
        Err(e) => {
            tracing::debug!(error = %e, "vault load waits for index");
            return Ok(None);
        }
    };
    let fp = vault_fingerprint(ctx);
    let empty = kg::last_commit(&idx.graph)?.is_none();
    let stored = kg::get_meta(&idx.graph, VAULT_FINGERPRINT)?;
    if !empty && stored.as_ref().and_then(Value::as_str) == Some(fp.as_str()) {
        return Ok(None);
    }
    let load = if empty {
        let r = rebuild(ctx).await?;
        let e = run_embed(ctx, false).await?;
        tracing::info!(
            nodes = r.sync.nodes,
            concepts = r.sync.concepts,
            edges = r.sync.edges,
            entity_links = r.entity_links,
            cached = e.cached,
            embedded = e.embedded,
            "knowledge graph loaded from vault"
        );
        VaultLoad {
            full: true,
            sync: r.sync,
        }
    } else {
        let sync = run_kg_sync(ctx, true, false).await?;
        if !sync.skipped {
            tracing::info!(
                nodes = sync.nodes,
                edges = sync.edges,
                removed = sync.removed,
                "knowledge graph synced from vault"
            );
        }
        VaultLoad { full: false, sync }
    };
    kg::set_meta(&idx.graph, VAULT_FINGERPRINT, &json!(fp))?;
    Ok(Some(load))
}

pub async fn reaccumulate(ctx: &Ctx) -> AppResult<Value> {
    let set = index_set_of(ctx)?;
    let idx = set.current()?;
    let tb = tbox(ctx)?;
    let rep = meta::reaccumulate(&set, &idx, &tb)?;
    let m = meta::export_meta(ctx.app_sqlite().ok(), &idx, &ctx.paths.runtime_dir()).await?;
    ctx.events.changed("knowledge");
    Ok(json!({"reaccumulate": rep, "meta": m}))
}

/// kg 를 아직 적재하지 않은 그래프로 백업을 덮어쓰지 않는다.
pub(crate) async fn export_meta(ctx: &Ctx) -> AppResult<()> {
    let idx = index(ctx)?;
    if kg::last_commit(&idx.graph)?.is_none() {
        tracing::debug!("meta backup waits for knowledge graph");
        return Ok(());
    }
    meta::export_meta(ctx.app_sqlite().ok(), &idx, &ctx.paths.runtime_dir()).await?;
    Ok(())
}
