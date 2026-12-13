//! 벤치마크: 합성 노드 20,000개 — halfvec HNSW 정확 검색 vs bit(1024) 이진 전처리 + halfvec 재채점.
//! `TTING_OS_TEST_PG_URL` 일 때만 돈다. 지연 · recall@10 을 출력한다 (`-- --nocapture`).

use std::time::{Duration, Instant};

use tting_os_db::Db;
use tting_os_db::sqlx::{self, PgPool};
use tting_os_search::fetch::{VecMode, hot_vectors, kg_semantic_mode};

const N: i64 = 20_000;
const CENTERS: i64 = 200;
const QUERIES: usize = 30;
const K: i64 = 10;

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::query(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

fn pct(v: &mut [Duration], p: f64) -> f64 {
    v.sort();
    let i = ((v.len() as f64 - 1.0) * p).round() as usize;
    v[i].as_secs_f64() * 1000.0
}

#[tokio::test]
async fn bq_prefilter_20k_latency_and_recall() {
    let Some(pool) = tting_os_db::testing_db(Db::Kg).await else {
        return;
    };
    let t = Instant::now();
    // 대량 적재는 색인 없이 → 적재 뒤 만든다
    exec(&pool, "DROP INDEX IF EXISTS kg_embeddings_hot_hnsw").await;
    exec(&pool, "DROP INDEX IF EXISTS kg_embeddings_hot_bq").await;
    exec(&pool, &format!(
        "CREATE TABLE bench_centers AS SELECT c, (SELECT array_agg((random()*2-1)::real ORDER BY d) FROM generate_series(1,1024) d WHERE c >= 0) AS v
         FROM generate_series(0,{}) c", CENTERS - 1)).await;
    exec(&pool, &format!(
        "INSERT INTO nodes (key, kind, type, title, index_tier, vault)
         SELECT 'bench/' || i, 'concept', 'fact', 'n' || i, 'hot', 'work' FROM generate_series(1,{N}) i")).await;
    exec(&pool, &format!(
        "INSERT INTO kg_embeddings (node_key, model, embed_text_hash, index_tier, vector)
         SELECT 'bench/' || i, 'bench', 'h', 'hot',
                (SELECT array_agg((c.v[d] + (random()*2-1)*0.7)::real ORDER BY d) FROM generate_series(1,1024) d)::vector::halfvec
         FROM generate_series(1,{N}) i JOIN bench_centers c ON c.c = i % {CENTERS}")).await;
    let load = t.elapsed();
    let t = Instant::now();
    exec(&pool, "SET maintenance_work_mem = '256MB'").await;
    exec(&pool, "SET max_parallel_maintenance_workers = 0").await;
    exec(&pool, "CREATE INDEX kg_embeddings_hot_hnsw ON kg_embeddings USING hnsw (vector halfvec_cosine_ops) WHERE index_tier = 'hot'").await;
    let build_exact = t.elapsed();
    let t = Instant::now();
    exec(&pool, "CREATE INDEX kg_embeddings_hot_bq ON kg_embeddings USING hnsw ((binary_quantize(vector)::bit(1024)) bit_hamming_ops) WHERE index_tier = 'hot'").await;
    let build_bq = t.elapsed();
    exec(&pool, "ANALYZE kg_embeddings").await;
    exec(&pool, "ANALYZE nodes").await;

    // 자동 판정: hot 벡터가 기준(10,000)을 넘으면 이진 전처리
    assert_eq!(hot_vectors(&pool, "bench", 10_000).await.unwrap(), N);
    // 질의 = 기존 벡터 + 잡음
    let queries: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT (SELECT array_agg((e.vector::vector::real[])[d] + (random()*2-1)*0.3 ORDER BY d) FROM generate_series(1,1024) d)::vector::text
         FROM kg_embeddings e WHERE e.model = 'bench' ORDER BY e.node_key LIMIT {QUERIES}"
    ))
    .fetch_all(&pool)
    .await
    .unwrap();
    let parse = |s: &str| -> Vec<f32> {
        s.trim_matches(['[', ']'])
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect()
    };
    let (mut lat_exact, mut lat_bq) = (Vec::new(), Vec::new());
    let mut recall = 0.0;
    let mut auto_binary = 0;
    for q in &queries {
        let v = parse(q);
        assert_eq!(v.len(), 1024);
        // 데우기 한 번 씩
        let t = Instant::now();
        let (ex, used) = kg_semantic_mode(&pool, "bench", &v, None, K, false, VecMode::Exact)
            .await
            .unwrap();
        lat_exact.push(t.elapsed());
        assert!(!used);
        let t = Instant::now();
        let (bq, used) = kg_semantic_mode(&pool, "bench", &v, None, K, false, VecMode::Binary)
            .await
            .unwrap();
        lat_bq.push(t.elapsed());
        assert!(used);
        let (_, used) = kg_semantic_mode(&pool, "bench", &v, None, K, false, VecMode::Auto(10_000))
            .await
            .unwrap();
        auto_binary += used as usize;
        let exs: std::collections::HashSet<&str> = ex.iter().map(|h| h.key.as_str()).collect();
        recall += bq.iter().filter(|h| exs.contains(h.key.as_str())).count() as f64
            / ex.len().max(1) as f64;
        // 재채점 결과는 코사인 내림차순
        for w in bq.windows(2) {
            assert!(w[0].s >= w[1].s - 1e-9);
        }
    }
    recall /= queries.len() as f64;
    let (e50, e95) = (pct(&mut lat_exact, 0.5), pct(&mut lat_exact, 0.95));
    let (b50, b95) = (pct(&mut lat_bq, 0.5), pct(&mut lat_bq, 0.95));
    let (rel_size,): (i64,) = sqlx::query_as("SELECT pg_relation_size('kg_embeddings_hot_hnsw')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (bq_size,): (i64,) = sqlx::query_as("SELECT pg_relation_size('kg_embeddings_hot_bq')")
        .fetch_one(&pool)
        .await
        .unwrap();
    eprintln!(
        "[bench] nodes={N} load={:.1}s build: halfvec_hnsw={:.1}s ({:.1}MB) bq_hnsw={:.1}s ({:.1}MB)\n[bench] top{K} latency ms — exact halfvec p50={e50:.2} p95={e95:.2} | bq+rescore p50={b50:.2} p95={b95:.2} | recall@{K}(bq vs exact)={recall:.3} | auto→binary {auto_binary}/{}",
        load.as_secs_f64(),
        build_exact.as_secs_f64(),
        rel_size as f64 / 1e6,
        build_bq.as_secs_f64(),
        bq_size as f64 / 1e6,
        queries.len()
    );
    assert_eq!(
        auto_binary,
        queries.len(),
        "기준을 넘으면 자동으로 이진 전처리"
    );
    assert!(recall >= 0.8, "recall@{K} {recall}");
    assert!(b95 < 500.0 && e95 < 500.0);
}
