//! knowledge 통합 시험 준비물: fixture vault + app.sqlite + 파생 색인(가짜 임베더).

#![allow(dead_code)]

use std::sync::Arc;

use tting_task_manager_index::{IndexJob, Indexes, index_set};
use tting_task_manager_knowledge::embed::{Embedder, HashEmbedder};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_testkit::{TestCtx, copy_dir, repo_root};

pub fn model() -> String {
    HashEmbedder::default().model_key()
}

/// 색인을 열어 원본에서 한 번 만든다. kg 는 아직 비어 있다(`run_kg_sync` 가 채운다).
pub async fn fixture(config: &str) -> (TestCtx, Arc<IndexJob>) {
    fixture_with(config, Some((model(), Arc::new(HashEmbedder::default())))).await
}

/// `embed` 는 색인의 (모델 키, 임베더). 실시간 질의 임베딩은 설정의 라우터를 따른다.
pub async fn fixture_with(
    config: &str,
    embed: Option<(String, Arc<dyn tting_task_manager_index::Embed>)>,
) -> (TestCtx, Arc<IndexJob>) {
    let t = TestCtx::sqlite(config).await;
    copy_dir(
        &repo_root().join("src/modules/vault/tests/fixtures/good"),
        &t.paths().vault_root(),
    );
    t.paths().ensure().unwrap();
    let job = tting_task_manager_index::open(&t.ctx, embed).await.unwrap();
    job.rebuild().await.unwrap();
    (t, job)
}

pub fn idx(ctx: &Ctx) -> Arc<Indexes> {
    index_set(ctx).unwrap().current().unwrap()
}

/// graph.sqlite 에 SQL 한 줄 (한 값).
pub fn graph_i64(ctx: &Ctx, sql: &str) -> i64 {
    idx(ctx)
        .graph
        .read(|c| Ok(c.query_row(sql, [], |r| r.get(0)).unwrap()))
        .unwrap()
}

pub async fn app_exec(ctx: &Ctx, sql: &str) {
    let sql = sql.to_string();
    ctx.app_sqlite()
        .unwrap()
        .write(move |tx| {
            tx.execute_batch(&sql).unwrap();
            Ok(())
        })
        .await
        .unwrap();
}

pub async fn app_i64(ctx: &Ctx, sql: &str) -> i64 {
    let sql = sql.to_string();
    ctx.app_sqlite()
        .unwrap()
        .read(move |c| Ok(c.query_row(&sql, [], |r| r.get(0)).unwrap()))
        .await
        .unwrap()
}

pub async fn app_text(ctx: &Ctx, sql: &str) -> Option<String> {
    let sql = sql.to_string();
    ctx.app_sqlite()
        .unwrap()
        .read(move |c| Ok(c.query_row(&sql, [], |r| r.get(0)).unwrap()))
        .await
        .unwrap()
}
