//! 임베더 (앱 안의 모델 · OpenAI 호환 라우터) · kg 개념 벡터를 임베딩 캐시와 벡터 색인에 채우기.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::EmbeddingSettings;
use tting_task_manager_embed::Local;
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

/// 벡터 색인의 1024 차원으로 맞춘다. 길면 잘라 정규화하고, 짧으면 0 으로 채운다(코사인 거리는 그대로다).
fn fit_dim(mut v: Vec<f32>) -> AppResult<Vec<f32>> {
    if v.is_empty() {
        return Err(AppError::internal("empty embedding"));
    }
    if v.len() < EMBED_DIM {
        v.resize(EMBED_DIM, 0.0);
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

/// 앱 안에서 도는 모델. 글이 밖으로 나가지 않는다.
pub struct LocalEmbedder(Local);

#[async_trait]
impl Embedder for LocalEmbedder {
    fn model_key(&self) -> String {
        format!("local/{}", tting_task_manager_embed::MODEL)
    }
    async fn embed(&self, texts: &[String], timeout: Duration) -> AppResult<Vec<Vec<f32>>> {
        tokio::time::timeout(timeout, self.0.embed(texts))
            .await
            .map_err(|_| AppError::unavailable("local embedding timed out"))??
            .into_iter()
            .map(fit_dim)
            .collect()
    }
}

/// 설정대로 고른다: 라우터 주소가 있으면 라우터, 없고 `local` 이 켜져 있으면 앱 안의 모델(`models` 폴더).
fn pick(cfg: &EmbeddingSettings, models: &Path) -> Option<Arc<dyn Embedder>> {
    if let Some(url) = cfg.router_url.as_deref().filter(|s| !s.is_empty()) {
        return Some(Arc::new(RouterEmbedder {
            url: url.into(),
            model: cfg.router_model.clone(),
            headers: cfg.router_headers.clone(),
        }));
    }
    cfg.local
        .then(|| Arc::new(LocalEmbedder(Local::at(models))) as Arc<dyn Embedder>)
}

/// 앱 안의 모델을 쓰는 설정이면 그 모델.
pub fn local(cfg: &EmbeddingSettings, models: &Path) -> Option<Local> {
    let router = cfg.router_url.as_deref().is_some_and(|s| !s.is_empty());
    (cfg.local && !router).then(|| Local::at(models))
}

struct IndexEmbed(Arc<dyn Embedder>);

#[async_trait]
impl tting_task_manager_index::Embed for IndexEmbed {
    async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        self.0.embed(texts, BATCH_TIMEOUT).await
    }
}

/// 파생 색인기용 (모델 키, 임베더). 임베딩을 쓰지 않는 설정이면 `None`.
pub fn for_index(
    cfg: &EmbeddingSettings,
    models: &Path,
) -> Option<(String, Arc<dyn tting_task_manager_index::Embed>)> {
    let e = pick(cfg, models)?;
    Some((e.model_key(), Arc::new(IndexEmbed(e))))
}

/// 쓸 수 있는 임베더 (짧게 찔러 본다).
pub async fn select(
    cfg: &EmbeddingSettings,
    models: &Path,
    probe: Duration,
) -> Option<Arc<dyn Embedder>> {
    let p = pick(cfg, models)?;
    match p.embed(&["ping".to_string()], probe).await {
        Ok(_) => Some(p),
        Err(e) => {
            tracing::debug!(model = p.model_key(), error = %e, "embedder unavailable");
            None
        }
    }
}

/// 실시간 임베딩 (`tryEmbedTexts`). 예산 안에 답이 없으면 None (어휘·구조 채널로 강등).
pub async fn try_embed_texts(
    cfg: &EmbeddingSettings,
    models: &Path,
    texts: &[String],
    budget: Duration,
) -> Option<(String, Vec<Vec<f32>>)> {
    let p = pick(cfg, models)?;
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
        assert!(fit_dim(vec![]).is_err());
        assert_eq!(fit_dim(vec![1.0; 2048]).unwrap().len(), EMBED_DIM);
        // 짧은 벡터는 0 으로 채운다: 길이와 서로의 코사인이 그대로다
        let (a, b) = (vec![0.6, 0.8, 0.0], vec![0.0, 0.8, 0.6]);
        let (pa, pb) = (fit_dim(a.clone()).unwrap(), fit_dim(b.clone()).unwrap());
        assert_eq!(pa.len(), EMBED_DIM);
        assert!((cosine(&pa, &pb) - cosine(&a, &b)).abs() < 1e-9);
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
            try_embed_texts(
                &cfg,
                Path::new("unused"),
                &["x".into()],
                Duration::from_millis(1500)
            )
            .await
            .is_none()
        );
        assert!(t.elapsed() < Duration::from_millis(2500));
    }

    #[tokio::test]
    async fn the_router_wins_over_the_local_model_and_off_means_none() {
        let dir = tempfile::tempdir().unwrap();
        let on = EmbeddingSettings::default();
        assert!(on.local && local(&on, dir.path()).is_some());
        let key = for_index(&on, dir.path()).unwrap().0;
        assert_eq!(key, "local/granite-embedding-107m-multilingual");
        // 모델을 아직 받지 않았다: 고를 수는 있어도 쓸 수는 없다
        assert!(
            select(&on, dir.path(), Duration::from_millis(500))
                .await
                .is_none()
        );
        let router = EmbeddingSettings {
            router_url: Some("http://127.0.0.1:9/v1/embeddings".into()),
            ..Default::default()
        };
        assert!(local(&router, dir.path()).is_none());
        assert!(
            for_index(&router, dir.path())
                .unwrap()
                .0
                .ends_with("+similarity")
        );
        let off = EmbeddingSettings {
            local: false,
            ..Default::default()
        };
        assert!(for_index(&off, dir.path()).is_none() && local(&off, dir.path()).is_none());
    }
}
