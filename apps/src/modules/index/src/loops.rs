//! 색인기 작업과 `memory.sqlite` outbox 정리 작업.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::{DbFile, Store};
use tting_task_manager_runtime::{Ctx, every};

use crate::indexer::{Embed, Indexer, OutboxSource};
use crate::manifest::Manifest;
use crate::notes::NotePages;
use crate::set::IndexSet;
use crate::sources::{SqliteSource, trim_acked};
use crate::text::TextIndex;

const OUTBOX_EVERY: Duration = Duration::from_secs(5);
const TRIM_EVERY: Duration = Duration::from_secs(60);

static SETS: OnceLock<Mutex<Vec<(usize, Arc<IndexSet>)>>> = OnceLock::new();
static JOBS: OnceLock<Mutex<Vec<(usize, Arc<IndexJob>)>>> = OnceLock::new();
/// 읽기만 하는 프로세스가 연 전문 검색 색인과 그 색인을 만든 시각 (다시 만들어 바꿔 끼우면 다시 연다).
static READ_ONLY: OnceLock<Mutex<Vec<(PathBuf, i64, Arc<TextIndex>)>>> = OnceLock::new();

/// 색인을 쓰지 않는 쪽(memory 모듈)의 전문 검색. 색인이 아직 없으면 `None` (원본 부분 일치로 대신한다).
pub fn read_text(index_dir: &Path) -> Option<Arc<TextIndex>> {
    let built = Manifest::read(&index_dir.join("manifest.json"))
        .ok()
        .flatten()?
        .built_at;
    let mut all = READ_ONLY
        .get_or_init(Default::default)
        .lock()
        .expect("read-only index lock");
    if let Some((_, _, t)) = all.iter().find(|(p, b, _)| p == index_dir && *b == built) {
        return Some(t.clone());
    }
    match TextIndex::open_read_only(&index_dir.join("search")) {
        Ok(t) => {
            let t = Arc::new(t);
            all.retain(|(p, ..)| p != index_dir);
            all.push((index_dir.to_path_buf(), built, t.clone()));
            Some(t)
        }
        Err(e) => {
            tracing::debug!(error = %e, "text index not readable");
            None
        }
    }
}

/// app-server 가 연 색인. 아직 열기 전이면 `None` (검색은 "준비 중" 으로 다룬다).
/// 데이터 폴더까지 맞춰 보는 것은, 버린 ctx 의 주소를 새 ctx 가 다시 받을 수 있어서다.
pub fn index_set(ctx: &Ctx) -> Option<Arc<IndexSet>> {
    let key = ctx as *const Ctx as usize;
    let data = ctx.paths.data_dir();
    SETS.get_or_init(Default::default)
        .lock()
        .expect("index sets lock")
        .iter()
        .find(|(k, s)| *k == key && s.data_dir() == data)
        .map(|(_, s)| s.clone())
}

/// 이 ctx 의 색인기. 색인을 열기 전이면 `None`.
pub fn index_job(ctx: &Ctx) -> Option<Arc<IndexJob>> {
    let key = ctx as *const Ctx as usize;
    let data = ctx.paths.data_dir();
    JOBS.get_or_init(Default::default)
        .lock()
        .expect("index jobs lock")
        .iter()
        .find(|(k, j)| *k == key && j.set.data_dir() == data)
        .map(|(_, j)| j.clone())
}

fn register_job(ctx: &Ctx, job: Arc<IndexJob>) {
    let key = ctx as *const Ctx as usize;
    let mut all = JOBS
        .get_or_init(Default::default)
        .lock()
        .expect("index jobs lock");
    all.retain(|(k, _)| *k != key);
    all.push((key, job));
}

fn register(ctx: &Ctx, set: Arc<IndexSet>) {
    let key = ctx as *const Ctx as usize;
    let mut all = SETS
        .get_or_init(Default::default)
        .lock()
        .expect("index sets lock");
    all.retain(|(k, _)| *k != key);
    all.push((key, set));
}

/// 색인기는 `memory.sqlite` 가 생긴 뒤에 읽기 전용으로 연다.
struct Sources {
    app: Arc<SqliteSource>,
    memory: tokio::sync::Mutex<Option<Arc<SqliteSource>>>,
    memory_path: PathBuf,
}

impl Sources {
    async fn memory(&self) -> Option<Arc<SqliteSource>> {
        let mut m = self.memory.lock().await;
        if m.is_none() && self.memory_path.exists() {
            match Store::open_read_only(DbFile::Memory, self.memory_path.clone()).await {
                Ok(s) => *m = Some(Arc::new(SqliteSource::new(s))),
                Err(e) => tracing::debug!(error = %e, "memory.sqlite not readable yet"),
            }
        }
        m.clone()
    }

    async fn all(&self) -> Vec<Arc<SqliteSource>> {
        let mut v = vec![self.app.clone()];
        v.extend(self.memory().await);
        v
    }
}

fn refs(v: &[Arc<SqliteSource>]) -> Vec<&dyn OutboxSource> {
    v.iter().map(|s| s.as_ref() as &dyn OutboxSource).collect()
}

/// 이 ctx 의 색인과 원본 파일을 묶은 색인기.
pub struct IndexJob {
    indexer: Indexer,
    sources: Sources,
    notes: NotePages,
    set: Arc<IndexSet>,
}

impl IndexJob {
    pub fn set(&self) -> &Arc<IndexSet> {
        &self.set
    }

    /// outbox 한 묶음과 바뀐 Note 페이지를 반영한다.
    pub async fn run_once(&self) -> AppResult<usize> {
        let all = self.sources.all().await;
        let n = self.indexer.run_once(&refs(&all)).await?;
        Ok(n + self.notes.sync(&self.set).await?)
    }

    /// 새로 만든 색인에는 지문 표가 없어 Note 페이지를 모두 다시 넣는다.
    pub async fn rebuild(&self) -> AppResult<()> {
        let all = self.sources.all().await;
        self.indexer.rebuild(&refs(&all)).await?;
        self.notes.sync(&self.set).await.map(drop)
    }

    /// 빠진 벡터만 채운다 (임베딩 모델을 늦게 받았을 때).
    pub async fn refill_vectors(&self) -> AppResult<usize> {
        let all = self.sources.all().await;
        self.indexer.refill_vectors(&refs(&all)).await
    }
}

/// 색인을 열어 이 ctx 에 등록한다. `embed` 는 (모델 키, 임베더). 없으면 벡터 색인은 캐시에 있는 것만 쓴다.
pub async fn open(
    ctx: &Arc<Ctx>,
    embed: Option<(String, Arc<dyn Embed>)>,
) -> AppResult<Arc<IndexJob>> {
    let sources = Sources {
        app: Arc::new(SqliteSource::new(ctx.app_sqlite()?.clone())),
        memory: tokio::sync::Mutex::new(None),
        memory_path: ctx.paths.memory_db_file(),
    };
    let (model, embed) = match embed {
        Some((m, e)) => (Some(m), Some(e)),
        None => (None, None),
    };
    let data = ctx.paths.data_dir();
    let set = tokio::task::spawn_blocking(move || IndexSet::open(&data, model.as_deref()))
        .await
        .map_err(AppError::internal)??;
    let set = Arc::new(set);
    register(ctx, set.clone());
    let job = Arc::new(IndexJob {
        indexer: Indexer::new(set.clone(), embed),
        sources,
        notes: NotePages::new(ctx.clone()),
        set,
    });
    register_job(ctx, job.clone());
    Ok(job)
}

/// app-server: 색인을 열고, 빌드가 다르거나 깨졌으면 백그라운드로 다시 만들고, outbox 를 주기적으로 반영한다.
pub fn spawn_loops(ctx: Arc<Ctx>, embed: Option<(String, Arc<dyn Embed>)>) {
    tokio::spawn(async move {
        let job = match open(&ctx, embed).await {
            Ok(j) => j,
            Err(e) => {
                tracing::warn!(error = %e, "index not started");
                return;
            }
        };
        if job.set.needs_rebuild() {
            let job = job.clone();
            tokio::spawn(async move {
                if let Err(e) = job.rebuild().await {
                    tracing::warn!(error = %e, "index rebuild failed");
                }
            });
        }
        every("index.outbox", OUTBOX_EVERY, move || {
            let job = job.clone();
            async move { job.run_once().await.map(drop) }
        });
    });
}

/// 색인기가 manifest 에 남긴 번호까지 `memory.sqlite` outbox 를 지운다.
pub fn memory_spawn_loops(ctx: Arc<Ctx>) {
    every("index.outbox_trim", TRIM_EVERY, move || {
        let ctx = ctx.clone();
        async move {
            let n = trim_acked(ctx.memory_sqlite()?, &ctx.paths.index_dir()).await?;
            if n > 0 {
                tracing::debug!(rows = n, "memory outbox trimmed");
            }
            Ok(())
        }
    });
}
