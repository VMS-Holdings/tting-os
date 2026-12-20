//! 그래프 전체를 메모리에 올려 한 번에 하는 계산: 커뮤니티(레이블 전파) · 허브 · 연결 묶음.

use std::collections::{BTreeMap, BTreeSet};

use petgraph::graphmap::UnGraphMap;
use petgraph::unionfind::UnionFind;
use serde::Serialize;
use tting_task_manager_base::hash::sha256_hex;

use crate::graph::Edge;

const MAX_ITER: usize = 30;

pub struct GraphView {
    keys: Vec<String>,
    index: BTreeMap<String, usize>,
    edges: Vec<Edge>,
    /// 자기 간선 · 노드 밖 간선 · 겹친 간선을 뺀 무방향 그래프.
    g: UnGraphMap<usize, ()>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Community {
    pub id: String,
    pub members: Vec<String>,
    pub hash: String,
}

impl GraphView {
    pub fn new(mut keys: Vec<String>, edges: Vec<Edge>) -> Self {
        keys.sort();
        keys.dedup();
        let index: BTreeMap<String, usize> = keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.clone(), i))
            .collect();
        let mut g = UnGraphMap::new();
        for i in 0..keys.len() {
            g.add_node(i);
        }
        for e in &edges {
            if let (Some(&a), Some(&b)) = (index.get(&e.src), index.get(&e.dst))
                && a != b
            {
                g.add_edge(a, b, ());
            }
        }
        Self {
            keys,
            index,
            edges,
            g,
        }
    }

    fn neighbors(&self, n: usize) -> BTreeSet<usize> {
        self.g.neighbors(n).collect()
    }

    /// 결정적 가중 레이블 전파. 간선 가중치 = 1 + 공통 이웃 수 (다리 간선이 두 무리를 합치지 않게).
    /// 키 순으로 돌고, 무게가 같으면 사전순 앞 레이블, 지금 레이블보다 무거울 때만 바꾼다.
    pub fn labels(&self) -> BTreeMap<String, String> {
        let adj: Vec<BTreeSet<usize>> = (0..self.keys.len()).map(|n| self.neighbors(n)).collect();
        let w = |a: usize, b: usize| 1 + adj[a].intersection(&adj[b]).count();
        let mut label: Vec<usize> = (0..self.keys.len()).collect();
        for _ in 0..MAX_ITER {
            let mut changed = false;
            for n in 0..self.keys.len() {
                if adj[n].is_empty() {
                    continue;
                }
                let mut cnt: BTreeMap<&str, usize> = BTreeMap::new();
                for &m in &adj[n] {
                    *cnt.entry(self.keys[label[m]].as_str()).or_default() += w(n, m);
                }
                let Some((best, bw)) = cnt
                    .iter()
                    .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                    .map(|(l, c)| (*l, *c))
                else {
                    continue;
                };
                let cur = self.keys[label[n]].as_str();
                if best != cur && bw > cnt.get(cur).copied().unwrap_or(0) {
                    label[n] = self.index[best];
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        self.keys
            .iter()
            .zip(label)
            .map(|(k, l)| (k.clone(), self.keys[l].clone()))
            .collect()
    }

    /// `min_size`(최소 2) 이상 커뮤니티, 크기 내림차순. id · hash 는 knowledge 커뮤니티 요약 파일과 같은 규칙.
    pub fn communities(&self, min_size: usize) -> Vec<Community> {
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (n, l) in self.labels() {
            groups.entry(l).or_default().push(n);
        }
        let mut out: Vec<Community> = groups
            .into_values()
            .filter(|m| m.len() >= min_size.max(2))
            .map(|mut m| {
                m.sort();
                Community {
                    id: sha256_hex(&m[0])[..10].to_string(),
                    hash: sha256_hex(m.join("\n"))[..12].to_string(),
                    members: m,
                }
            })
            .collect();
        out.sort_by(|a, b| b.members.len().cmp(&a.members.len()).then(a.id.cmp(&b.id)));
        out
    }

    /// 간선 줄 수(겹친 간선 포함)로 센 차수 상위 `n` 개. 같으면 키 순.
    pub fn hubs(&self, n: usize) -> Vec<(String, usize)> {
        let mut deg: BTreeMap<&str, usize> = BTreeMap::new();
        for e in &self.edges {
            if self.index.contains_key(&e.src) && self.index.contains_key(&e.dst) {
                *deg.entry(e.src.as_str()).or_default() += 1;
                *deg.entry(e.dst.as_str()).or_default() += 1;
            }
        }
        let mut v: Vec<(String, usize)> =
            deg.into_iter().map(|(k, d)| (k.to_string(), d)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }

    /// `rel` 간선으로 이어진 묶음(대칭 · 전이 폐포). 두 개 이상인 것만, 각 묶음과 묶음 목록은 키 순.
    pub fn groups(&self, rel: &str) -> Vec<Vec<String>> {
        let mut uf = UnionFind::<usize>::new(self.keys.len());
        for e in self.edges.iter().filter(|e| e.rel == rel) {
            if let (Some(&a), Some(&b)) = (self.index.get(&e.src), self.index.get(&e.dst)) {
                uf.union(a, b);
            }
        }
        let mut by: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (i, k) in self.keys.iter().enumerate() {
            by.entry(uf.find(i)).or_default().push(k.clone());
        }
        let mut out: Vec<Vec<String>> = by.into_values().filter(|g| g.len() > 1).collect();
        out.sort();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(a: &str, b: &str, rel: &str) -> Edge {
        Edge {
            src: a.into(),
            dst: b.into(),
            kind: "rel".into(),
            rel: rel.into(),
            inferred: false,
        }
    }

    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn two_cliques_with_a_bridge_stay_apart() {
        let mut edges = Vec::new();
        for g in [["a1", "a2", "a3", "a4"], ["b1", "b2", "b3", "b4"]] {
            for i in 0..4 {
                for j in i + 1..4 {
                    edges.push(e(g[i], g[j], "ref"));
                }
            }
        }
        edges.push(e("a4", "b1", "ref"));
        let v = GraphView::new(
            keys(&["a1", "a2", "a3", "a4", "b1", "b2", "b3", "b4", "lonely"]),
            edges,
        );
        let c = v.communities(2);
        assert_eq!(c.len(), 2);
        let mut members: Vec<Vec<String>> = c.iter().map(|c| c.members.clone()).collect();
        members.sort();
        assert_eq!(members[0], keys(&["a1", "a2", "a3", "a4"]));
        assert_eq!(members[1], keys(&["b1", "b2", "b3", "b4"]));
        assert_eq!(c[0].id, sha256_hex(&c[0].members[0])[..10]);
        assert_eq!(
            v.hubs(2),
            vec![("a4".to_string(), 4), ("b1".to_string(), 4)]
        );
    }

    #[test]
    fn same_work_groups_are_transitive() {
        let v = GraphView::new(
            keys(&["a", "b", "c", "d", "x"]),
            vec![
                e("a", "b", "same_work_as"),
                e("c", "b", "same_work_as"),
                e("d", "x", "ref"),
            ],
        );
        assert_eq!(v.groups("same_work_as"), vec![keys(&["a", "b", "c"])]);
    }
}
