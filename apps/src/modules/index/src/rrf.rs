//! 네 채널 순위를 RRF 로 합치고, 버킷마다 쿼터를 먼저 채운 뒤 합쳐 정렬하는 도우미.
//! `score = RRF(keywordRank, semanticRank, graphRank, recencyRank; k=60)`

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const RRF_K: f64 = 60.0;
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
}

impl Ranks {
    pub fn rrf(&self, k: f64) -> f64 {
        [self.keyword, self.semantic, self.graph, self.recency]
            .iter()
            .flatten()
            .map(|r| 1.0 / (k + *r as f64))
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
        assert!((b - (1.0 / 62.0 + 1.0 / 61.0)).abs() < 1e-12);
        assert!(r["a"].rrf(RRF_K) > b);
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
