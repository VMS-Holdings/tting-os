//! app-server 의 색인기 작업과 memory-server 의 outbox 정리 작업.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tting_os_base::{AppError, AppResult};
use tting_os_db::{DbFile, Store};
use tting_os_runtime::{Ctx, every};

use crate::indexer::{Embed, Indexer, OutboxSource};
use crate::set::IndexSet;
use crate::sources::{SqliteSource, trim_acked};

const OUTBOX_EVERY: Duration = Duration::from_secs(5);
const TRIM_EVERY: Duration = Duration::from_secs(60);

static SETS: OnceLock<Mutex<Vec<(usize, Arc<IndexSet>)>>> = OnceLock::new();

/// app-server 가 연 색인. 아직 열기 전이면 `None` (검색은 "준비 중" 으로 다룬다).
pub fn index_set(ctx: &Arc<Ctx>) -> Option<Arc<IndexSet>> {
    let key = Arc::as_ptr(ctx) as usize;
    SETS.get_or_init(Default::default)
        .lock()
        .expect("index sets lock")
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, s)| s.clone())
}

fn register(ctx: &Arc<Ctx>, set: Arc<IndexSet>) {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = SETS
        .get_or_init(Default::default)
        .lock()
        .expect("index sets lock");
    all.retain(|(k, _)| *k != key);
    all.push((key, set));
}

/// `memory.sqlite` 는 memory-server 가 만들므로 app-server 는 생긴 뒤에 읽기 전용으로 연다.
struct Sources {
    app: Arc<SqliteSource>,
    memory: tokio::sync::Mutex<Option<Arc<SqliteSource>>>,
    memory_path: std::path::PathBuf,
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

/// app-server: 색인을 열고, 빌드가 다르거나 깨졌으면 백그라운드로 다시 만들고, outbox 를 주기적으로 반영한다.
/// `embed` 는 (모델 키, 임베더). 없으면 벡터 색인은 캐시에 있는 것만 쓴다.
pub fn spawn_loops(ctx: Arc<Ctx>, embed: Option<(String, Arc<dyn Embed>)>) {
    tokio::spawn(async move {
        if let Err(e) = start(ctx, embed).await {
            tracing::warn!(error = %e, "index not started");
        }
    });
}

async fn start(ctx: Arc<Ctx>, embed: Option<(String, Arc<dyn Embed>)>) -> AppResult<()> {
    let sources = Arc::new(Sources {
        app: Arc::new(SqliteSource::new(ctx.app_sqlite()?.clone())),
        memory: tokio::sync::Mutex::new(None),
        memory_path: ctx.paths.memory_db_file(),
    });
    let (model, embed) = match embed {
        Some((m, e)) => (Some(m), Some(e)),
        None => (None, None),
    };
    let data = ctx.paths.data_dir();
    let set = tokio::task::spawn_blocking(move || IndexSet::open(&data, model.as_deref()))
        .await
        .map_err(AppError::internal)??;
    let set = Arc::new(set);
    register(&ctx, set.clone());
    let indexer = Arc::new(Indexer::new(set.clone(), embed));
    if set.needs_rebuild() {
        let (indexer, sources) = (indexer.clone(), sources.clone());
        tokio::spawn(async move {
            let all = sources.all().await;
            if let Err(e) = indexer.rebuild(&refs(&all)).await {
                tracing::warn!(error = %e, "index rebuild failed");
            }
        });
    }
    every("index.outbox", OUTBOX_EVERY, move || {
        let (indexer, sources) = (indexer.clone(), sources.clone());
        async move {
            let all = sources.all().await;
            indexer.run_once(&refs(&all)).await.map(drop)
        }
    });
    Ok(())
}

/// memory-server: 색인기가 manifest 에 남긴 번호까지 `memory.sqlite` outbox 를 지운다.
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
