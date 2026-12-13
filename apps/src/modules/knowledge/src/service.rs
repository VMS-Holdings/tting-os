//! kg sync · 임베딩 · 검색 · 기억 수명주기를 `Ctx` 위에서 조립한다. RPC·도구·루프가 함께 쓴다.

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::Utc;
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::EditOp;
use tting_os_secrets::{SecretKey, SecretString};

use crate::neo4j::NeoConn;
use tting_os_runtime::Ctx;
use tting_os_search::fetch::{KgQuery, QualCtx};
use tting_os_search::{FuseOpts, Scored};

use crate::embed::{self, EmbedReport, Embedder};
use crate::kg::{self, SyncReport};
use crate::memory::{self, ModelJudge, RememberArgs, ReviewCtx};
use crate::meta;
use crate::neo4j;
use crate::ontology::TBox;
use crate::queries;

const EXTRACT_SKILL: &str = "knowledge/knowledge-extract";
const CONFLICT_SKILL: &str = "knowledge/knowledge-conflict";
const NOT_CONFIGURED: &str = "kg.neo4j.uri 가 설정되지 않았습니다";

pub fn tbox(ctx: &Ctx) -> AppResult<TBox> {
    TBox::load(&ctx.paths.ontology_file())
}

pub(crate) fn judge(ctx: &Ctx) -> ModelJudge {
    ModelJudge {
        model: ctx.config().models.judge,
        timeout: Duration::from_secs(180),
    }
}

fn skill_system(ctx: &Ctx, id: &str) -> AppResult<String> {
    Ok(ctx.skills.get().require_section(id, "system")?.to_string())
}

pub(crate) fn extract_system(ctx: &Ctx, tb: &TBox) -> AppResult<String> {
    ctx.skills.get().render(
        EXTRACT_SKILL,
        "system",
        &tting_os_skills::slots! {"schema" => tb.schema_prompt()},
    )
}

pub fn conflict_system(ctx: &Ctx) -> AppResult<String> {
    skill_system(ctx, CONFLICT_SKILL)
}

/// Neo4j 비밀번호 키 저장소 항목.
const NEO4J_PASSWORD: &str = "kg/neo4j_password";

async fn neo4j_password(ctx: &Ctx) -> String {
    let Ok(k) = SecretKey::parse(NEO4J_PASSWORD) else {
        return String::new();
    };
    match ctx.secrets.get(&k).await {
        Ok(Some(v)) => v.expose().to_string(),
        _ => String::new(),
    }
}

async fn neo_settings(ctx: &Ctx) -> Option<NeoConn> {
    let n = ctx.config().kg.neo4j?;
    if n.uri.trim().is_empty() {
        return None;
    }
    Some(NeoConn {
        uri: n.uri,
        user: n.user,
        password: neo4j_password(ctx).await,
        database: n.database,
    })
}

/// vault export → TBox 검증 → 추론 → upsert. `embed` 면 증분 임베딩, Neo4j 가 설정돼 있으면 거울.
pub async fn run_kg_sync(ctx: &Ctx, embed_too: bool, force: bool) -> AppResult<SyncReport> {
    let pool = ctx.kg()?;
    let tb = tbox(ctx)?;
    let ex = tting_os_vault::export_all(ctx);
    let mut rep = kg::sync_export(pool, &tb, &ex, force, Utc::now()).await?;
    if embed_too {
        rep.embed = Some(run_embed(ctx, false).await?);
    }
    if !rep.skipped || force {
        rep.neo4j = mirror_neo4j(ctx, force, true).await;
    }
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(rep)
}

/// 증분 임베딩 (임베더가 없으면 스냅샷 복원만 하고 남은 수를 알려 준다).
pub(crate) async fn run_embed(ctx: &Ctx, force: bool) -> AppResult<EmbedReport> {
    let pool = ctx.kg()?;
    let texts = kg::update_embed_hashes(pool).await?;
    let cfg = ctx.config();
    let e = embed::select(&cfg.embeddings, Duration::from_millis(2500)).await;
    embed::sync_embeddings(
        pool,
        &ctx.paths.vectors_dir(),
        e.as_deref().map(|b| b as &dyn Embedder),
        &texts,
        force,
    )
    .await
}

/// Neo4j 거울 (설정이 없으면 None, 실패는 값으로).
pub(crate) async fn mirror_neo4j(ctx: &Ctx, force: bool, embed_too: bool) -> Option<Value> {
    let s = neo_settings(ctx).await?;
    let pool = ctx.kg().ok()?;
    let r = async {
        let g = neo4j::connect(&s).await?;
        neo4j::sync(pool, &g, force, embed_too).await
    }
    .await;
    Some(match r {
        Ok(r) => serde_json::to_value(r).unwrap_or(Value::Null),
        Err(e) => {
            tracing::warn!(error = %e, "Neo4j 거울 실패");
            json!({"ok": false, "error": e.to_string()})
        }
    })
}

pub struct SearchOut {
    pub items: Vec<Scored>,
    pub semantic: bool,
    pub backend: &'static str,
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
}

pub async fn hybrid_search(ctx: &Ctx, r: &SearchReq) -> AppResult<SearchOut> {
    let cfg = ctx.config();
    let ko = crate::settings::opts(&cfg);
    let vaults = queries::allowed_vaults(&cfg, &r.audience);
    let qvec = if r.semantic {
        embed::try_embed_texts(
            &cfg.embeddings,
            std::slice::from_ref(&r.q),
            embed::REALTIME_TIMEOUT,
        )
        .await
    } else {
        None
    };
    let mut backend = "postgres";
    let mut cands = Vec::new();
    // Neo4j 백엔드: 실패하면 Postgres 로 자동 폴백
    if cfg.kg.backend == "neo4j"
        && let Some(s) = neo_settings(ctx).await
    {
        let res = tokio::time::timeout(neo4j::READ_TIMEOUT, async {
            let g = neo4j::connect(&s).await?;
            neo4j::search(
                &g,
                &r.q,
                qvec.as_ref().map(|(_, v)| v[0].as_slice()),
                vaults.as_deref(),
                30,
            )
            .await
        })
        .await;
        match res {
            Ok(Ok(hits)) => {
                backend = "neo4j";
                for (i, h) in hits.iter().enumerate() {
                    let key = h["key"].as_str().unwrap_or_default().to_string();
                    let typ = h["type"].as_str();
                    cands.push(tting_os_search::Candidate {
                            id: key.clone(),
                            bucket: tting_os_search::fetch::bucket_of_type(typ),
                            ranks: tting_os_search::Ranks { keyword: Some(i + 1), ..Default::default() },
                            truth: tting_os_search::Truth::Confirmed,
                            qualifier_match: 0.0,
                            title: h["title"].as_str().unwrap_or(&key).to_string(),
                            snippet: String::new(),
                            meta: json!({"key": key, "urn_id": h["urn_id"], "type": typ, "channels": h["channels"]}),
                        });
                }
            }
            Ok(Err(e)) => tracing::warn!(error = %e, "Neo4j 검색 실패 → Postgres 폴백"),
            Err(_) => tracing::warn!("Neo4j 검색 시간 초과 → Postgres 폴백"),
        }
    }
    if backend == "postgres" {
        let pool = ctx.kg()?;
        let q = KgQuery {
            q: &r.q,
            qvec: qvec.as_ref().map(|(m, v)| (m.as_str(), v[0].as_slice())),
            vaults: vaults.as_deref(),
            ctx: r.ctx.clone(),
            per_channel: 30,
            all_tiers: false,
            vec_mode: tting_os_search::fetch::VecMode::Auto(ko.vector.bq_threshold),
        };
        cands.extend(tting_os_search::fetch::kg_candidates(pool, &q).await?);
    }
    if r.include_app
        && let Ok(app) = ctx.app()
    {
        cands.extend(tting_os_search::fetch::app_candidates(app, &r.q, 30).await?);
    }
    let mut items = tting_os_search::fuse(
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
            s.candidate.snippet = tting_os_vault::fm::split(&t)
                .1
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect();
        }
    }
    // 상위 K 재정렬 (판정 모델 listwise, 엄격한 시간 제한 · 실패 시 그대로)
    let mut rinfo = crate::rerank::RerankInfo::default();
    if r.rerank.unwrap_or(ko.rerank.enabled) && items.len() > 1 {
        match skill_system(ctx, crate::rerank::SKILL) {
            Ok(sys) => {
                let j = ModelJudge {
                    model: ko
                        .rerank
                        .model
                        .clone()
                        .unwrap_or_else(|| cfg.models.judge.clone()),
                    timeout: Duration::from_millis(ko.rerank.timeout_ms),
                };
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
    if let Ok(app) = ctx.app() {
        let top: Vec<Value> = items
            .iter()
            .take(5)
            .map(|s| json!({"id": s.candidate.id, "score": s.score}))
            .collect();
        crate::search_log::log(app, r.surface, &r.q, items.len(), &Value::Array(top)).await;
    }
    Ok(SearchOut {
        items,
        semantic: qvec.is_some(),
        backend,
        rerank: rinfo,
    })
}

pub(crate) fn search_item(s: &Scored) -> Value {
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
    })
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
    if let Ok(app) = ctx.app() {
        cands.extend(crate::cq1::task_candidates(app, d).await);
    }
    if let Ok(kg) = ctx.kg() {
        cands.extend(crate::cq1::kg_candidates(kg, d, vaults.as_deref()).await?);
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
        embed::try_embed_texts(&cfg.embeddings, &texts, embed::REALTIME_TIMEOUT).await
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
    let j = ModelJudge {
        model: ctx.config().models.judge,
        timeout,
    };
    Ok(crate::dupjudge::tournament(&j, &sys, d, base, timeout).await)
}

/// 커뮤니티 요약 → 목차 · kg sync.
pub async fn communities(ctx: &Ctx, judge: &dyn crate::memory::Judge) -> AppResult<Value> {
    let cfg = ctx.config();
    let ko = crate::settings::opts(&cfg);
    let def = cfg
        .default_vault()
        .ok_or_else(|| AppError::invalid("no vault is configured"))?
        .to_string();
    let sys = skill_system(ctx, crate::community::SKILL)?;
    let root = ctx.paths.vault_root();
    let rep = crate::community::run(
        ctx.kg()?,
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
        tting_os_vault::reindex(&root, v, title.as_deref())?;
    }
    let sync = if rep.vaults.is_empty() {
        None
    } else {
        Some(run_kg_sync(ctx, true, false).await?)
    };
    Ok(json!({"communities": rep, "sync": sync}))
}

/// 시간 롤업 (모든 vault) → 바뀌었으면 kg sync.
pub async fn rollup(ctx: &Ctx, llm: Option<bool>) -> AppResult<Value> {
    let cfg = ctx.config();
    let ko = crate::settings::opts(&cfg);
    let root = ctx.paths.vault_root();
    let sys = if llm.unwrap_or(ko.rollup.llm) {
        skill_system(ctx, crate::rollup::SKILL).ok()
    } else {
        None
    };
    let j = ModelJudge {
        model: cfg.models.batch.clone(),
        timeout: Duration::from_secs(120),
    };
    let mut out = serde_json::Map::new();
    let mut changed = false;
    for v in cfg.vaults.keys() {
        let r = crate::rollup::run_vault(
            &root,
            v,
            sys.as_deref().map(|s| (&j as &dyn crate::memory::Judge, s)),
            Utc::now(),
        )
        .await?;
        changed |= r.written > 0 || r.marked > 0;
        out.insert(v.clone(), serde_json::to_value(r)?);
    }
    let sync = if changed && ctx.kg().is_ok() {
        Some(run_kg_sync(ctx, true, false).await?)
    } else {
        None
    };
    Ok(json!({"vaults": out, "sync": sync}))
}

/// 주간 진화 제안 쓰기 (자동 적용 없음).
pub async fn feedback(ctx: &Ctx) -> AppResult<crate::feedback::FeedbackReport> {
    let tb = tbox(ctx)?;
    let mut rep = crate::feedback::collect(ctx.app().ok(), ctx.kg().ok(), &tb, Utc::now()).await?;
    let date = tting_os_vault::today().to_string();
    crate::feedback::write(
        &crate::feedback::proposals_dir(&ctx.paths.home),
        &date,
        &mut rep,
    )?;
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(rep)
}

pub(crate) fn proposals(ctx: &Ctx) -> Value {
    crate::feedback::list(
        &crate::feedback::proposals_dir(&ctx.paths.home),
        tting_os_vault::today(),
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
        ctx.app()?,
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
    let kgp = ctx.kg()?;
    let mut sem = Vec::new();
    if let Some(q) = a.query.as_deref().filter(|q| !q.is_empty())
        && let Some((m, v)) =
            embed::try_embed_texts(&cfg.embeddings, &[q.to_string()], embed::REALTIME_TIMEOUT).await
    {
        let vaults = queries::allowed_vaults(&cfg, a.audience.as_deref().unwrap_or("team"));
        sem = tting_os_search::fetch::kg_semantic(kgp, &m, &v[0], vaults.as_deref(), 10, false)
            .await?
            .into_iter()
            .filter(|h| h.s >= 0.5)
            .map(|h| h.key)
            .collect();
    }
    queries::team_memory(kgp, ctx.app().ok(), &cfg, &tb, a, &sem, Utc::now()).await
}

pub async fn trace(ctx: &Ctx, a: &queries::TraceArgs, audience: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let kgp = ctx.kg()?;
    let vaults = queries::allowed_vaults(&cfg, audience);
    let seeds = match (&a.node_key, &a.query) {
        (Some(k), _) => vec![k.clone()],
        (None, Some(q)) => queries::seed_nodes(kgp, q, vaults.as_deref()).await?,
        _ => return Err(AppError::invalid("`query` or `node_key` is required")),
    };
    queries::trace_history(kgp, a, &seeds, vaults.as_deref()).await
}

pub async fn health(ctx: &Ctx) -> AppResult<Value> {
    let mut v = queries::memory_health(ctx.kg()?, ctx.app().ok(), Utc::now()).await?;
    v["evolution"] = proposals(ctx);
    Ok(v)
}

pub async fn remember(ctx: &Ctx, a: &RememberArgs) -> AppResult<memory::RememberResult> {
    let r = memory::remember(
        ctx.app()?,
        ctx.kg().ok(),
        &ctx.config(),
        &tbox(ctx)?,
        a,
        Utc::now(),
    )
    .await?;
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(r)
}

pub async fn review(ctx: &Ctx, id: &str, verdict: &str) -> AppResult<memory::ReviewResult> {
    let root = ctx.paths.vault_root();
    let rt = ctx.paths.runtime_dir();
    let rc = ReviewCtx {
        app: ctx.app()?,
        kg: ctx.kg().ok(),
        vault_root: &root,
        runtime_dir: &rt,
        verified_by: format!(
            "human:{}",
            ctx.config().me().map_or("me", |p| p.handle.as_str())
        ),
        now_iso: tting_os_vault::now_kst(),
    };
    let r = memory::review(&rc, id, verdict).await?;
    if r.file_path.is_some() {
        // 바로 검색되게 (임베딩은 1분 루프가)
        if let Err(e) = run_kg_sync(ctx, false, false).await {
            tracing::warn!(error = %e, "확정 후 kg sync 실패");
        }
    }
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(r)
}

pub async fn resolve(ctx: &Ctx, id: &str, resolution: &str) -> AppResult<Value> {
    let r = memory::resolve(
        ctx.app()?,
        ctx.kg().ok(),
        &ctx.paths.vault_root(),
        &ctx.paths.runtime_dir(),
        id,
        resolution,
    )
    .await?;
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(r)
}

pub async fn rebuild(ctx: &Ctx) -> AppResult<Value> {
    let pool = ctx.kg()?;
    let tb = tbox(ctx)?;
    let ex = tting_os_vault::export_all(ctx);
    let sync = kg::sync_export(pool, &tb, &ex, true, Utc::now()).await?;
    let texts = kg::update_embed_hashes(pool).await?;
    let links = meta::restore_entity_links(pool, &ctx.paths.runtime_dir()).await?;
    // 임베딩 API 는 부르지 않고 스냅샷만 복원한다
    let emb = embed::sync_embeddings(pool, &ctx.paths.vectors_dir(), None, &texts, false).await?;
    let judgments = match ctx.app() {
        Ok(app) => meta::restore_judgments(app, &ctx.paths.runtime_dir()).await?,
        Err(_) => 0,
    };
    let neo = mirror_neo4j(ctx, true, true).await;
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(
        json!({"sync": sync, "entity_links": links, "embed": emb, "judgments": judgments, "neo4j": neo}),
    )
}

pub async fn reaccumulate(ctx: &Ctx, promote_runs: bool) -> AppResult<Value> {
    let tb = tbox(ctx)?;
    let mut promoted = 0;
    if promote_runs && let Ok(app) = ctx.app() {
        let sys = extract_system(ctx, &tb)?;
        promoted = crate::facts::promote_runs(
            app,
            ctx.kg().ok(),
            &ctx.config(),
            &tb,
            &judge(ctx),
            &sys,
            Utc::now(),
        )
        .await?;
    }
    let mut rep = meta::reaccumulate(ctx.kg()?, &tb).await?;
    rep.promoted_runs = promoted;
    let m = meta::export_meta(ctx.app().ok(), ctx.kg()?, &ctx.paths.runtime_dir()).await?;
    let neo = mirror_neo4j(ctx, false, true).await;
    ctx.events.emit("changed", json!({"scope": "knowledge"}));
    Ok(json!({"reaccumulate": rep, "meta": m, "neo4j": neo}))
}

pub(crate) async fn export_meta(ctx: &Ctx) -> AppResult<Value> {
    let mut m = meta::export_meta(ctx.app().ok(), ctx.kg()?, &ctx.paths.runtime_dir()).await?;
    // 스냅샷이 없는 모델은 DB 에서 덤프
    if embed::snapshot_files(&ctx.paths.vectors_dir()).is_empty() {
        m.vectors = embed::dump_snapshot(ctx.kg()?, &ctx.paths.vectors_dir()).await?;
    }
    Ok(serde_json::to_value(m)?)
}

pub(crate) async fn lineage(ctx: &Ctx, q: &str, hops: i64) -> AppResult<Value> {
    if ctx.config().kg.backend == "neo4j"
        && let Some(s) = neo_settings(ctx).await
    {
        let r = tokio::time::timeout(neo4j::READ_TIMEOUT, async {
            let g = neo4j::connect(&s).await?;
            neo4j::lineage(&g, q, hops).await
        })
        .await;
        match r {
            Ok(Ok(v)) => return Ok(v),
            Ok(Err(e)) => tracing::warn!(error = %e, "Neo4j 계보 실패 → Postgres 폴백"),
            Err(_) => tracing::warn!("Neo4j 계보 시간 초과 → Postgres 폴백"),
        }
    }
    let mut v = trace(
        ctx,
        &queries::TraceArgs {
            query: Some(q.into()),
            hops: Some(hops),
            ..Default::default()
        },
        "personal",
    )
    .await?;
    v["backend"] = json!("postgres");
    Ok(v)
}

/// 화면에 내보내는 kg 백엔드 설정 (비밀번호는 있는지만).
pub(crate) async fn kg_settings(ctx: &Ctx) -> Value {
    let c = ctx.config();
    let password_set = !neo4j_password(ctx).await.is_empty();
    let n = c.kg.neo4j.as_ref();
    json!({
        "backend": c.kg.backend,
        "neo4j": n.map(|n| json!({"uri": n.uri, "user": n.user, "database": n.database, "password_set": password_set})),
    })
}

/// kg 백엔드 설정을 config 파일에 쓴다. 빈 비밀번호는 기존 값을 지우지 않는다.
pub(crate) async fn set_kg(ctx: &Ctx, backend: &str, neo: Option<&NeoConn>) -> AppResult<Value> {
    if !["postgres", "neo4j"].contains(&backend) {
        return Err(AppError::invalid("backend must be postgres | neo4j"));
    }
    let mut ops = vec![EditOp::set(&["kg", "backend"], backend.to_string())];
    if let Some(n) = neo {
        ops.push(EditOp::set(&["kg", "neo4j", "uri"], n.uri.clone()));
        let user = if n.user.is_empty() { "neo4j" } else { &n.user };
        ops.push(EditOp::set(&["kg", "neo4j", "user"], user.to_string()));
        if !n.password.is_empty() {
            let k = SecretKey::parse(NEO4J_PASSWORD)?;
            ctx.secrets
                .set(&k, SecretString::new(n.password.clone()))
                .await?;
        }
        if let Some(d) = &n.database {
            ops.push(EditOp::set(&["kg", "neo4j", "database"], d.clone()));
        }
    }
    if backend == "neo4j" && neo4j::configured(neo).is_none() && neo_settings(ctx).await.is_none() {
        return Err(AppError::invalid("the neo4j backend needs a uri"));
    }
    tting_os_config::edit_config_file(&ctx.paths, None, &ops)?;
    ctx.reload_config()?;
    Ok(kg_settings(ctx).await)
}

pub(crate) async fn test_neo4j(ctx: &Ctx) -> Value {
    match neo_settings(ctx).await {
        Some(s) => neo4j::test(&s).await,
        None => json!({"ok": false, "detail": NOT_CONFIGURED}),
    }
}

pub(crate) async fn neo4j_status(ctx: &Ctx) -> Value {
    let Some(s) = neo_settings(ctx).await else {
        return json!({"configured": false, "reachable": false});
    };
    let r = async {
        let g = neo4j::connect(&s).await?;
        neo4j::status(&g).await
    }
    .await;
    match r {
        Ok(mut v) => {
            v["configured"] = json!(true);
            v["backend"] = json!(ctx.config().kg.backend);
            v
        }
        Err(e) => json!({"configured": true, "reachable": false, "error": e.to_string()}),
    }
}

pub(crate) async fn neo4j_sync(
    ctx: &Ctx,
    force: bool,
    embed_too: bool,
) -> AppResult<neo4j::NeoSyncReport> {
    let s = neo_settings(ctx)
        .await
        .ok_or_else(|| AppError::invalid(NOT_CONFIGURED))?;
    let g = neo4j::connect(&s).await?;
    neo4j::sync(ctx.kg()?, &g, force, embed_too).await
}
