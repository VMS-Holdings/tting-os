//! 임베더 (OpenAI 호환 라우터) · gzip JSONL 벡터 스냅샷 · 3단계 캐시.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::EmbeddingSettings;
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, PgPool};

pub const EMBED_DIM: usize = 1024;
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
    LazyLock::new(|| tting_os_server_kit::http_client(Duration::from_secs(120)));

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
impl tting_os_index::Embed for IndexEmbed {
    async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        self.0.embed(texts, BATCH_TIMEOUT).await
    }
}

/// 파생 색인기용 (모델 키, 임베더). 라우터 설정이 없으면 `None`.
pub fn for_index(cfg: &EmbeddingSettings) -> Option<(String, Arc<dyn tting_os_index::Embed>)> {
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SnapRow {
    pub node_key: String,
    pub model: String,
    pub embed_text_hash: String,
    pub vector: Vec<f32>,
    pub updated_at: String,
}

fn model_slug(model: &str) -> String {
    model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn snapshot_path(dir: &Path, model: &str) -> PathBuf {
    dir.join(format!("embeddings.{}.jsonl.gz", model_slug(model)))
}

fn load_snapshot(path: &Path) -> HashMap<String, SnapRow> {
    let Ok(f) = std::fs::File::open(path) else {
        return HashMap::new();
    };
    let r = BufReader::new(flate2::read::GzDecoder::new(f));
    let mut out = HashMap::new();
    for line in r.lines().map_while(Result::ok) {
        if let Ok(row) = serde_json::from_str::<SnapRow>(&line) {
            out.insert(row.node_key.clone(), row);
        }
    }
    out
}

fn save_snapshot(path: &Path, rows: &[&SnapRow]) -> AppResult<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let f = std::fs::File::create(&tmp).map_err(AppError::internal)?;
        let mut gz = flate2::write::GzEncoder::new(f, flate2::Compression::default());
        let mut sorted: Vec<&&SnapRow> = rows.iter().collect();
        sorted.sort_by(|a, b| a.node_key.cmp(&b.node_key));
        for r in sorted {
            serde_json::to_writer(&mut gz, r)?;
            gz.write_all(b"\n").map_err(AppError::internal)?;
        }
        gz.finish().map_err(AppError::internal)?;
    }
    std::fs::rename(&tmp, path).map_err(AppError::internal)
}

/// 스냅샷 파일들 (모델별).
pub fn snapshot_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("embeddings.") && n.ends_with(".jsonl.gz"))
        })
        .collect();
    v.sort();
    v
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct EmbedReport {
    pub model: Option<String>,
    pub targets: usize,
    /// ① DB 에 이미 같은 해시
    pub skipped: usize,
    /// ② 스냅샷에서 복원 (API 0회)
    pub restored: usize,
    /// ③ 새로 임베딩
    pub embedded: usize,
    /// 임베더가 없어 남은 것
    pub missed: usize,
    pub api_calls: usize,
}

#[derive(sqlx::FromRow)]
struct Target {
    key: String,
    embed_text_hash: String,
}

async fn insert_vectors(
    pool: &PgPool,
    model: &str,
    rows: &[(String, String, Vec<f32>)],
) -> AppResult<()> {
    for chunk in rows.chunks(200) {
        let arr: Vec<Value> = chunk
            .iter()
            .map(|(k, h, v)| json!({"k": k, "h": h, "v": tting_os_search::fetch::vec_literal(v)}))
            .collect();
        sqlx::query(
            "INSERT INTO kg_embeddings (node_key, model, embed_text_hash, index_tier, vector, updated_at)
             SELECT x.k, $2, x.h, n.index_tier, x.v::halfvec, now()
             FROM jsonb_to_recordset($1) AS x(k text, h text, v text) JOIN nodes n ON n.key = x.k
             ON CONFLICT (node_key, model) DO UPDATE SET embed_text_hash = EXCLUDED.embed_text_hash,
               index_tier = EXCLUDED.index_tier, vector = EXCLUDED.vector, updated_at = now()",
        )
        .bind(Value::Array(arr))
        .bind(model)
        .execute(pool)
        .await
        .map_err(db_err)?;
    }
    Ok(())
}

/// 3단계 분기: DB 해시 일치 → 스킵 / 스냅샷 해시 일치 → 복원 / 미스 → 64건 배치 임베딩.
/// `embedder` 가 None 이면 스냅샷만 쓴다 (`kg rebuild` 0원 복원). `texts` 는 키 → OWL2Vec 텍스트.
pub async fn sync_embeddings(
    pool: &PgPool,
    vectors_dir: &Path,
    embedder: Option<&dyn Embedder>,
    texts: &HashMap<String, String>,
    force: bool,
) -> AppResult<EmbedReport> {
    let targets: Vec<Target> = sqlx::query_as(
        "SELECT key, embed_text_hash FROM nodes WHERE kind = 'concept' AND embed_text_hash IS NOT NULL AND index_tier IN ('hot','warm') ORDER BY key",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    // 계층 동기화 · 낡은 벡터 정리
    sqlx::query("UPDATE kg_embeddings e SET index_tier = n.index_tier FROM nodes n WHERE n.key = e.node_key AND e.index_tier <> n.index_tier")
        .execute(pool)
        .await
        .map_err(db_err)?;
    let models: Vec<String> = match embedder {
        Some(e) => vec![e.model_key()],
        None => {
            // 스냅샷 파일 모두 (모델별) — 파일 안의 model 필드로
            snapshot_files(vectors_dir)
                .iter()
                .filter_map(|p| load_snapshot(p).values().next().map(|r| r.model.clone()))
                .collect()
        }
    };
    let mut rep = EmbedReport {
        targets: targets.len(),
        model: models.first().cloned(),
        ..Default::default()
    };
    for model in models {
        let snap_path = snapshot_path(vectors_dir, &model);
        let mut snap = load_snapshot(&snap_path);
        let have: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
            "SELECT node_key, embed_text_hash FROM kg_embeddings WHERE model = $1",
        )
        .bind(&model)
        .fetch_all(pool)
        .await
        .map_err(db_err)?
        .into_iter()
        .collect();
        let mut restore = Vec::new();
        let mut miss = Vec::new();
        for t in &targets {
            if !force && have.get(&t.key) == Some(&t.embed_text_hash) {
                rep.skipped += 1;
                continue;
            }
            match snap.get(&t.key) {
                Some(r)
                    if r.embed_text_hash == t.embed_text_hash
                        && r.vector.len() == EMBED_DIM
                        && !(force && embedder.is_some()) =>
                {
                    restore.push((t.key.clone(), t.embed_text_hash.clone(), r.vector.clone()));
                }
                _ => miss.push(t),
            }
        }
        insert_vectors(pool, &model, &restore).await?;
        rep.restored += restore.len();
        let now = tting_os_vault::now_kst();
        if let Some(e) = embedder {
            for chunk in miss.chunks(EMBED_BATCH) {
                let inputs: Vec<String> = chunk
                    .iter()
                    .map(|t| texts.get(&t.key).cloned().unwrap_or_else(|| t.key.clone()))
                    .collect();
                let vecs = e.embed(&inputs, BATCH_TIMEOUT).await?;
                rep.api_calls += 1;
                let rows: Vec<(String, String, Vec<f32>)> = chunk
                    .iter()
                    .zip(vecs)
                    .map(|(t, v)| (t.key.clone(), t.embed_text_hash.clone(), v))
                    .collect();
                insert_vectors(pool, &model, &rows).await?;
                for (k, h, v) in rows {
                    snap.insert(
                        k.clone(),
                        SnapRow {
                            node_key: k,
                            model: model.clone(),
                            embed_text_hash: h,
                            vector: v,
                            updated_at: now.clone(),
                        },
                    );
                }
                rep.embedded += chunk.len();
            }
        } else {
            rep.missed += miss.len();
        }
        // 해시가 바뀌었는데 새 벡터가 없는 행은 지운다 (혼용 방지)
        sqlx::query("DELETE FROM kg_embeddings e USING nodes n WHERE n.key = e.node_key AND e.model = $1 AND e.embed_text_hash IS DISTINCT FROM n.embed_text_hash")
            .bind(&model)
            .execute(pool)
            .await
            .map_err(db_err)?;
        // 스냅샷 = 현재 대상 중 벡터가 있는 것 (DB 에서 다시 읽지 않고 기존 + 새로)
        if embedder.is_some() {
            let keep: HashMap<&str, &str> = targets
                .iter()
                .map(|t| (t.key.as_str(), t.embed_text_hash.as_str()))
                .collect();
            for (k, h, v) in &restore {
                snap.entry(k.clone()).or_insert_with(|| SnapRow {
                    node_key: k.clone(),
                    model: model.clone(),
                    embed_text_hash: h.clone(),
                    vector: v.clone(),
                    updated_at: now.clone(),
                });
            }
            let rows: Vec<&SnapRow> = snap
                .values()
                .filter(|r| keep.get(r.node_key.as_str()) == Some(&r.embed_text_hash.as_str()))
                .collect();
            save_snapshot(&snap_path, &rows)?;
        }
    }
    Ok(rep)
}

/// DB 의 벡터를 스냅샷으로 내보낸다 (스냅샷이 없을 때 · export).
pub async fn dump_snapshot(pool: &PgPool, vectors_dir: &Path) -> AppResult<usize> {
    let rows: Vec<(String, String, String, String)> =
        sqlx::query_as("SELECT node_key, model, embed_text_hash, vector::text FROM kg_embeddings ORDER BY model, node_key").fetch_all(pool).await.map_err(db_err)?;
    let mut by_model: BTreeMap<String, Vec<SnapRow>> = BTreeMap::new();
    let now = tting_os_vault::now_kst();
    for (k, m, h, v) in rows {
        by_model.entry(m.clone()).or_default().push(SnapRow {
            node_key: k,
            model: m,
            embed_text_hash: h,
            vector: parse_vec(&v),
            updated_at: now.clone(),
        });
    }
    let mut n = 0;
    for (m, rows) in &by_model {
        save_snapshot(
            &snapshot_path(vectors_dir, m),
            &rows.iter().collect::<Vec<_>>(),
        )?;
        n += rows.len();
    }
    Ok(n)
}

pub fn parse_vec(s: &str) -> Vec<f32> {
    s.trim_matches(['[', ']'])
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect()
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
        let h = tting_os_base::hash::sha256_hex(s.as_bytes());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_roundtrip_and_dims() {
        let d = tempfile::tempdir().unwrap();
        let p = snapshot_path(d.path(), "google/gemini-embedding-2+similarity");
        assert!(
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("embeddings.google_gemini-embedding-2_similarity")
        );
        let r = SnapRow {
            node_key: "k".into(),
            model: "m".into(),
            embed_text_hash: "h".into(),
            vector: hash_vector("가나다라"),
            updated_at: "t".into(),
        };
        save_snapshot(&p, &[&r]).unwrap();
        assert_eq!(load_snapshot(&p)["k"], r);
        assert_eq!(snapshot_files(d.path()).len(), 1);
        assert!(fit_dim(vec![0.0; 10]).is_err());
        assert_eq!(fit_dim(vec![1.0; 2048]).unwrap().len(), EMBED_DIM);
        assert!((cosine(&hash_vector("캐시 개선"), &hash_vector("캐시 개선")) - 1.0).abs() < 1e-6);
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
