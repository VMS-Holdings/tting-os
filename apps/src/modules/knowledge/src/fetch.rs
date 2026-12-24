//! kg 후보 뽑기. 채널: keyword(전문 검색 색인) · semantic(벡터 색인, hot 개념) · graph(상위 후보와 이어진 개념) · recency.

use std::collections::BTreeMap;

use serde_json::json;
use tting_task_manager_base::AppResult;
use tting_task_manager_index::{Filters, Indexes};
use tting_task_manager_search::fetch::{
    QualCtx, SEMANTIC_MIN_SHARE, bucket_of_type, numbered, qualifier_match, selective, strong_hits,
    truth_of,
};
use tting_task_manager_search::{Candidate, Ranks, rank_by};
use tting_task_manager_vault::Export;

use crate::kg::CONCEPT_DOC;
use crate::nodes::{self, KgNode};

/// 그래프 채널 씨앗 수와 따라가는 단계.
const GRAPH_SEEDS: usize = 5;
const GRAPH_DEPTH: usize = 1;
/// 색인에는 다른 vault · 다른 원본이 함께 있어 거른 뒤 모자라지 않게 넉넉히 받는다.
const OVERSAMPLE: usize = 4;

pub struct KgQuery<'a> {
    pub q: &'a str,
    /// (모델 키, 질의 벡터)
    pub qvec: Option<(&'a str, &'a [f32])>,
    /// 허용 vault (None = 전부).
    pub vaults: Option<&'a [String]>,
    pub ctx: QualCtx,
    pub per_channel: usize,
}

fn concepts_in(
    idx: &Indexes,
    keys: &[String],
    vaults: Option<&[String]>,
) -> AppResult<BTreeMap<String, KgNode>> {
    Ok(nodes::get_many(&idx.graph, keys)?
        .into_iter()
        .filter(|n| n.kind == "concept" && n.in_vaults(vaults))
        .map(|n| (n.key.clone(), n))
        .collect())
}

fn in_order(keys: &[String], mut found: BTreeMap<String, KgNode>, limit: usize) -> Vec<KgNode> {
    keys.iter()
        .filter_map(|k| found.remove(k))
        .take(limit)
        .collect()
}

/// 키 · urn_id 가 질의와 같은 개념을 먼저(점수 무한), 그다음 낱말 순위와 BM25 점수.
pub fn kg_keyword_scored(
    idx: &Indexes,
    q: &str,
    vaults: Option<&[String]>,
    limit: usize,
) -> AppResult<Vec<(KgNode, f32)>> {
    let filters = Filters {
        kinds: vec![CONCEPT_DOC.into()],
        ..Default::default()
    };
    let mut scored: Vec<(String, f32)> = nodes::exact(&idx.graph, q.trim())?
        .into_iter()
        .map(|n| (n.key, f32::INFINITY))
        .collect();
    for h in strong_hits(idx.text.search(q, &filters, limit * OVERSAMPLE)?) {
        if !scored.iter().any(|(k, _)| k == &h.id) {
            scored.push((h.id, h.score));
        }
    }
    let keys: Vec<String> = scored.iter().map(|(k, _)| k.clone()).collect();
    let mut found = concepts_in(idx, &keys, vaults)?;
    Ok(scored
        .into_iter()
        .filter_map(|(k, s)| found.remove(&k).map(|n| (n, s)))
        .take(limit)
        .collect())
}

pub fn kg_keyword(
    idx: &Indexes,
    q: &str,
    vaults: Option<&[String]>,
    limit: usize,
) -> AppResult<Vec<KgNode>> {
    Ok(kg_keyword_scored(idx, q, vaults, limit)?
        .into_iter()
        .map(|(n, _)| n)
        .collect())
}

/// 벡터 색인을 만든 임베딩 모델과 질의 모델이 다르면(모델을 바꾸고 다시 만드는 중) 이 채널은 비운다.
pub fn kg_semantic(
    idx: &Indexes,
    model: &str,
    v: &[f32],
    vaults: Option<&[String]>,
    limit: usize,
) -> AppResult<Vec<(KgNode, f32)>> {
    if idx.manifest().build.embedding_model.as_deref() != Some(model) {
        return Ok(Vec::new());
    }
    let near = idx.vectors.nearest(v, limit * OVERSAMPLE)?;
    let top = near.first().map(|(_, s)| *s).unwrap_or_default();
    let keys: Vec<String> = near.iter().map(|(k, _)| k.clone()).collect();
    let mut found = concepts_in(idx, &keys, vaults)?;
    Ok(near
        .into_iter()
        .filter(|(_, s)| *s >= top * SEMANTIC_MIN_SHARE)
        .filter_map(|(k, s)| found.remove(&k).map(|n| (n, s)))
        .take(limit)
        .collect())
}

fn kg_neighbors(
    idx: &Indexes,
    seeds: &[String],
    vaults: Option<&[String]>,
    limit: usize,
) -> AppResult<Vec<KgNode>> {
    if seeds.is_empty() {
        return Ok(Vec::new());
    }
    let keys: Vec<String> = idx
        .graph
        .graph_rank(
            tting_task_manager_index::Layer::Knowledge,
            seeds,
            GRAPH_DEPTH,
        )?
        .into_iter()
        .filter(|k| !seeds.contains(k))
        .collect();
    let found = concepts_in(idx, &keys, vaults)?;
    Ok(in_order(&keys, found, limit))
}

pub(crate) fn node_candidate(n: &KgNode, ctx: &QualCtx, ranks: Ranks) -> Candidate {
    Candidate {
        id: n.key.clone(),
        bucket: bucket_of_type(n.typ.as_deref()),
        ranks,
        truth: truth_of(n.status.as_deref(), Some(n.rank.as_str())),
        qualifier_match: qualifier_match(&n.qualifiers, ctx),
        title: n.title.clone().unwrap_or_else(|| n.key.clone()),
        snippet: n.description.clone().unwrap_or_default(),
        meta: json!({
            "key": n.key, "urn_id": n.urn_id, "type": n.typ, "status": n.status, "rank": n.rank,
            "qualifiers": n.qualifiers, "path": n.path, "vault": n.vault, "ts": n.ts(), "fact_key": n.fact_key,
        }),
    }
}

fn ranks_of(by_key: &mut BTreeMap<String, (KgNode, Ranks)>, n: KgNode) -> &mut Ranks {
    &mut by_key
        .entry(n.key.clone())
        .or_insert((n, Ranks::default()))
        .1
}

/// kg 후보 (채널 4개 순위 포함).
pub fn kg_candidates(idx: &Indexes, q: &KgQuery<'_>) -> AppResult<Vec<Candidate>> {
    let mut by_key: BTreeMap<String, (KgNode, Ranks)> = BTreeMap::new();
    let keyword = kg_keyword(idx, q.q, q.vaults, q.per_channel)?;
    let lead = selective(q.q, keyword.len());
    for (i, n) in keyword.into_iter().enumerate() {
        let ranks = ranks_of(&mut by_key, n);
        ranks.keyword = Some(i + 1);
        ranks.selective = lead;
    }
    if let Some((model, v)) = q.qvec.filter(|_| !(lead && numbered(q.q))) {
        for (i, (n, _)) in kg_semantic(idx, model, v, q.vaults, q.per_channel)?
            .into_iter()
            .enumerate()
        {
            ranks_of(&mut by_key, n).semantic = Some(i + 1);
        }
    }
    let mut seeds: Vec<(String, usize)> = by_key
        .iter()
        .map(|(k, (_, r))| {
            let best = r
                .keyword
                .unwrap_or(usize::MAX)
                .min(r.semantic.unwrap_or(usize::MAX));
            (k.clone(), best)
        })
        .collect();
    seeds.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let seeds: Vec<String> = seeds.into_iter().take(GRAPH_SEEDS).map(|s| s.0).collect();
    for (i, n) in kg_neighbors(idx, &seeds, q.vaults, q.per_channel)?
        .into_iter()
        .enumerate()
    {
        ranks_of(&mut by_key, n).graph = Some(i + 1);
    }
    // 최신성은 질의에 직접 맞은 것(낱말 · 의미) 사이에서만 매긴다. 이웃으로만 온 것이 순위를 업지 않게.
    let rec: Vec<(String, f64)> = by_key
        .iter()
        .filter(|(_, (_, r))| r.keyword.is_some() || r.semantic.is_some())
        .filter_map(|(k, (n, _))| n.ts().map(|t| (k.clone(), t.timestamp_millis() as f64)))
        .collect();
    for (k, r) in rank_by(&rec) {
        if let Some(e) = by_key.get_mut(&k) {
            e.1.recency = Some(r);
        }
    }
    Ok(by_key
        .into_values()
        .map(|(n, r)| node_candidate(&n, &q.ctx, r))
        .collect())
}

/// 색인이 아직 없을 때: vault 원본에서 제목이 질의를 품은 개념을 최근 순으로.
pub fn vault_title_match(
    ex: &Export,
    q: &str,
    vaults: Option<&[String]>,
    ctx: &QualCtx,
    limit: usize,
) -> Vec<Candidate> {
    let needle = q.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<KgNode> = ex
        .nodes
        .iter()
        .filter(|n| n.kind == "concept")
        .filter(|n| {
            n.title
                .as_deref()
                .is_some_and(|t| t.to_lowercase().contains(&needle))
        })
        .map(|n| KgNode {
            key: n.key.clone(),
            kind: n.kind.clone(),
            typ: n.typ.clone(),
            title: n.title.clone(),
            vault: n.vault.clone(),
            urn_id: n.urn_id.clone(),
            description: n.description.clone(),
            status: n.status.clone(),
            rank: n.rank.clone(),
            qualifiers: n.qualifiers.clone(),
            path: n.path.clone(),
            phenomenon_at: n
                .phenomenon_at
                .as_deref()
                .and_then(tting_task_manager_vault::okf::parse_time),
            result_at: n
                .result_at
                .as_deref()
                .and_then(tting_task_manager_vault::okf::parse_time),
            ..Default::default()
        })
        .filter(|n| n.in_vaults(vaults))
        .collect();
    hits.sort_by(|a, b| b.ts().cmp(&a.ts()).then(a.key.cmp(&b.key)));
    hits.into_iter()
        .take(limit)
        .enumerate()
        .map(|(i, n)| {
            let ranks = Ranks {
                keyword: Some(i + 1),
                ..Default::default()
            };
            node_candidate(&n, ctx, ranks)
        })
        .collect()
}
