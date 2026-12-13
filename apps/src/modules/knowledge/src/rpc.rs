//! `/agent/call` RPC — `knowledge.*` · `kg.*` · `settings.kg` 계열.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_runtime::Ctx;
use tting_os_search::Bucket;
use tting_os_search::fetch::QualCtx;
use tting_os_server_kit::{NoArgs, Rpc};

use crate::cq1::WorkDraft;
use crate::{memory, queries, service};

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
struct RollupArgs {
    llm: Option<bool>,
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
struct SyncArgs {
    embed: Option<bool>,
    force: Option<bool>,
}

#[derive(Deserialize)]
struct ForceArgs {
    force: Option<bool>,
}

#[derive(Deserialize)]
struct ReaccumulateArgs {
    promote_runs: Option<bool>,
}

#[derive(Deserialize)]
struct NeoSyncArgs {
    force: Option<bool>,
    no_embed: Option<bool>,
}

#[derive(Deserialize)]
struct LineageArgs {
    query: String,
    hops: Option<i64>,
}

#[derive(Deserialize)]
struct SetKgArgs {
    backend: String,
    neo4j: Option<crate::neo4j::NeoConn>,
}

/// 화면 중복 검사는 사람 축 없이 본다.
fn work_draft(mut d: WorkDraft) -> WorkDraft {
    d.person = None;
    d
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

pub fn build(ctx: Arc<Ctx>) -> Rpc {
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
        service::reaccumulate(&c, false).await
    });
    r.handle(&ctx, "knowledge.check_duplicate", |c, d: WorkDraft| async move {
        service::check_duplicate(&c, &work_draft(d), "personal").await
    });
    r.handle(
        &ctx,
        "knowledge.judge_duplicate",
        |c, d: WorkDraft| async move {
            service::judge_duplicate(&c, &work_draft(d), DUP_JUDGE_TIMEOUT).await
        },
    );
    r.handle(&ctx, "knowledge.communities", |c, _: NoArgs| async move {
        service::communities(&c, &service::judge(&c)).await
    });
    r.handle(&ctx, "knowledge.rollup", |c, a: RollupArgs| async move {
        service::rollup(&c, a.llm).await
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
        service::neo4j_sync(&c, true, true).await
    });

    r.handle(&ctx, "kg.sync", |c, a: SyncArgs| async move {
        service::run_kg_sync(&c, a.embed.unwrap_or(false), a.force.unwrap_or(false)).await
    });
    r.handle(&ctx, "kg.embed", |c, a: ForceArgs| async move {
        service::run_embed(&c, a.force.unwrap_or(false)).await
    });
    r.handle(&ctx, "kg.export_meta", |c, _: NoArgs| async move {
        service::export_meta(&c).await
    });
    r.handle(&ctx, "kg.rebuild", |c, _: NoArgs| async move {
        service::rebuild(&c).await
    });
    r.handle(
        &ctx,
        "kg.reaccumulate",
        |c, a: ReaccumulateArgs| async move {
            service::reaccumulate(&c, a.promote_runs.unwrap_or(false)).await
        },
    );
    r.handle(&ctx, "kg.health", |c, _: NoArgs| async move {
        service::health(&c).await
    });
    r.handle(&ctx, "kg.neo4j_sync", |c, a: NeoSyncArgs| async move {
        service::neo4j_sync(&c, a.force.unwrap_or(false), !a.no_embed.unwrap_or(false)).await
    });
    r.handle(&ctx, "kg.neo4j_status", |c, _: NoArgs| async move {
        Ok(service::neo4j_status(&c).await)
    });
    r.handle(&ctx, "kg.lineage", |c, a: LineageArgs| async move {
        service::lineage(&c, &a.query, a.hops.unwrap_or(3)).await
    });
    r
}
