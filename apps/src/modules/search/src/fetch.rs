//! 버킷 후보 뽑기 — kg (knowledge·work·episode) 와 app (할 일·Run·대화).
//!
//! 채널: keyword(pg_trgm + 부분 일치) · semantic(halfvec 코사인, Hot 계층) · graph(상위 히트 1홉 이웃) · recency.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};

use crate::{Bucket, Candidate, Ranks, Truth, rank_by};

/// 질의 맥락 (qualifierMatch 재료).
#[derive(Debug, Clone, Default)]
pub struct QualCtx {
    pub scope: Option<String>,
    pub env: Option<String>,
    pub repo: Option<String>,
}

/// 맥락 차원 중 qualifiers 와 맞는 비율 (`all`·같은 값이면 일치).
fn qualifier_match(q: &Value, ctx: &QualCtx) -> f64 {
    let dims = [
        ("scope", &ctx.scope),
        ("env", &ctx.env),
        ("repo", &ctx.repo),
    ];
    let asked: Vec<_> = dims.iter().filter(|(_, v)| v.is_some()).collect();
    if asked.is_empty() {
        return 0.0;
    }
    let hit = asked
        .iter()
        .filter(|(k, v)| {
            let want = v.as_deref().unwrap_or_default();
            match q.get(*k).and_then(Value::as_str) {
                Some(have) => have == want || have == "all",
                None => false,
            }
        })
        .count();
    hit as f64 / asked.len() as f64
}

pub fn vec_literal(v: &[f32]) -> String {
    let mut s = String::with_capacity(v.len() * 8);
    s.push('[');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("{x:.6}"));
    }
    s.push(']');
    s
}

pub fn bucket_of_type(t: Option<&str>) -> Bucket {
    match t {
        Some("work_item") | Some("issue") => Bucket::Work,
        Some("episode") => Bucket::Episode,
        _ => Bucket::Knowledge,
    }
}

fn truth_of(status: Option<&str>, rank: Option<&str>) -> Truth {
    if status == Some("deprecated") || rank == Some("deprecated") {
        Truth::Deprecated
    } else if status == Some("draft") {
        Truth::Candidate
    } else {
        Truth::Confirmed
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct NodeHit {
    pub key: String,
    pub urn_id: Option<String>,
    #[sqlx(rename = "type")]
    pub typ: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub rank: String,
    pub qualifiers: Value,
    pub path: Option<String>,
    pub vault: Option<String>,
    pub ts: Option<DateTime<Utc>>,
    pub s: f64,
}

pub struct KgQuery<'a> {
    pub q: &'a str,
    /// (모델 키, 질의 벡터)
    pub qvec: Option<(&'a str, &'a [f32])>,
    /// 허용 vault (None = 전부).
    pub vaults: Option<&'a [String]>,
    pub ctx: QualCtx,
    pub per_channel: i64,
    /// warm 계층 벡터도 본다.
    pub all_tiers: bool,
    /// 벡터 검색 방식 (기본 자동).
    pub vec_mode: VecMode,
}

const NODE_COLS: &str = "n.key, n.urn_id, n.type, n.title, n.description, n.status, n.rank, n.qualifiers, n.path, n.vault, COALESCE(n.phenomenon_at, n.result_at) AS ts";

pub async fn kg_keyword(
    pool: &PgPool,
    q: &str,
    vaults: Option<&[String]>,
    limit: i64,
) -> AppResult<Vec<NodeHit>> {
    let sql = format!(
        "SELECT * FROM (
           SELECT {NODE_COLS},
             GREATEST(similarity(COALESCE(n.title,''), $1), word_similarity($1, COALESCE(n.title,'')),
                      similarity(COALESCE(n.description,''), $1) * 0.8,
                      CASE WHEN strpos(lower(COALESCE(n.title,'') || ' ' || COALESCE(n.description,'') || ' ' || COALESCE(n.fact_key,'')), lower($1)) > 0 THEN 0.6 ELSE 0 END,
                      CASE WHEN n.urn_id = $1 OR n.key = $1 THEN 1.0 ELSE 0 END)::float8 AS s
           FROM nodes n
           WHERE n.kind = 'concept' AND ($2::text[] IS NULL OR n.vault = ANY($2))
         ) x WHERE s > 0.12 ORDER BY s DESC, key LIMIT $3"
    );
    sqlx::query_as::<_, NodeHit>(&sql)
        .bind(q)
        .bind(vaults)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

/// hot 벡터가 이 수를 넘으면 이진 양자화(bit(1024)) 전처리 + halfvec 재채점.
pub const BQ_THRESHOLD: i64 = 10_000;
/// 이진 후보 = limit × 이 배수 (최소 100).
const BQ_OVERSAMPLE: i64 = 10;

/// 벡터 검색 방식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VecMode {
    /// hot 벡터 수로 자동 (기준 `BQ_THRESHOLD`).
    Auto(i64),
    /// halfvec HNSW 정확 거리.
    Exact,
    /// bit(1024) 해밍 HNSW 로 후보 → halfvec 코사인 재채점.
    Binary,
}

impl Default for VecMode {
    fn default() -> Self {
        VecMode::Auto(BQ_THRESHOLD)
    }
}

/// 모델의 hot 벡터 수 (통계 추정이 기준의 절반 아래면 세지 않는다).
pub async fn hot_vectors(pool: &PgPool, model: &str, threshold: i64) -> AppResult<i64> {
    let est: Option<f32> =
        sqlx::query_scalar("SELECT reltuples FROM pg_class WHERE relname = 'kg_embeddings'")
            .fetch_optional(pool)
            .await
            .map_err(db_err)?;
    if let Some(e) = est
        && e >= 0.0
        && (e as i64) < threshold / 2
    {
        return Ok(e as i64);
    }
    sqlx::query_scalar("SELECT count(*) FROM kg_embeddings WHERE model = $1 AND index_tier = 'hot'")
        .bind(model)
        .fetch_one(pool)
        .await
        .map_err(db_err)
}

pub async fn kg_semantic(
    pool: &PgPool,
    model: &str,
    v: &[f32],
    vaults: Option<&[String]>,
    limit: i64,
    all_tiers: bool,
) -> AppResult<Vec<NodeHit>> {
    kg_semantic_mode(pool, model, v, vaults, limit, all_tiers, VecMode::default())
        .await
        .map(|x| x.0)
}

/// 벡터 검색 + 실제로 쓴 방식 (`true` = 이진 전처리).
pub async fn kg_semantic_mode(
    pool: &PgPool,
    model: &str,
    v: &[f32],
    vaults: Option<&[String]>,
    limit: i64,
    all_tiers: bool,
    mode: VecMode,
) -> AppResult<(Vec<NodeHit>, bool)> {
    let binary = match mode {
        VecMode::Exact => false,
        VecMode::Binary => !all_tiers,
        VecMode::Auto(th) => !all_tiers && hot_vectors(pool, model, th).await? > th,
    };
    let lit = vec_literal(v);
    if binary {
        let pre = (limit * BQ_OVERSAMPLE).max(100);
        let sql = format!(
            "SELECT {NODE_COLS}, (1 - (x.vector <=> $1::text::halfvec))::float8 AS s
             FROM (SELECT e.node_key, e.vector FROM kg_embeddings e
                   WHERE e.model = $2 AND e.index_tier = 'hot'
                   ORDER BY binary_quantize(e.vector)::bit(1024) <~> binary_quantize($1::text::halfvec)::bit(1024)
                   LIMIT $5) x
             JOIN nodes n ON n.key = x.node_key
             WHERE n.kind = 'concept' AND ($3::text[] IS NULL OR n.vault = ANY($3))
             ORDER BY x.vector <=> $1::text::halfvec LIMIT $4"
        );
        // HNSW 는 ef_search 개까지만 돌려주므로 후보 수만큼 넓힌다
        let mut tx = pool.begin().await.map_err(db_err)?;
        sqlx::query(&format!("SET LOCAL hnsw.ef_search = {}", pre.min(1000)))
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        let rows = sqlx::query_as::<_, NodeHit>(&sql)
            .bind(&lit)
            .bind(model)
            .bind(vaults)
            .bind(limit)
            .bind(pre)
            .fetch_all(&mut *tx)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        return Ok((rows, true));
    }
    let tier = if all_tiers {
        "e.index_tier IN ('hot','warm')"
    } else {
        "e.index_tier = 'hot'"
    };
    let sql = format!(
        "SELECT {NODE_COLS}, (1 - (e.vector <=> $1::text::halfvec))::float8 AS s
         FROM kg_embeddings e JOIN nodes n ON n.key = e.node_key
         WHERE e.model = $2 AND {tier} AND n.kind = 'concept' AND ($3::text[] IS NULL OR n.vault = ANY($3))
         ORDER BY e.vector <=> $1::text::halfvec LIMIT $4"
    );
    let rows = sqlx::query_as::<_, NodeHit>(&sql)
        .bind(&lit)
        .bind(model)
        .bind(vaults)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
    Ok((rows, false))
}

async fn kg_neighbors(
    pool: &PgPool,
    seeds: &[String],
    vaults: Option<&[String]>,
    limit: i64,
) -> AppResult<Vec<NodeHit>> {
    if seeds.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT {NODE_COLS}, count(*)::float8 AS s
         FROM edges e JOIN nodes n ON n.key = CASE WHEN e.src = ANY($1) THEN e.dst ELSE e.src END
         WHERE (e.src = ANY($1) OR e.dst = ANY($1)) AND e.kind IN ('ref','rel') AND n.kind = 'concept'
           AND NOT (n.key = ANY($1)) AND ($2::text[] IS NULL OR n.vault = ANY($2))
         GROUP BY n.key ORDER BY s DESC, n.key LIMIT $3"
    );
    sqlx::query_as::<_, NodeHit>(&sql)
        .bind(seeds)
        .bind(vaults)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

fn hit_to_candidate(h: &NodeHit, ctx: &QualCtx) -> Candidate {
    Candidate {
        id: h.key.clone(),
        bucket: bucket_of_type(h.typ.as_deref()),
        ranks: Ranks::default(),
        truth: truth_of(h.status.as_deref(), Some(h.rank.as_str())),
        qualifier_match: qualifier_match(&h.qualifiers, ctx),
        title: h.title.clone().unwrap_or_else(|| h.key.clone()),
        snippet: h.description.clone().unwrap_or_default(),
        meta: json!({
            "key": h.key, "urn_id": h.urn_id, "type": h.typ, "status": h.status, "rank": h.rank,
            "qualifiers": h.qualifiers, "path": h.path, "vault": h.vault, "ts": h.ts,
        }),
    }
}

/// 한 채널의 히트를 점수 순위로 바꿔 키별 순위표에 넣는다.
fn add_ranks(
    by_key: &mut BTreeMap<String, (NodeHit, Ranks)>,
    hits: Vec<NodeHit>,
    set: impl Fn(&mut Ranks, usize),
) {
    let scored: Vec<(NodeHit, f64)> = hits
        .into_iter()
        .map(|h| {
            let s = h.s;
            (h, s)
        })
        .collect();
    for (h, n) in rank_by(&scored) {
        set(
            &mut by_key
                .entry(h.key.clone())
                .or_insert((h, Ranks::default()))
                .1,
            n,
        );
    }
}

/// kg 후보 (채널 4개 순위 포함).
pub async fn kg_candidates(pool: &PgPool, q: &KgQuery<'_>) -> AppResult<Vec<Candidate>> {
    let mut by_key: BTreeMap<String, (NodeHit, Ranks)> = BTreeMap::new();
    let kw = kg_keyword(pool, q.q, q.vaults, q.per_channel).await?;
    add_ranks(&mut by_key, kw, |r, n| r.keyword = Some(n));
    if let Some((model, v)) = q.qvec {
        let (sem, _) = kg_semantic_mode(
            pool,
            model,
            v,
            q.vaults,
            q.per_channel,
            q.all_tiers,
            q.vec_mode,
        )
        .await?;
        add_ranks(&mut by_key, sem, |r, n| r.semantic = Some(n));
    }
    // 그래프: 상위 5개 씨앗의 1홉 이웃
    let mut seeds: Vec<(String, usize)> = by_key
        .iter()
        .map(|(k, (_, r))| {
            (
                k.clone(),
                r.keyword
                    .unwrap_or(usize::MAX)
                    .min(r.semantic.unwrap_or(usize::MAX)),
            )
        })
        .collect();
    seeds.sort_by_key(|s| s.1);
    let seeds: Vec<String> = seeds.into_iter().take(5).map(|s| s.0).collect();
    let nb = kg_neighbors(pool, &seeds, q.vaults, q.per_channel).await?;
    add_ranks(&mut by_key, nb, |r, n| r.graph = Some(n));
    // 최신성: 모인 후보 안에서 시간 내림차순
    let rec: Vec<(String, f64)> = by_key
        .iter()
        .filter_map(|(k, (h, _))| h.ts.map(|t| (k.clone(), t.timestamp() as f64)))
        .collect();
    for (k, r) in rank_by(&rec) {
        if let Some(e) = by_key.get_mut(&k) {
            e.1.recency = Some(r);
        }
    }
    Ok(by_key
        .into_values()
        .map(|(h, r)| {
            let mut c = hit_to_candidate(&h, &q.ctx);
            c.ranks = r;
            c
        })
        .collect())
}

#[derive(FromRow)]
struct AppHit {
    id: String,
    title: Option<String>,
    snippet: Option<String>,
    status: Option<String>,
    ts: Option<DateTime<Utc>>,
    s: f64,
}

async fn app_query(pool: &PgPool, sql: &str, q: &str, limit: i64) -> Vec<AppHit> {
    match sqlx::query_as::<_, AppHit>(sql)
        .bind(q)
        .bind(limit)
        .fetch_all(pool)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::debug!(error = %e, "app 검색 건너뜀");
            Vec::new()
        }
    }
}

/// app DB 후보: 할 일(work) · Run(episode) · 대화(chat). 표가 없으면 조용히 건너뛴다.
pub async fn app_candidates(pool: &PgPool, q: &str, per_channel: i64) -> AppResult<Vec<Candidate>> {
    let items = "SELECT * FROM (SELECT id, title, left(COALESCE(body,''), 200) AS snippet, status, COALESCE(updated_at, created_at) AS ts,
            GREATEST(similarity(COALESCE(title,''), $1), word_similarity($1, COALESCE(title,'')),
                     CASE WHEN strpos(lower(COALESCE(title,'') || ' ' || COALESCE(body,'')), lower($1)) > 0 THEN 0.6 ELSE 0 END)::float8 AS s
          FROM items WHERE invalid_at IS NULL) x WHERE s > 0.12 ORDER BY s DESC LIMIT $2";
    let runs = "SELECT * FROM (SELECT id, COALESCE(draft_title, left(note, 80)) AS title, left(COALESCE(summary, note, ''), 200) AS snippet, state AS status, NULL::timestamptz AS ts,
            GREATEST(word_similarity($1, COALESCE(summary,'') || ' ' || COALESCE(note,'')),
                     CASE WHEN strpos(lower(COALESCE(summary,'') || ' ' || COALESCE(note,'')), lower($1)) > 0 THEN 0.6 ELSE 0 END)::float8 AS s
          FROM runs) x WHERE s > 0.2 ORDER BY s DESC LIMIT $2";
    let chats = "SELECT * FROM (SELECT session_id || ':' || seq AS id, NULL::text AS title, left(text, 200) AS snippet, role AS status, at AS ts,
            GREATEST(word_similarity($1, COALESCE(text,'')),
                     CASE WHEN strpos(lower(COALESCE(text,'')), lower($1)) > 0 THEN 0.6 ELSE 0 END)::float8 AS s
          FROM chat_messages WHERE role IN ('user','assistant')) x WHERE s > 0.2 ORDER BY s DESC LIMIT $2";
    let mut out = Vec::new();
    for (sql, bucket) in [
        (items, Bucket::Work),
        (runs, Bucket::Episode),
        (chats, Bucket::Chat),
    ] {
        let hits = app_query(pool, sql, q, per_channel).await;
        let kw = rank_by(&hits.iter().map(|h| (h.id.clone(), h.s)).collect::<Vec<_>>());
        let rec = rank_by(
            &hits
                .iter()
                .filter_map(|h| h.ts.map(|t| (h.id.clone(), t.timestamp() as f64)))
                .collect::<Vec<_>>(),
        );
        let rec: BTreeMap<String, usize> = rec.into_iter().collect();
        let mut seen = HashSet::new();
        for (id, r) in kw {
            if !seen.insert(id.clone()) {
                continue;
            }
            let h = hits.iter().find(|h| h.id == id).unwrap();
            out.push(Candidate {
                id: id.clone(),
                bucket,
                ranks: Ranks {
                    keyword: Some(r),
                    recency: rec.get(&id).copied(),
                    ..Default::default()
                },
                truth: if bucket == Bucket::Chat {
                    Truth::Candidate
                } else {
                    Truth::Confirmed
                },
                qualifier_match: 0.0,
                title: h.title.clone().unwrap_or_else(|| {
                    h.snippet
                        .clone()
                        .unwrap_or_default()
                        .chars()
                        .take(60)
                        .collect()
                }),
                snippet: h.snippet.clone().unwrap_or_default(),
                meta: json!({"status": h.status, "ts": h.ts}),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualifier_matching() {
        let ctx = QualCtx {
            env: Some("prod".into()),
            scope: Some("ai-tting".into()),
            repo: None,
        };
        assert_eq!(
            qualifier_match(&json!({"env": "prod", "scope": "ai-tting"}), &ctx),
            1.0
        );
        assert_eq!(qualifier_match(&json!({"env": "all"}), &ctx), 0.5);
        assert_eq!(qualifier_match(&json!({"env": "alpha"}), &ctx), 0.0);
        assert_eq!(qualifier_match(&json!({}), &QualCtx::default()), 0.0);
        assert_eq!(vec_literal(&[0.5, -1.0]), "[0.500000,-1.000000]");
    }
}
