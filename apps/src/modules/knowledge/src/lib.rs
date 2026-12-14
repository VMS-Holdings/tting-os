//! 온톨로지 TBox·kg sync·추론·임베딩·Neo4j·CQ-1/2/3·후보 기억·충돌.

pub mod cq1;
pub mod dupjudge;
pub mod embed;
pub mod facts;
pub mod kg;
pub mod memory;
pub mod meta;
pub mod neo4j;
pub mod queries;
pub mod run_context;
pub mod search_log;

mod community;
mod feedback;
mod index;
mod loops;
mod mirror;
mod ontology;
mod qualifiers;
mod rerank;
mod rollup;
mod service;
mod settings;
mod tools;

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_search::Bucket;
use tting_os_search::fetch::QualCtx;
use tting_os_server_kit::{NoArgs, Rpc};

use crate::cq1::WorkDraft;

pub use service::*;

const DUP_JUDGE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct SearchArgs {
    q: String,
    limit: Option<usize>,
    semantic: Option<bool>,
}

#[derive(Deserialize)]
struct KeyArgs {
    key: String,
}

#[derive(Deserialize)]
struct ReviewArgs {
    id: String,
    verdict: String,
}

#[derive(Deserialize)]
struct ResolveArgs {
    id: String,
    resolution: String,
}

#[derive(Deserialize)]
struct SetKgArgs {
    backend: String,
    neo4j: Option<crate::neo4j::NeoConn>,
}

async fn search(c: &Ctx, a: SearchArgs) -> AppResult<Value> {
    let out = service::hybrid_search(
        c,
        &service::SearchReq {
            q: a.q,
            limit: a.limit.unwrap_or(20).clamp(1, 100),
            semantic: a.semantic.unwrap_or(true),
            audience: "personal".into(),
            include_app: false,
            ctx: QualCtx::default(),
            surface: "cmdk",
            rerank: None,
        },
    )
    .await?;
    let items: Vec<Value> = out
        .items
        .iter()
        .filter(|s| s.candidate.bucket != Bucket::Chat)
        .map(service::search_item)
        .collect();
    Ok(
        json!({"items": items, "semantic": out.semantic, "backend": out.backend, "rerank": out.rerank}),
    )
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "knowledge.search", |c, a: SearchArgs| async move {
        search(&c, a).await
    });
    r.handle(
        &ctx,
        "knowledge.graph",
        |c, a: queries::GraphArgs| async move { queries::graph(c.kg()?, &a).await },
    );
    r.handle(&ctx, "knowledge.node", |c, a: KeyArgs| async move {
        queries::node(c.kg()?, &c.paths.vault_root(), &a.key).await
    });
    r.handle(&ctx, "knowledge.health", |c, _: NoArgs| async move {
        service::health(&c).await
    });
    r.handle(&ctx, "knowledge.refresh", |c, _: NoArgs| async move {
        service::reaccumulate(&c).await
    });
    // 화면 중복 검사는 사람 축 없이 본다
    r.handle(
        &ctx,
        "knowledge.check_duplicate",
        |c, mut d: WorkDraft| async move {
            d.person = None;
            service::check_duplicate(&c, &d, "personal").await
        },
    );
    r.handle(
        &ctx,
        "knowledge.judge_duplicate",
        |c, mut d: WorkDraft| async move {
            d.person = None;
            service::judge_duplicate(&c, &d, DUP_JUDGE_TIMEOUT).await
        },
    );
    r.handle(&ctx, "knowledge.communities", |c, _: NoArgs| async move {
        service::communities(&c, &service::judge(&c)).await
    });
    r.handle(&ctx, "knowledge.rollup", |c, _: NoArgs| async move {
        service::rollup(&c).await
    });
    r.handle(&ctx, "knowledge.proposals", |c, _: NoArgs| async move {
        Ok(service::proposals(&c))
    });
    r.handle(&ctx, "knowledge.feedback", |c, _: NoArgs| async move {
        service::feedback(&c).await
    });
    r.handle(&ctx, "knowledge.mirror", |c, _: NoArgs| async move {
        service::mirror(&c).await
    });
    r.handle(&ctx, "knowledge.pending", |c, _: NoArgs| async move {
        memory::pending(c.app()?).await
    });
    r.handle(&ctx, "knowledge.review", |c, a: ReviewArgs| async move {
        service::review(&c, &a.id, &a.verdict).await
    });
    r.handle(&ctx, "knowledge.resolve", |c, a: ResolveArgs| async move {
        service::resolve(&c, &a.id, &a.resolution).await
    });

    r.handle(&ctx, "settings.kg", |c, _: NoArgs| async move {
        Ok(service::kg_settings(&c).await)
    });
    r.handle(&ctx, "settings.set_kg", |c, a: SetKgArgs| async move {
        service::set_kg(&c, &a.backend, a.neo4j.as_ref()).await
    });
    r.handle(&ctx, "settings.test_neo4j", |c, _: NoArgs| async move {
        Ok(service::test_neo4j(&c).await)
    });
    r.handle(&ctx, "settings.sync_neo4j", |c, _: NoArgs| async move {
        service::neo4j_sync(&c).await
    });

    r.handle(&ctx, "kg.rebuild", |c, _: NoArgs| async move {
        service::rebuild(&c).await
    });
    r
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::register(ctx, reg)
}

/// 1분: 출력 사실 추출 · 2단 판정 · 후보 GC · 바뀐 vault 의 kg sync+embed. 30분: app 상태 거울,
/// 하루 한 번 롤업 · 커뮤니티 요약, 월요일 진화 제안. 6시간: 메타 백업.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    loops::spawn(ctx)
}
