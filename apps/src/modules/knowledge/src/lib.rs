//! 온톨로지 TBox·kg sync·추론·임베딩·CQ-1/2/3·후보 기억·충돌. kg 는 파생 색인(`index/graph.sqlite`)에 둔다.

pub mod cq1;
pub mod dupjudge;
pub mod embed;
pub mod entities;
pub mod entity_link;
pub mod entity_work;
pub mod facts;
pub mod fetch;
pub mod kg;
pub mod memory;
pub mod meta;
pub mod nodes;
pub mod queries;
pub mod run_context;
pub mod search_log;

mod community;
mod entity_keys;
mod entity_view;
mod feedback;
mod index;
mod loops;
mod mirror;
mod ontology;
mod qualifiers;
mod rerank;
mod rewrite;
mod rollup;
mod schema;
mod service;
mod tools;
mod topics;
pub mod transfer;
mod work;

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::AppResult;
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_search::Bucket;
use tting_task_manager_search::fetch::QualCtx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

use crate::cq1::WorkDraft;

pub use queries::Statement;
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
struct RunArgs {
    run: String,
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
            quiet: false,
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
        json!({"items": items, "semantic": out.semantic, "preparing": out.preparing, "rerank": out.rerank}),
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
        |c, a: queries::GraphArgs| async move { queries::graph(service::index(&c)?.as_ref(), &a) },
    );
    r.handle(&ctx, "knowledge.node", |c, a: KeyArgs| async move {
        service::node(&c, &a.key).await
    });
    r.handle(&ctx, "knowledge.of_run", |c, a: RunArgs| async move {
        service::of_run(&c, &a.run).await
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
        service::pending(&c).await
    });
    r.handle(&ctx, "knowledge.review", |c, a: ReviewArgs| async move {
        service::review(&c, &a.id, &a.verdict).await
    });
    r.handle(&ctx, "knowledge.resolve", |c, a: ResolveArgs| async move {
        service::resolve(&c, &a.id, &a.resolution).await
    });

    r.handle(&ctx, "kg.rebuild", |c, _: NoArgs| async move {
        service::rebuild(&c).await
    });
    r
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    tools::register(ctx, reg)
}

/// 15초: 빈 그래프면 vault 전체, 바뀐 vault 면 바뀐 만큼 kg 적재+embed. 1분: 보낸 글 · 끝난 작업에서 사실 추출 · 업무 소식 가르기 · 2단 판정 · 자동 저장 · 후보 GC.
/// 30분: app 상태 거울, 하루 한 번 롤업 · 커뮤니티 요약 · 관계 다시 쌓기, 월요일 진화 제안. 6시간: 메타 백업.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    loops::spawn(ctx)
}
