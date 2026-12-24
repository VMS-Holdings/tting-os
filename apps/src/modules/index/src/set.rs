//! 데이터 폴더의 `index/` 한 벌과 다시 만들기 · 교체. 다시 만드는 동안은 기존 색인을 쓴다.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde::Serialize;
use tting_task_manager_base::hash::embed_text_hash;
use tting_task_manager_base::{AppError, AppResult};

use crate::embed_cache::EmbeddingCache;
use crate::graph::GraphStore;
use crate::indexer::{BATCH, Embed, Item, OutboxSource};
use crate::manifest::{Build, Manifest};
use crate::text::TextIndex;
use crate::vectors::VectorIndex;

const INDEX_DIR: &str = "index";
const BUILDING_DIR: &str = "index.building";
const OLD_DIR: &str = "index.old";
const EMBED_BATCH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// 지금 빌드로 만든 색인을 쓴다.
    Ready,
    /// 다른 빌드로 만든 색인을 쓰면서 새로 만들고 있다.
    Rebuilding,
    /// 쓸 수 있는 색인이 없다. 화면은 "검색 준비 중"을 보이고 원본 제목 일치로 임시 응답한다.
    Preparing,
}

/// 한 벌의 색인. `index/` 아래 파일을 연다.
pub struct Indexes {
    pub text: TextIndex,
    pub vectors: VectorIndex,
    pub graph: GraphStore,
    manifest: Mutex<Manifest>,
    dir: PathBuf,
}

impl Indexes {
    fn open(dir: &Path, fresh: Option<Build>) -> AppResult<Self> {
        let manifest = match fresh {
            Some(b) => Manifest::new(b),
            None => Manifest::read(&dir.join("manifest.json"))?
                .ok_or_else(|| AppError::internal("index manifest missing"))?,
        };
        std::fs::create_dir_all(dir).map_err(AppError::internal)?;
        Ok(Self {
            text: TextIndex::open(&dir.join("search"))?,
            vectors: VectorIndex::open(&dir.join("vectors.usearch"))?,
            graph: GraphStore::open(&dir.join("graph.sqlite"))?,
            manifest: Mutex::new(manifest),
            dir: dir.to_path_buf(),
        })
    }

    pub fn manifest(&self) -> Manifest {
        self.manifest.lock().expect("manifest lock").clone()
    }

    pub(crate) fn cursor(&self, source: &str) -> i64 {
        self.manifest.lock().expect("manifest lock").cursor(source)
    }

    /// 벡터는 `IndexSet::fill_vectors` 가 따로 넣는다.
    pub(crate) fn apply(&self, item: &Item) -> AppResult<()> {
        match &item.doc {
            Some(d) => self.text.upsert(d)?,
            None => self.text.delete(&item.key),
        }
        match &item.node {
            Some(n) => self.graph.put(crate::Layer::Sources, n, &item.edges)?,
            None => self.graph.remove(&item.key)?,
        }
        if item.embed_text.is_none() {
            self.vectors.remove(&item.key)?;
        }
        Ok(())
    }

    pub(crate) fn remove(&self, key: &str) -> AppResult<()> {
        self.text.delete(key);
        self.graph.remove(key)?;
        self.vectors.remove(key)
    }

    /// 전문 검색 commit · 벡터 저장 뒤에 manifest 를 쓴다. 이 순서라야 manifest 번호까지는 모든 색인에 있다.
    pub(crate) fn flush(&self, processed: Option<(&str, i64)>) -> AppResult<()> {
        self.text.commit()?;
        self.vectors.save()?;
        let mut m = self.manifest.lock().expect("manifest lock");
        if let Some((source, seq)) = processed {
            let cur = m.outbox.entry(source.to_string()).or_default();
            *cur = (*cur).max(seq);
        }
        m.write(&self.dir.join("manifest.json"))
    }
}

pub struct IndexSet {
    data: PathBuf,
    build: Build,
    cache: EmbeddingCache,
    live: RwLock<Option<Arc<Indexes>>>,
    rebuilding: AtomicBool,
    needs_rebuild: AtomicBool,
    /// 색인기 한 번과 색인 교체가 겹치지 않게 한다.
    pub(crate) apply_lock: tokio::sync::Mutex<()>,
}

impl IndexSet {
    /// `data` 는 `~/.tting/data`. 기존 색인을 열 수 없거나 빌드가 다르면 `needs_rebuild()` 가 참이 된다.
    pub fn open(data: &Path, embedding_model: Option<&str>) -> AppResult<Self> {
        let build = Build::current(embedding_model);
        let cache = EmbeddingCache::open(&data.join("cache/embeddings.sqlite"))?;
        let dir = data.join(INDEX_DIR);
        let (live, needs) = match Indexes::open(&dir, None) {
            Ok(idx) => {
                let same = idx.manifest().build == build;
                (Some(Arc::new(idx)), !same)
            }
            Err(e) => {
                if dir.exists() {
                    tracing::warn!(error = %e, "index unreadable, rebuilding");
                }
                (None, true)
            }
        };
        Ok(Self {
            data: data.to_path_buf(),
            build,
            cache,
            live: RwLock::new(live),
            rebuilding: AtomicBool::new(false),
            needs_rebuild: AtomicBool::new(needs),
            apply_lock: tokio::sync::Mutex::new(()),
        })
    }

    pub(crate) fn data_dir(&self) -> &Path {
        &self.data
    }

    pub fn needs_rebuild(&self) -> bool {
        self.needs_rebuild.load(Ordering::SeqCst)
    }

    pub fn is_rebuilding(&self) -> bool {
        self.rebuilding.load(Ordering::SeqCst)
    }

    pub fn status(&self) -> Status {
        match self.live() {
            None => Status::Preparing,
            Some(_) if self.needs_rebuild() => Status::Rebuilding,
            Some(_) => Status::Ready,
        }
    }

    pub(crate) fn live(&self) -> Option<Arc<Indexes>> {
        self.live.read().expect("index set lock").clone()
    }

    /// 검색에 쓸 색인. 없으면 `unavailable` — 부르는 쪽은 원본 제목 일치로 대신한다.
    pub fn current(&self) -> AppResult<Arc<Indexes>> {
        self.live()
            .ok_or_else(|| AppError::unavailable("search index is being prepared"))
    }

    pub fn embedding_model(&self) -> Option<&str> {
        self.build.embedding_model.as_deref()
    }

    pub fn cache(&self) -> &EmbeddingCache {
        &self.cache
    }

    /// 캐시에 있는 벡터는 그대로, 없는 것은 `embed` 로 만들어 캐시에 넣고 벡터 색인에 반영한다.
    /// 모델도 임베더도 없으면 벡터를 비운다.
    pub(crate) async fn fill_vectors(
        &self,
        idx: &Indexes,
        items: Vec<(String, String)>,
        embed: Option<&dyn Embed>,
    ) -> AppResult<()> {
        let Some(model) = self.embedding_model() else {
            for (key, _) in &items {
                idx.vectors.remove(key)?;
            }
            return Ok(());
        };
        let mut missing: Vec<(String, String, String)> = Vec::new();
        for (key, text) in items {
            let hash = embed_text_hash(&text);
            match self.cache.get(model, &hash)? {
                Some(v) => idx.vectors.upsert(&key, &v)?,
                None => missing.push((key, hash, text)),
            }
        }
        let Some(embed) = embed else {
            for (key, ..) in &missing {
                tracing::debug!(key = %key, "no embedder, vector left out");
                idx.vectors.remove(key)?;
            }
            return Ok(());
        };
        for chunk in missing.chunks(EMBED_BATCH) {
            let texts: Vec<String> = chunk.iter().map(|(_, _, t)| t.clone()).collect();
            let vecs = match embed.embed(&texts).await {
                Ok(v) if v.len() == chunk.len() => v,
                r => {
                    // 임베딩이 안 돼도 낱말 · 그래프 색인과 ack 는 진행한다. 빠진 벡터는 다시 만들 때 채운다.
                    let error = r
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "count mismatch".into());
                    tracing::warn!(error = %error, n = chunk.len(), "embedding failed, vectors left out");
                    for (key, ..) in chunk {
                        idx.vectors.remove(key)?;
                    }
                    continue;
                }
            };
            for ((key, hash, _), v) in chunk.iter().zip(vecs) {
                self.cache.put(model, hash, &v)?;
                idx.vectors.upsert(key, &v)?;
            }
        }
        Ok(())
    }

    /// 원본 전체를 훑어 빠진 벡터만 채운다 (임베딩 모델을 색인보다 늦게 받았을 때). 낱말 · 그래프 색인은 그대로 둔다.
    /// 캐시에 있는 벡터는 모델을 부르지 않는다. 벡터 입력이 있는 항목 수를 돌려준다.
    pub async fn refill_vectors(
        &self,
        sources: &[&dyn OutboxSource],
        embed: &dyn Embed,
    ) -> AppResult<usize> {
        let mut seen = 0;
        for src in sources {
            let mut after: Option<String> = None;
            loop {
                let items = src.scan(after.as_deref(), BATCH).await?;
                let Some(last) = items.last() else { break };
                after = Some(last.key.clone());
                let pending: Vec<(String, String)> = items
                    .into_iter()
                    .filter_map(|i| i.embed_text.map(|t| (i.key, t)))
                    .collect();
                seen += pending.len();
                // 묶음마다 차례를 잡는다: 임베딩이 오래 걸려도 그 사이에 색인기가 돈다.
                let _turn = self.apply_lock.lock().await;
                if self.is_rebuilding() {
                    // 다시 만드는 쪽이 새 색인에 벡터를 채운다
                    return Ok(seen);
                }
                let Some(idx) = self.live() else {
                    return Ok(seen);
                };
                self.fill_vectors(&idx, pending, Some(embed)).await?;
                idx.flush(None)?;
            }
        }
        Ok(seen)
    }

    /// 원본 전체에서 새 폴더에 다시 만들고, 다 되면 이름 바꾸기로 한 번에 교체한다.
    pub async fn rebuild(
        &self,
        sources: &[&dyn OutboxSource],
        embed: Option<&dyn Embed>,
    ) -> AppResult<()> {
        {
            // 색인기 한 번이 끝난 뒤에 깃발을 세워야, 훑기 전에 잡는 번호 뒤의 줄이 ack 되지 않는다.
            let _turn = self.apply_lock.lock().await;
            if self.rebuilding.swap(true, Ordering::SeqCst) {
                return Err(AppError::conflict("index rebuild already running"));
            }
        }
        let r = self.rebuild_inner(sources, embed).await;
        self.rebuilding.store(false, Ordering::SeqCst);
        r
    }

    async fn rebuild_inner(
        &self,
        sources: &[&dyn OutboxSource],
        embed: Option<&dyn Embed>,
    ) -> AppResult<()> {
        let building = self.data.join(BUILDING_DIR);
        remove_dir(&building)?;
        let idx = Indexes::open(&building, Some(self.build.clone()))?;
        let mut heads = Vec::new();
        for src in sources {
            // 훑기 전에 번호를 잡아야, 훑는 동안 바뀐 줄을 교체 뒤 색인기가 다시 읽는다.
            let head = src.head().await?;
            let mut after: Option<String> = None;
            loop {
                let items = src.scan(after.as_deref(), BATCH).await?;
                let Some(last) = items.last() else { break };
                after = Some(last.key.clone());
                let mut pending = Vec::new();
                for item in items {
                    idx.apply(&item)?;
                    if let Some(t) = item.embed_text {
                        pending.push((item.key, t));
                    }
                }
                self.fill_vectors(&idx, pending, embed).await?;
            }
            idx.flush(Some((src.name(), head)))?;
            heads.push(head);
        }
        idx.flush(None)?;
        drop(idx);
        let _turn = self.apply_lock.lock().await;
        self.swap(&building)?;
        for (src, head) in sources.iter().zip(heads) {
            src.ack(head).await?;
        }
        Ok(())
    }

    fn swap(&self, building: &Path) -> AppResult<()> {
        let dir = self.data.join(INDEX_DIR);
        let old = self.data.join(OLD_DIR);
        let mut live = self.live.write().expect("index set lock");
        live.take();
        remove_dir(&old)?;
        if dir.exists() {
            std::fs::rename(&dir, &old).map_err(AppError::internal)?;
        }
        std::fs::rename(building, &dir).map_err(AppError::internal)?;
        *live = Some(Arc::new(Indexes::open(&dir, None)?));
        self.needs_rebuild.store(false, Ordering::SeqCst);
        drop(live);
        if let Err(e) = remove_dir(&old) {
            tracing::warn!(error = %e, "old index not removed");
        }
        tracing::info!("index rebuilt");
        Ok(())
    }
}

fn remove_dir(p: &Path) -> AppResult<()> {
    match std::fs::remove_dir_all(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(AppError::internal(e)),
    }
}
