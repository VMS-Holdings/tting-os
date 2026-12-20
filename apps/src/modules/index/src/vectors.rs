//! 벡터 색인 (`index/vectors.usearch`): HNSW · f16 · 1024차원 · 코사인. usearch 키(u64) ↔ id 표는 `vectors.ids.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use half::f16;
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::{AppError, AppResult};
use usearch::{Index, IndexOptions, MetricKind, ScalarKind};

use crate::EMBED_DIM;

const MIN_CAPACITY: usize = 1024;

pub struct VectorIndex {
    path: PathBuf,
    ids_path: PathBuf,
    inner: Mutex<Inner>,
}

struct Inner {
    index: Index,
    ids: HashMap<u64, String>,
}

fn options() -> IndexOptions {
    IndexOptions {
        dimensions: EMBED_DIM,
        metric: MetricKind::Cos,
        quantization: ScalarKind::F16,
        ..Default::default()
    }
}

fn key(id: &str) -> u64 {
    let h = sha256_hex(id);
    u64::from_str_radix(&h[..16], 16).unwrap_or_default()
}

fn half(v: &[f32]) -> AppResult<Vec<usearch::f16>> {
    if v.len() != EMBED_DIM {
        return Err(AppError::invalid(format!(
            "vector dimension {} != {EMBED_DIM}",
            v.len()
        )));
    }
    let bits: Vec<i16> = v
        .iter()
        .map(|x| f16::from_f32(*x).to_bits() as i16)
        .collect();
    Ok(usearch::f16::from_i16s(&bits).to_vec())
}

impl VectorIndex {
    /// 파일이 있으면 읽고, 없으면 빈 색인. 읽다 깨지면 오류(다시 만들 대상).
    pub fn open(path: &Path) -> AppResult<Self> {
        let index = Index::new(&options()).map_err(AppError::internal)?;
        let ids_path = path.with_extension("ids.json");
        let mut ids = HashMap::new();
        if path.exists() {
            let p = path
                .to_str()
                .ok_or_else(|| AppError::internal("non-utf8 path"))?;
            index.load(p).map_err(AppError::internal)?;
            let raw = std::fs::read(&ids_path).map_err(AppError::internal)?;
            let pairs: Vec<(u64, String)> =
                serde_json::from_slice(&raw).map_err(AppError::internal)?;
            ids = pairs.into_iter().collect();
            if ids.len() != index.size() {
                return Err(AppError::internal("vector id table does not match index"));
            }
        }
        index
            .reserve(index.size().max(MIN_CAPACITY))
            .map_err(AppError::internal)?;
        Ok(Self {
            path: path.to_path_buf(),
            ids_path,
            inner: Mutex::new(Inner { index, ids }),
        })
    }

    pub fn upsert(&self, id: &str, v: &[f32]) -> AppResult<()> {
        let v = half(v)?;
        let k = key(id);
        let mut g = self.inner.lock().expect("vector index lock");
        if g.index.contains(k) {
            g.index.remove(k).map_err(AppError::internal)?;
        }
        if g.index.size() + 1 > g.index.capacity() {
            let cap = (g.index.capacity() * 2).max(MIN_CAPACITY);
            g.index.reserve(cap).map_err(AppError::internal)?;
        }
        g.index.add(k, &v).map_err(AppError::internal)?;
        if let Some(old) = g.ids.insert(k, id.to_string())
            && old != id
        {
            tracing::warn!(old = %old, new = %id, "vector key collision");
        }
        Ok(())
    }

    pub fn remove(&self, id: &str) -> AppResult<()> {
        let k = key(id);
        let mut g = self.inner.lock().expect("vector index lock");
        if g.index.contains(k) {
            g.index.remove(k).map_err(AppError::internal)?;
        }
        g.ids.remove(&k);
        Ok(())
    }

    /// 가까운 순으로 `(id, 코사인 유사도)`.
    pub fn nearest(&self, v: &[f32], k: usize) -> AppResult<Vec<(String, f32)>> {
        let q = half(v)?;
        let g = self.inner.lock().expect("vector index lock");
        if g.index.size() == 0 || k == 0 {
            return Ok(Vec::new());
        }
        let m = g.index.search(&q, k).map_err(AppError::internal)?;
        Ok(m.keys
            .iter()
            .zip(&m.distances)
            .filter_map(|(key, d)| g.ids.get(key).map(|id| (id.clone(), 1.0 - d)))
            .collect())
    }

    pub fn len(&self) -> usize {
        self.inner.lock().expect("vector index lock").index.size()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn save(&self) -> AppResult<()> {
        let g = self.inner.lock().expect("vector index lock");
        let p = self
            .path
            .to_str()
            .ok_or_else(|| AppError::internal("non-utf8 path"))?;
        g.index.save(p).map_err(AppError::internal)?;
        let mut pairs: Vec<(&u64, &String)> = g.ids.iter().collect();
        pairs.sort();
        let raw = serde_json::to_vec(&pairs).map_err(AppError::internal)?;
        std::fs::write(&self.ids_path, raw).map_err(AppError::internal)
    }
}
