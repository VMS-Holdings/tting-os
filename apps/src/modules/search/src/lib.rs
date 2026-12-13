//! 4버킷 하이브리드 RRF.
//!
//! 대화·툴 로그가 확정 지식과 태스크를 밀어내지 않도록 버킷마다 쿼터를 먼저 확보한 뒤 통합 정렬한다.
//! `score = RRF(keyword, semantic, graph, recency; k) × (0.7 + 0.3·truthWeight) × (0.85 + 0.3·qualifierMatch)`

pub mod fetch;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

const RRF_K: f64 = 60.0;
const QUOTA_PER_BUCKET: usize = 8;
const LIMIT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bucket {
    Knowledge,
    Work,
    Episode,
    Chat,
}

impl Bucket {
    pub fn name(self) -> &'static str {
        match self {
            Bucket::Knowledge => "knowledge",
            Bucket::Work => "work",
            Bucket::Episode => "episode",
            Bucket::Chat => "chat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Truth {
    Confirmed,
    Candidate,
    Disputed,
    Deprecated,
}

fn truth_weight(t: Truth) -> f64 {
    match t {
        Truth::Confirmed => 1.0,
        Truth::Candidate => 0.75,
        Truth::Disputed => 0.6,
        Truth::Deprecated => 0.3,
    }
}

/// 채널별 순위 (1부터). 없으면 그 채널에 안 걸린 것.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ranks {
    pub keyword: Option<usize>,
    pub semantic: Option<usize>,
    pub graph: Option<usize>,
    pub recency: Option<usize>,
}

impl Ranks {
    pub fn channels(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.keyword.is_some() {
            v.push("keyword");
        }
        if self.semantic.is_some() {
            v.push("semantic");
        }
        if self.graph.is_some() {
            v.push("graph");
        }
        if self.recency.is_some() {
            v.push("recency");
        }
        v
    }
}

fn rrf(r: &Ranks, k: f64) -> f64 {
    [r.keyword, r.semantic, r.graph, r.recency]
        .iter()
        .flatten()
        .map(|rank| 1.0 / (k + *rank as f64))
        .sum()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    /// 버킷 안에서 유일한 키 (노드 키 · 할 일 id · 메시지 id).
    pub id: String,
    pub bucket: Bucket,
    pub ranks: Ranks,
    pub truth: Truth,
    /// 0..1 — 질의 맥락(scope/env/repo) 과 qualifiers 일치도.
    pub qualifier_match: f64,
    pub title: String,
    pub snippet: String,
    #[serde(default)]
    pub meta: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct Scored {
    #[serde(flatten)]
    pub candidate: Candidate,
    pub score: f64,
    pub channels: Vec<&'static str>,
}

fn score(c: &Candidate, k: f64) -> f64 {
    rrf(&c.ranks, k)
        * (0.7 + 0.3 * truth_weight(c.truth))
        * (0.85 + 0.3 * c.qualifier_match.clamp(0.0, 1.0))
}

#[derive(Debug, Clone, Copy)]
pub struct FuseOpts {
    pub quota_per_bucket: usize,
    pub limit: usize,
    pub k: f64,
}

impl Default for FuseOpts {
    fn default() -> Self {
        Self {
            quota_per_bucket: QUOTA_PER_BUCKET,
            limit: LIMIT,
            k: RRF_K,
        }
    }
}

/// 같은 (bucket, id) 는 채널 순위를 합친다 (각 채널 최소 순위).
fn merge_candidates(cands: Vec<Candidate>) -> Vec<Candidate> {
    let mut map: BTreeMap<(Bucket, String), Candidate> = BTreeMap::new();
    for c in cands {
        match map.get_mut(&(c.bucket, c.id.clone())) {
            None => {
                map.insert((c.bucket, c.id.clone()), c);
            }
            Some(e) => {
                let m = |a: Option<usize>, b: Option<usize>| match (a, b) {
                    (Some(x), Some(y)) => Some(x.min(y)),
                    (x, y) => x.or(y),
                };
                e.ranks.keyword = m(e.ranks.keyword, c.ranks.keyword);
                e.ranks.semantic = m(e.ranks.semantic, c.ranks.semantic);
                e.ranks.graph = m(e.ranks.graph, c.ranks.graph);
                e.ranks.recency = m(e.ranks.recency, c.ranks.recency);
                e.qualifier_match = e.qualifier_match.max(c.qualifier_match);
                if e.snippet.is_empty() {
                    e.snippet = c.snippet;
                }
            }
        }
    }
    map.into_values().collect()
}

/// 버킷 쿼터 확보 → 통합 정렬 → limit.
pub fn fuse(cands: Vec<Candidate>, opts: FuseOpts) -> Vec<Scored> {
    let merged = merge_candidates(cands);
    let mut per: BTreeMap<Bucket, Vec<Scored>> = BTreeMap::new();
    for c in merged {
        let s = score(&c, opts.k);
        let channels = c.ranks.channels();
        per.entry(c.bucket).or_default().push(Scored {
            candidate: c,
            score: s,
            channels,
        });
    }
    let mut pool = Vec::new();
    for (_, mut v) in per {
        v.sort_by(cmp_scored);
        v.truncate(opts.quota_per_bucket);
        pool.extend(v);
    }
    pool.sort_by(cmp_scored);
    pool.truncate(opts.limit);
    pool
}

fn cmp_scored(a: &Scored, b: &Scored) -> std::cmp::Ordering {
    b.score
        .partial_cmp(&a.score)
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| a.candidate.id.cmp(&b.candidate.id))
}

/// 재정렬 결과 적용: 상위 `top_k` 를 `order`(그 안의 인덱스) 순서로 두고, 빠진 것은 원래 순서로 뒤에.
/// 잘못된·중복 인덱스는 무시한다. 결과는 항상 입력의 순열.
pub fn apply_order<T>(items: Vec<T>, order: &[usize], top_k: usize) -> Vec<T> {
    let k = top_k.min(items.len());
    let mut slots: Vec<Option<T>> = items.into_iter().map(Some).collect();
    let mut out = Vec::with_capacity(slots.len());
    for &i in order {
        if i < k
            && let Some(x) = slots[i].take()
        {
            out.push(x);
        }
    }
    out.extend(slots.into_iter().flatten());
    out
}

/// 값 목록을 순위(1부터)로 — 점수 내림차순.
pub fn rank_by<T: Clone>(items: &[(T, f64)]) -> Vec<(T, usize)> {
    let mut v: Vec<(T, f64)> = items.to_vec();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter()
        .enumerate()
        .map(|(i, (t, _))| (t, i + 1))
        .collect()
}

/// 데스크톱 RPC — 검색 RPC(`knowledge.search`)는 임베더를 가진 knowledge 크레이트가 낸다.
pub fn rpc(_ctx: Arc<Ctx>) -> Rpc {
    Rpc::new()
}

/// MCP `search_knowledge` 는 knowledge 크레이트가 등록한다.
pub fn tools(_ctx: Arc<Ctx>, _reg: &mut ToolRegistry) -> AppResult<()> {
    Ok(())
}

pub fn spawn_loops(_ctx: Arc<Ctx>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const MEMORY_BUCKETS: [Bucket; 4] = [
        Bucket::Knowledge,
        Bucket::Work,
        Bucket::Episode,
        Bucket::Chat,
    ];

    fn cand(id: &str, b: Bucket, kw: Option<usize>, t: Truth, q: f64) -> Candidate {
        Candidate {
            id: id.into(),
            bucket: b,
            ranks: Ranks {
                keyword: kw,
                ..Default::default()
            },
            truth: t,
            qualifier_match: q,
            title: id.into(),
            snippet: String::new(),
            meta: Value::Null,
        }
    }

    #[test]
    fn formula() {
        let c = Candidate {
            ranks: Ranks {
                keyword: Some(1),
                semantic: Some(2),
                graph: None,
                recency: Some(3),
            },
            ..cand("a", Bucket::Knowledge, None, Truth::Candidate, 1.0)
        };
        let want = (1.0 / 61.0 + 1.0 / 62.0 + 1.0 / 63.0) * (0.7 + 0.3 * 0.75) * (0.85 + 0.3);
        assert!((score(&c, 60.0) - want).abs() < 1e-12);
    }

    #[test]
    fn chat_flood_does_not_push_out_knowledge() {
        let mut v: Vec<Candidate> = (1..=50)
            .map(|i| {
                cand(
                    &format!("c{i}"),
                    Bucket::Chat,
                    Some(i),
                    Truth::Confirmed,
                    0.0,
                )
            })
            .collect();
        v.push(cand(
            "k1",
            Bucket::Knowledge,
            Some(60),
            Truth::Confirmed,
            0.0,
        ));
        let out = fuse(v, FuseOpts::default());
        assert!(out.iter().any(|s| s.candidate.id == "k1"));
        assert_eq!(
            out.iter()
                .filter(|s| s.candidate.bucket == Bucket::Chat)
                .count(),
            8
        );
    }

    fn arb_cand() -> impl Strategy<Value = Candidate> {
        (
            "[a-e]{1,2}",
            0usize..4,
            proptest::option::of(1usize..50),
            proptest::option::of(1usize..50),
            0usize..4,
            0.0f64..1.0,
        )
            .prop_map(|(id, b, kw, sem, t, q)| Candidate {
                id,
                bucket: MEMORY_BUCKETS[b],
                ranks: Ranks {
                    keyword: kw,
                    semantic: sem,
                    graph: None,
                    recency: None,
                },
                truth: [
                    Truth::Confirmed,
                    Truth::Candidate,
                    Truth::Disputed,
                    Truth::Deprecated,
                ][t],
                qualifier_match: q,
                title: String::new(),
                snippet: String::new(),
                meta: Value::Null,
            })
    }

    proptest! {
        #[test]
        fn better_rank_scores_higher(r1 in 1usize..200, r2 in 1usize..200, t in 0usize..4) {
            let tr = [Truth::Confirmed, Truth::Candidate, Truth::Disputed, Truth::Deprecated][t];
            let a = cand("a", Bucket::Knowledge, Some(r1), tr, 0.5);
            let b = cand("b", Bucket::Knowledge, Some(r2), tr, 0.5);
            if r1 < r2 { prop_assert!(score(&a, RRF_K) > score(&b, RRF_K)); }
        }

        #[test]
        fn truth_and_qualifier_monotone(r in 1usize..100, q1 in 0.0f64..1.0, q2 in 0.0f64..1.0) {
            let order = [Truth::Confirmed, Truth::Candidate, Truth::Disputed, Truth::Deprecated];
            for w in order.windows(2) {
                prop_assert!(score(&cand("a", Bucket::Work, Some(r), w[0], q1), RRF_K) > score(&cand("a", Bucket::Work, Some(r), w[1], q1), RRF_K));
            }
            if q1 > q2 + 1e-9 {
                prop_assert!(score(&cand("a", Bucket::Work, Some(r), Truth::Confirmed, q1), RRF_K) > score(&cand("a", Bucket::Work, Some(r), Truth::Confirmed, q2), RRF_K));
            }
        }

        #[test]
        fn fuse_is_sorted_quota_bound_and_unique(cs in proptest::collection::vec(arb_cand(), 0..80), quota in 1usize..10, limit in 1usize..30) {
            let out = fuse(cs, FuseOpts { quota_per_bucket: quota, limit, k: RRF_K });
            prop_assert!(out.len() <= limit);
            for w in out.windows(2) { prop_assert!(w[0].score >= w[1].score); }
            for b in MEMORY_BUCKETS {
                prop_assert!(out.iter().filter(|s| s.candidate.bucket == b).count() <= quota);
            }
            let mut keys: Vec<(Bucket, String)> = out.iter().map(|s| (s.candidate.bucket, s.candidate.id.clone())).collect();
            let n = keys.len();
            keys.sort(); keys.dedup();
            prop_assert_eq!(keys.len(), n);
        }

        #[test]
        fn apply_order_is_permutation(n in 0usize..30, order in proptest::collection::vec(0usize..40, 0..40), k in 0usize..40) {
            let v: Vec<usize> = (0..n).collect();
            let out = apply_order(v.clone(), &order, k);
            let mut sorted = out.clone();
            sorted.sort();
            prop_assert_eq!(sorted, v);
            // top_k 밖은 자리 그대로
            let kk = k.min(n);
            prop_assert_eq!(&out[kk..], &(kk..n).collect::<Vec<_>>()[..]);
        }

        #[test]
        fn adding_channel_never_lowers_score(r in 1usize..100, extra in 1usize..100) {
            let a = cand("a", Bucket::Episode, Some(r), Truth::Confirmed, 0.0);
            let mut b = a.clone();
            b.ranks.semantic = Some(extra);
            prop_assert!(score(&b, RRF_K) > score(&a, RRF_K));
        }
    }
}
