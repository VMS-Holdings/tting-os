//! 통합 시험 공용 준비물. dev-dependency 로만 쓴다.

pub mod oauth;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tting_os_config::{Config, Paths};
use tting_os_db::sqlx::PgPool;
use tting_os_db::{DbFile, Store};
use tting_os_runtime::{Ctx, Stores};

pub fn repo_root() -> PathBuf {
    let mut dir = Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf();
    while !(dir.join("skills").is_dir() && dir.join("ontology").is_dir()) {
        assert!(dir.pop(), "repo root not found");
    }
    dir
}

pub fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap().flatten() {
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), &to).unwrap();
        }
    }
}

pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// `127.0.0.1:0` 에 띄우고 `http://127.0.0.1:<port>` 를 돌려준다. 가짜 바깥 서버용.
pub async fn serve(router: axum::Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    format!("http://{addr}")
}

/// 셋업 폴더는 임시 폴더(이 값이 살아 있는 동안 남는다), 앱 자원은 레포 `apps/`.
pub struct TestCtx {
    pub ctx: Arc<Ctx>,
    pub home: tempfile::TempDir,
}

#[derive(Default)]
pub struct Pools {
    pub app: Option<PgPool>,
    pub memory: Option<PgPool>,
    pub kg: Option<PgPool>,
}

impl TestCtx {
    pub fn new(config_yml: &str, pools: Pools) -> Self {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path().join("home"), repo_root());
        Self::build(home, paths, config_yml, pools, Stores::default())
    }

    /// `app.sqlite` · `memory.sqlite` 를 셋업 폴더의 데이터 폴더에 새로 만들어 연 맥락 (Postgres 없이 돈다).
    pub async fn sqlite(config_yml: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path().join("home"), repo_root());
        let stores = Stores {
            app: Some(open(DbFile::App, &paths).await),
            memory: Some(open(DbFile::Memory, &paths).await),
        };
        Self::build(home, paths, config_yml, Pools::default(), stores)
    }

    fn build(
        home: tempfile::TempDir,
        paths: Paths,
        config_yml: &str,
        pools: Pools,
        stores: Stores,
    ) -> Self {
        let config: Config = tting_os_config::parse(config_yml).unwrap();
        let ctx = Ctx::for_test(paths, config, pools.app, pools.memory, pools.kg, stores);
        Self { ctx, home }
    }

    pub fn paths(&self) -> &Paths {
        &self.ctx.paths
    }
}

async fn open(file: DbFile, paths: &Paths) -> Store {
    Store::open(file, file.path(paths), paths.backup_dir())
        .await
        .unwrap()
}

/// 임시 폴더에 새로 만든 SQLite 원본 하나 (마이그레이션까지). 이 값이 살아 있는 동안 파일이 남는다.
pub struct TestStore {
    pub store: Store,
    _dir: tempfile::TempDir,
}

impl std::ops::Deref for TestStore {
    type Target = Store;
    fn deref(&self) -> &Store {
        &self.store
    }
}

pub async fn sqlite(file: DbFile) -> TestStore {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(
        file,
        dir.path().join(file.file_name()),
        dir.path().join("backup"),
    )
    .await
    .unwrap();
    TestStore { store, _dir: dir }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn builds_ctx_and_serves() {
        let t = TestCtx::new("language: ko\n", Pools::default());
        assert_eq!(t.ctx.config().language(), Some("ko"));
        assert!(t.paths().home.starts_with(t.home.path()));
        let base =
            serve(axum::Router::new().route("/", axum::routing::get(|| async { "hi" }))).await;
        assert!(base.starts_with("http://127.0.0.1:"));
        assert!(
            walk(&repo_root().join("ontology"))
                .iter()
                .any(|p| p.ends_with("memory-schema.yaml"))
        );
    }

    #[tokio::test]
    async fn sqlite_ctx_opens_both_files() {
        let t = TestCtx::sqlite("").await;
        let app = t.ctx.app_sqlite().unwrap();
        assert!(app.path().starts_with(t.home.path()));
        assert!(app.is_writable());
        assert!(t.ctx.memory_sqlite().unwrap().alerts().is_empty());

        let db = sqlite(DbFile::App).await;
        let n: i64 = db
            .read(|c| {
                c.query_row("SELECT count(*) FROM items", [], |r| r.get(0))
                    .map_err(tting_os_db::db_err)
            })
            .await
            .unwrap();
        assert_eq!(n, 0);
    }
}
