//! 네 채널 순위를 무게를 달아 RRF 로 합치고, 버킷마다 쿼터를 먼저 채운 뒤 합쳐 정렬하는 도우미.
//! `score = Σ 무게 / (k + 순위)`, k=60, 채널은 keyword · semantic · graph · recency.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const RRF_K: f64 = 60.0;
/// 채널의 무게. 쌓인 지식 709건에 질문 407개(한국어 질문 · 한국어 검색어 · 영어 검색어 · 이슈 번호)를 물어 맞췄다.
/// 네 채널을 같은 무게로 더하면, 뜻 채널이 1등으로 찾은 것이 낱말 몇 개와 최신성 순위를 함께 가진 것에 밀리고
/// (5위 안 정답 0.72~0.88), 이슈 번호로 찾은 것도 밀린다(1위 정답 1.00 → 0.72). 이 무게에서는 0.90~0.97 과 1.00 이다.
pub const W_KEYWORD: f64 = 1.0;
pub const W_SEMANTIC: f64 = 4.0;
pub const W_GRAPH: f64 = 0.25;
pub const W_RECENCY: f64 = 0.1;
/// 낱말 채널이 앞서야 하는 질의([`Ranks::selective`])에서 낱말 순위의 무게.
pub const W_SELECTIVE: f64 = 8.0;
pub const QUOTA_PER_BUCKET: usize = 8;
pub const LIMIT: usize = 20;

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

/// 채널별 순위 (1부터). `None` 은 그 채널에 걸리지 않은 것.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ranks {
    pub keyword: Option<usize>,
    pub semantic: Option<usize>,
    pub graph: Option<usize>,
    pub recency: Option<usize>,
    /// 한두 마디 질의가 한두 건에만 강하게 맞았다 (이슈 번호 · 사람 이름 · 고유한 말). 이때는 낱말 순위가 앞선다.
    #[serde(default)]
    pub selective: bool,
}

impl Ranks {
    pub fn rrf(&self, k: f64) -> f64 {
        let keyword = if self.selective {
            W_SELECTIVE
        } else {
            W_KEYWORD
        };
        [
            (self.keyword, keyword),
            (self.semantic, W_SEMANTIC),
            (self.graph, W_GRAPH),
            (self.recency, W_RECENCY),
        ]
        .iter()
        .filter_map(|(rank, weight)| rank.map(|r| weight / (k + r as f64)))
        .sum()
    }
}

/// 채널마다 순위 순으로 늘어선 id 목록을 id 별 순위로 모은다. 한 목록에 같은 id 가 두 번이면 앞 순위.
pub fn collect(
    keyword: &[String],
    semantic: &[String],
    graph: &[String],
    recency: &[String],
) -> BTreeMap<String, Ranks> {
    let mut out: BTreeMap<String, Ranks> = BTreeMap::new();
    let mut put = |list: &[String], pick: fn(&mut Ranks) -> &mut Option<usize>| {
        for (i, id) in list.iter().enumerate() {
            let slot = pick(out.entry(id.clone()).or_default());
            if slot.is_none() {
                *slot = Some(i + 1);
            }
        }
    };
    put(keyword, |r| &mut r.keyword);
    put(semantic, |r| &mut r.semantic);
    put(graph, |r| &mut r.graph);
    put(recency, |r| &mut r.recency);
    out
}

/// 버킷마다 점수 상위 `quota` 개만 남긴 뒤 합쳐 점수순으로 `limit` 개. 같은 점수는 `tie` 순.
pub fn fill_buckets<T, K: Ord>(
    items: Vec<T>,
    bucket: impl Fn(&T) -> Bucket,
    score: impl Fn(&T) -> f64,
    tie: impl Fn(&T) -> K,
    quota: usize,
    limit: usize,
) -> Vec<T> {
    let cmp = |a: &T, b: &T| {
        score(b)
            .partial_cmp(&score(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| tie(a).cmp(&tie(b)))
    };
    let mut per: BTreeMap<Bucket, Vec<T>> = BTreeMap::new();
    for it in items {
        per.entry(bucket(&it)).or_default().push(it);
    }
    let mut pool = Vec::new();
    for (_, mut v) in per {
        v.sort_by(cmp);
        v.truncate(quota);
        pool.extend(v);
    }
    pool.sort_by(cmp);
    pool.truncate(limit);
    pool
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn rrf_formula_and_collect() {
        let r = collect(&ids(&["a", "b"]), &ids(&["b"]), &[], &ids(&["a", "a"]));
        assert_eq!(
            r["a"],
            Ranks {
                keyword: Some(1),
                recency: Some(1),
                ..Default::default()
            }
        );
        let b = r["b"].rrf(RRF_K);
        assert!((b - (W_KEYWORD / 62.0 + W_SEMANTIC / 61.0)).abs() < 1e-12);
        // 뜻으로 1등인 것이 낱말 1등 + 가장 새로운 것보다 앞선다
        assert!(b > r["a"].rrf(RRF_K));
        // 한두 건에만 맞은 짧은 질의에서는 낱말 1등이 뜻 1등보다 앞선다
        let exact = Ranks {
            keyword: Some(1),
            selective: true,
            ..Default::default()
        };
        let near = Ranks {
            semantic: Some(1),
            ..Default::default()
        };
        assert!(exact.rrf(RRF_K) > near.rrf(RRF_K));
    }

    #[test]
    fn chat_flood_keeps_quota() {
        let mut items: Vec<(Bucket, String, f64)> = (0..30)
            .map(|i| (Bucket::Chat, format!("c{i:02}"), 1.0 - i as f64 * 0.001))
            .collect();
        items.push((Bucket::Knowledge, "k".into(), 0.1));
        let out = fill_buckets(
            items,
            |x| x.0,
            |x| x.2,
            |x| x.1.clone(),
            QUOTA_PER_BUCKET,
            LIMIT,
        );
        assert_eq!(out.iter().filter(|x| x.0 == Bucket::Chat).count(), 8);
        assert_eq!(out.last().map(|x| x.1.as_str()), Some("k"));
    }
}
