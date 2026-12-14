//! 통합 시험 공용 준비물. dev-dependency 로만 쓴다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tting_os_config::{Config, Paths};
use tting_os_db::sqlx::PgPool;
use tting_os_runtime::Ctx;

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

/// 시험용 `Ctx`. 셋업 폴더는 임시 폴더, 앱 자원은 레포 `apps/`. 임시 폴더는 이 값이 살아 있는 동안 남는다.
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
    /// `config` 는 `config.yml` 원문 (빈 글이면 기본값).
    pub fn new(config: &str, pools: Pools) -> Self {
        let home = tempfile::tempdir().unwrap();
        let config: Config = tting_os_config::parse(config).unwrap();
        let paths = Paths::at(home.path().join("home"), repo_root());
        let ctx = Ctx::for_test(paths, config, pools.app, pools.memory, pools.kg);
        Self { ctx, home }
    }

    pub fn paths(&self) -> &Paths {
        &self.ctx.paths
    }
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
}
