//! usearch HNSW(f16 · 코사인) 의미 채널: 합성 벡터 5,000개에서 정확 최근접(전부 훑기) 대비 recall@10 과 지연.

use std::time::Instant;

use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_index::{EMBED_DIM, VectorIndex};

const N: usize = 5_000;
const CENTERS: usize = 100;
const QUERIES: usize = 30;
const K: usize = 10;

fn noise(seed: &str) -> Vec<f32> {
    let mut x = u64::from_str_radix(&sha256_hex(seed)[..16], 16).unwrap() | 1;
    (0..EMBED_DIM)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        })
        .collect()
}

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= n);
    v
}

fn cos(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[test]
fn hnsw_recall_against_exact() {
    let dir = tempfile::tempdir().unwrap();
    let idx = VectorIndex::open(&dir.path().join("vectors.usearch")).unwrap();
    let centers: Vec<Vec<f32>> = (0..CENTERS).map(|c| noise(&format!("c{c}"))).collect();
    let mut all = Vec::with_capacity(N);
    for i in 0..N {
        let jitter = noise(&format!("n{i}"));
        let v = unit(
            centers[i % CENTERS]
                .iter()
                .zip(&jitter)
                .map(|(a, b)| a + 0.3 * b)
                .collect(),
        );
        idx.upsert(&format!("k{i}"), &v).unwrap();
        all.push(v);
    }
    let (mut hit, mut total) = (0, 0);
    let t = Instant::now();
    for q in 0..QUERIES {
        let v = unit(
            noise(&format!("q{q}"))
                .iter()
                .zip(&centers[q * 3 % CENTERS])
                .map(|(a, b)| 0.2 * a + b)
                .collect(),
        );
        let mut exact: Vec<(usize, f32)> = all
            .iter()
            .enumerate()
            .map(|(i, x)| (i, cos(&v, x)))
            .collect();
        exact.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        let want: Vec<String> = exact.iter().take(K).map(|(i, _)| format!("k{i}")).collect();
        let got = idx.nearest(&v, K).unwrap();
        hit += got.iter().filter(|(k, _)| want.contains(k)).count();
        total += K;
    }
    let recall = hit as f64 / total as f64;
    println!(
        "usearch {N} vectors: recall@{K} {recall:.3}, {:.2} ms/query",
        t.elapsed().as_secs_f64() * 1000.0 / QUERIES as f64
    );
    assert!(recall >= 0.9, "recall@{K} {recall}");
}
