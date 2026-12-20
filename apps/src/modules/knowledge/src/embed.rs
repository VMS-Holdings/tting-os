//! 임베더 (OpenAI 호환 라우터) · kg 개념 벡터를 임베딩 캐시와 벡터 색인에 채우기.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::EmbeddingSettings;
use tting_task_manager_index::{IndexSet, Indexes};

use crate::nodes::KgNode;

use tting_task_manager_index::EMBED_DIM;
const EMBED_BATCH: usize = 64;
const BATCH_TIMEOUT: Duration = Duration::from_secs(60);
const ROUTER_PREFIX: &str = "task: sentence similarity | query: ";
/// 실시간(UI·MCP) 임베딩 타임아웃.
pub const REALTIME_TIMEOUT: Duration = Duration::from_millis(2000);

#[async_trait]
pub trait Embedder: Send + Sync {
    /// 벡터 행 `model` 키.
    fn model_key(&self) -> String;
    async fn embed(&self, texts: &[String], timeout: Duration) -> AppResult<Vec<Vec<f32>>>;
}

/// 요청마다 시간 제한을 따로 준다(실시간 2초 · 일괄 더 길게).
static CLIENT: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_task_manager_server_kit::http_client(Duration::from_secs(120)));

/// 1024 차원으로 맞춘다 (길면 잘라 정규화, 짧으면 오류).
fn fit_dim(mut v: Vec<f32>) -> AppResult<Vec<f32>> {
    if v.len() < EMBED_DIM {
        return Err(AppError::internal(format!(
            "embedding dimension {} < {EMBED_DIM}",
            v.len()
        )));
    }
    if v.len() > EMBED_DIM {
        v.truncate(EMBED_DIM);
        let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if n > 0.0 {
            v.iter_mut().for_each(|x| *x /= n);
        }
    }
    Ok(v)
}

/// OpenAI 호환 `/v1/embeddings` 라우터.
pub struct RouterEmbedder {
    pub url: String,
    pub model: String,
    pub headers: BTreeMap<String, String>,
}

#[async_trait]
impl Embedder for RouterEmbedder {
    fn model_key(&self) -> String {
        format!("{}+similarity", self.model)
    }
    async fn embed(&self, texts: &[String], timeout: Duration) -> AppResult<Vec<Vec<f32>>> {
        let input: Vec<String> = texts
            .iter()
            .map(|t| format!("{ROUTER_PREFIX}{t}"))
            .collect();
        let mut req = CLIENT
            .post(&self.url)
            .timeout(timeout)
            .json(&json!({"model": self.model, "input": input, "dimensions": EMBED_DIM}));
        for (k, v) in &self.headers {
            req = req.header(k, v);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AppError::unavailable(format!("embedding router: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::unavailable(format!(
                "embedding router HTTP {}",
                resp.status()
            )));
        }
        let v: Value = resp
            .json()
            .await
            .map_err(|e| AppError::unavailable(format!("embedding router response: {e}")))?;
        let mut rows: Vec<(usize, Vec<f32>)> = v
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| AppError::unavailable("embedding router response has no data"))?
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let idx = d
                    .get("index")
                    .and_then(Value::as_u64)
                    .map(|x| x as usize)
                    .unwrap_or(i);
                let e: Vec<f32> = d
                    .get("embedding")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_f64().map(|f| f as f32))
                            .collect()
                    })
                    .unwrap_or_default();
                (idx, e)
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        rows.into_iter().map(|(_, e)| fit_dim(e)).collect()
    }
}

/// 설정에 라우터가 있을 때만 임베더가 생긴다.
fn router(cfg: &EmbeddingSettings) -> Option<RouterEmbedder> {
    let url = cfg.router_url.as_deref().filter(|s| !s.is_empty())?;
    Some(RouterEmbedder {
        url: url.into(),
        model: cfg.router_model.clone(),
        headers: cfg.router_headers.clone(),
    })
}

struct IndexEmbed(RouterEmbedder);

#[async_trait]
impl tting_task_manager_index::Embed for IndexEmbed {
    async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        self.0.embed(texts, BATCH_TIMEOUT).await
    }
}

/// 파생 색인기용 (모델 키, 임베더). 라우터 설정이 없으면 `None`.
pub fn for_index(
    cfg: &EmbeddingSettings,
) -> Option<(String, Arc<dyn tting_task_manager_index::Embed>)> {
    let r = router(cfg)?;
    Some((r.model_key(), Arc::new(IndexEmbed(r))))
}

/// 쓸 수 있는 임베더 (짧게 찔러 본다).
pub async fn select(cfg: &EmbeddingSettings, probe: Duration) -> Option<Box<dyn Embedder>> {
    let p = router(cfg)?;
    match p.embed(&["ping".to_string()], probe).await {
        Ok(_) => Some(Box::new(p)),
        Err(e) => {
            tracing::debug!(model = p.model_key(), error = %e, "embedder unavailable");
            None
        }
    }
}

/// 실시간 임베딩 (`tryEmbedTexts`). 예산 안에 라우터가 답하지 않으면 None (어휘·구조 채널로 강등).
pub async fn try_embed_texts(
    cfg: &EmbeddingSettings,
    texts: &[String],
    budget: Duration,
) -> Option<(String, Vec<Vec<f32>>)> {
    let p = router(cfg)?;
    match tokio::time::timeout(budget, p.embed(texts, budget)).await {
        Ok(Ok(v)) if v.len() == texts.len() => Some((p.model_key(), v)),
        Ok(Ok(_)) => None,
        Ok(Err(e)) => {
            tracing::debug!(model = p.model_key(), error = %e, "realtime embedding failed");
            None
        }
        Err(_) => {
            tracing::debug!(model = p.model_key(), "realtime embedding timed out");
            None
        }
    }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
    let (mut d, mut na, mut nb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        d += (*x as f64) * (*y as f64);
        na += (*x as f64).powi(2);
        nb += (*y as f64).powi(2);
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        d / (na.sqrt() * nb.sqrt())
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct EmbedReport {
    pub model: Option<String>,
    pub targets: usize,
    /// 임베딩 캐시에 같은 입력이 있던 것 (API 0회)
    pub cached: usize,
    /// 새로 임베딩
    pub embedded: usize,
    /// 임베더가 없어 남은 것
    pub missed: usize,
    pub api_calls: usize,
}

/// hot · warm 개념의 벡터를 임베딩 캐시에 채우고, hot 만 벡터 색인에 둔다.
/// 캐시는 색인을 다시 만들어도 남으므로 같은 입력은 다시 임베딩하지 않는다. `embedder` 가 없으면 캐시만 쓴다.
pub async fn sync_embeddings(
    set: &IndexSet,
    idx: &Indexes,
    embedder: Option<&dyn Embedder>,
    texts: &HashMap<String, String>,
    force: bool,
) -> AppResult<EmbedReport> {
    let concepts = crate::nodes::of_kind(&idx.graph, "concept")?;
    let Some(model) = set.embedding_model().map(str::to_string) else {
        return Ok(EmbedReport::default());
    };
    let embedder = embedder.filter(|e| e.model_key() == model);
    let cache = set.cache();
    let mut rep = EmbedReport {
        model: Some(model.clone()),
        ..Default::default()
    };
    let mut have: Vec<(&KgNode, Vec<f32>)> = Vec::new();
    let mut miss: Vec<&KgNode> = Vec::new();
    for n in &concepts {
        let Some(hash) = n.embed_text_hash.as_deref() else {
            idx.vectors.remove(&n.key)?;
            continue;
        };
        if !["hot", "warm"].contains(&n.index_tier.as_str()) {
            idx.vectors.remove(&n.key)?;
            continue;
        }
        rep.targets += 1;
        match cache.get(&model, hash)? {
            Some(v) if !(force && embedder.is_some()) => {
                rep.cached += 1;
                have.push((n, v));
            }
            _ => miss.push(n),
        }
    }
    match embedder {
        Some(e) => {
            for chunk in miss.chunks(EMBED_BATCH) {
                let inputs: Vec<String> = chunk
                    .iter()
                    .map(|n| texts.get(&n.key).cloned().unwrap_or_else(|| n.key.clone()))
                    .collect();
                let vecs = e.embed(&inputs, BATCH_TIMEOUT).await?;
                rep.api_calls += 1;
                for (n, v) in chunk.iter().zip(vecs) {
                    if let Some(hash) = n.embed_text_hash.as_deref() {
                        cache.put(&model, hash, &v)?;
                    }
                    have.push((n, v));
                }
                rep.embedded += chunk.len();
            }
        }
        None => {
            rep.missed = miss.len();
            for n in miss {
                idx.vectors.remove(&n.key)?;
            }
        }
    }
    for (n, v) in have {
        if n.index_tier == "hot" {
            idx.vectors.upsert(&n.key, &v)?;
        } else {
            idx.vectors.remove(&n.key)?;
        }
    }
    idx.vectors.save()?;
    Ok(rep)
}

/// 시험용 결정적 임베더 (단어 해시 → 1024차원).
#[cfg(any(test, feature = "testing"))]
pub struct HashEmbedder {
    pub calls: std::sync::atomic::AtomicUsize,
}

#[cfg(any(test, feature = "testing"))]
impl Default for HashEmbedder {
    fn default() -> Self {
        Self {
            calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

#[cfg(any(test, feature = "testing"))]
pub fn hash_vector(text: &str) -> Vec<f32> {
    let mut v = vec![0f32; EMBED_DIM];
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    // 문자 3-gram 해시 (한국어도 잡힌다)
    for w in chars.windows(3) {
        let s: String = w.iter().collect();
        let h = tting_task_manager_base::hash::sha256_hex(s.as_bytes());
        let idx = usize::from_str_radix(&h[..6], 16).unwrap_or(0) % EMBED_DIM;
        v[idx] += 1.0;
    }
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    } else {
        v[0] = 1.0;
    }
    v
}

#[cfg(any(test, feature = "testing"))]
#[async_trait]
impl Embedder for HashEmbedder {
    fn model_key(&self) -> String {
        "test/hash-3gram".into()
    }
    async fn embed(&self, texts: &[String], _timeout: Duration) -> AppResult<Vec<Vec<f32>>> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(texts.iter().map(|t| hash_vector(t)).collect())
    }
}

#[cfg(any(test, feature = "testing"))]
#[async_trait]
impl tting_task_manager_index::Embed for HashEmbedder {
    async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        Embedder::embed(self, texts, BATCH_TIMEOUT).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dims_and_cosine() {
        assert!(fit_dim(vec![0.0; 10]).is_err());
        assert_eq!(fit_dim(vec![1.0; 2048]).unwrap().len(), EMBED_DIM);
        assert!((cosine(&hash_vector("캐시 개선"), &hash_vector("캐시 개선")) - 1.0).abs() < 1e-6);
        assert!(cosine(&hash_vector("캐시 개선"), &hash_vector("결제 대시보드")) < 0.5);
    }

    #[tokio::test]
    async fn offline_realtime_returns_none_fast() {
        // 아무것도 없는 포트 → 예산 안에 None
        let cfg = EmbeddingSettings {
            router_url: Some("http://127.0.0.1:9/v1/embeddings".into()),
            ..Default::default()
        };
        let t = std::time::Instant::now();
        assert!(
            try_embed_texts(&cfg, &["x".into()], Duration::from_millis(1500))
                .await
                .is_none()
        );
        assert!(t.elapsed() < Duration::from_millis(2500));
    }
}
