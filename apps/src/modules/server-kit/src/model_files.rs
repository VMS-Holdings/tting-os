//! 처음 쓸 때 받아 두는 모델 파일. `<파일>.part` 에 이어 받고, 크기와 SHA-256 이 맞을 때만 제 이름으로 바꾼다.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use futures::StreamExt;
use reqwest::StatusCode;
use reqwest::header::RANGE;
use serde_json::Map;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tting_task_manager_base::{AppError, AppResult};

pub struct ModelFile {
    pub file: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// 받다가 난 오류에 붙이는 문구 키.
#[derive(Clone, Copy)]
pub struct ErrorKeys {
    pub download_failed: &'static str,
    pub unwritable: &'static str,
    pub corrupt: &'static str,
}

/// 함께 받아 함께 쓰는 파일 묶음. 화면에 오류를 보이지 않는 묶음은 `keys` 가 없다.
pub struct ModelFiles {
    pub files: &'static [&'static ModelFile],
    pub keys: Option<ErrorKeys>,
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// 이만큼 아무것도 오지 않으면 끊긴 것으로 본다. 받은 데까지는 남아 다음에 이어 받는다.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
const HASH_CHUNK: usize = 1 << 20;

fn client() -> &'static reqwest::Client {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(STALL_TIMEOUT)
            .build()
            .expect("model download client")
    });
    &CLIENT
}

impl ModelFile {
    pub fn path(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }

    fn part(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.part", self.file))
    }

    /// 다 받은 파일만 이 이름으로 있다. 내용은 받을 때 SHA-256 으로 확인했다.
    pub fn present(&self, dir: &Path) -> bool {
        std::fs::metadata(self.path(dir)).is_ok_and(|m| m.len() == self.bytes)
    }

    pub fn received(&self, dir: &Path) -> u64 {
        if self.present(dir) {
            return self.bytes;
        }
        std::fs::metadata(self.part(dir)).map_or(0, |m| m.len().min(self.bytes))
    }
}

impl ModelFiles {
    pub const fn total_bytes(&self) -> u64 {
        let (mut sum, mut i) = (0, 0);
        while i < self.files.len() {
            sum += self.files[i].bytes;
            i += 1;
        }
        sum
    }

    pub fn present(&self, dir: &Path) -> bool {
        self.files.iter().all(|f| f.present(dir))
    }

    pub fn received(&self, dir: &Path) -> u64 {
        self.files.iter().map(|f| f.received(dir)).sum()
    }

    /// 받을 때와 내용이 달라진 파일을 지운다. 지운 것이 있으면 참.
    pub fn remove_damaged(&self, dir: &Path) -> bool {
        let damaged = |f: &&&ModelFile| {
            let digest = sha256(&f.path(dir), f.bytes);
            f.path(dir).exists() && !digest.is_ok_and(|d| d.as_deref() == Some(f.sha256))
        };
        let removed = self
            .files
            .iter()
            .filter(damaged)
            .filter(|f| std::fs::remove_file(f.path(dir)).is_ok())
            .count();
        removed > 0
    }

    /// 없는 파일을 받는다. `progress` 는 받은 바이트(모든 파일을 합쳐)를 알린다.
    pub async fn download(
        &self,
        dir: &Path,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> AppResult<()> {
        for file in self.files {
            if file.present(dir) {
                continue;
            }
            let others: u64 = self
                .files
                .iter()
                .filter(|f| f.file != file.file)
                .map(|f| f.received(dir))
                .sum();
            self.fetch(file.url, file, dir, &|got| progress(others + got))
                .await?;
        }
        Ok(())
    }

    fn keyed(&self, e: AppError, pick: fn(&ErrorKeys) -> &'static str) -> AppError {
        match &self.keys {
            Some(k) => e.with_key(pick(k), Map::new()),
            None => e,
        }
    }

    fn offline(&self, e: impl std::fmt::Display) -> AppError {
        self.keyed(AppError::unavailable(e.to_string()), |k| k.download_failed)
    }

    fn unwritable(&self, e: std::io::Error) -> AppError {
        self.keyed(AppError::internal(e), |k| k.unwritable)
    }

    /// `<파일>.part` 에 이어 받고, 크기와 SHA-256 이 맞을 때만 제 이름으로 바꾼다.
    async fn fetch(
        &self,
        url: &str,
        file: &ModelFile,
        dir: &Path,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> AppResult<()> {
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|e| self.unwritable(e))?;
        let part = file.part(dir);
        let mut have = match tokio::fs::metadata(&part).await {
            Ok(m) if m.len() <= file.bytes => m.len(),
            _ => 0,
        };
        if have < file.bytes {
            let mut request = client().get(url);
            if have > 0 {
                request = request.header(RANGE, format!("bytes={have}-"));
            }
            let response = request.send().await.map_err(|e| self.offline(e))?;
            if response.status() != StatusCode::PARTIAL_CONTENT {
                have = 0;
            }
            let response = response.error_for_status().map_err(|e| self.offline(e))?;
            let mut out = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(have > 0)
                .truncate(have == 0)
                .open(&part)
                .await
                .map_err(|e| self.unwritable(e))?;
            let mut body = response.bytes_stream();
            while let Some(chunk) = body.next().await {
                let chunk = chunk.map_err(|e| self.offline(e))?;
                out.write_all(&chunk)
                    .await
                    .map_err(|e| self.unwritable(e))?;
                have += chunk.len() as u64;
                progress(have.min(file.bytes));
            }
            out.flush().await.map_err(|e| self.unwritable(e))?;
            if have < file.bytes {
                return Err(self.offline("the download ended early"));
            }
        }
        let (check, expected) = (part.clone(), file.bytes);
        let digest = tokio::task::spawn_blocking(move || sha256(&check, expected))
            .await
            .map_err(AppError::internal)?
            .map_err(|e| self.unwritable(e))?;
        if digest.as_deref() != Some(file.sha256) {
            tokio::fs::remove_file(&part)
                .await
                .map_err(|e| self.unwritable(e))?;
            return Err(self.keyed(
                AppError::unavailable(format!("{} failed its check", file.file)),
                |k| k.corrupt,
            ));
        }
        tokio::fs::rename(&part, file.path(dir))
            .await
            .map_err(|e| self.unwritable(e))
    }
}

/// 크기가 다르면 읽지 않고 `None`.
fn sha256(path: &Path, bytes: u64) -> std::io::Result<Option<String>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    if f.metadata()?.len() != bytes {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; HASH_CHUNK];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(Some(hex::encode(hash.finalize())));
        }
        hash.update(&buf[..n]);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use axum::Router;
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::routing::get;

    use super::*;

    const BODY: &[u8] = b"not a real model, only bytes to carry over the wire";
    const OTHER_SHA: &str = "cd0a8ac3f3d3ce4ab1d9c2a0ed6a8a2c5e7c5e2d8fd8c7f0e6d0f6a4a1f5b3c1";

    const KEYS: ErrorKeys = ErrorKeys {
        download_failed: "test.download_failed",
        unwritable: "test.unwritable",
        corrupt: "test.corrupt",
    };
    const SET: ModelFiles = ModelFiles {
        files: &[],
        keys: Some(KEYS),
    };

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    fn file(sha256: &'static str) -> ModelFile {
        ModelFile {
            file: "ggml-test.bin",
            url: "",
            bytes: BODY.len() as u64,
            sha256,
        }
    }

    fn set_of(f: &ModelFile) -> ModelFiles {
        let files: &'static [&'static ModelFile] =
            Box::leak(Box::new([&*Box::leak(Box::new(ModelFile {
                file: f.file,
                url: f.url,
                bytes: f.bytes,
                sha256: f.sha256,
            }))]));
        ModelFiles { files, keys: None }
    }

    fn body_sha() -> &'static str {
        let got = hex::encode(Sha256::digest(BODY));
        Box::leak(got.into_boxed_str())
    }

    /// 이어 받기를 받아 주는 서버. 받은 `Range` 를 적어 둔다.
    async fn server(ranges: Arc<Mutex<Vec<String>>>) -> String {
        let app = Router::new().route(
            "/ggml-test.bin",
            get(move |headers: HeaderMap| {
                let ranges = ranges.clone();
                async move {
                    let range = headers
                        .get(header::RANGE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default()
                        .to_string();
                    ranges.lock().unwrap().push(range.clone());
                    match range
                        .strip_prefix("bytes=")
                        .and_then(|r| r.strip_suffix('-'))
                    {
                        Some(from) => {
                            let from: usize = from.parse().unwrap();
                            (StatusCode::PARTIAL_CONTENT, BODY[from..].to_vec())
                        }
                        None => (StatusCode::OK, BODY.to_vec()),
                    }
                }
            }),
        );
        format!("{}/ggml-test.bin", serve(app).await)
    }

    #[tokio::test]
    async fn a_download_lands_under_its_name_only_after_the_check() {
        let dir = tempfile::tempdir().unwrap();
        let url = server(Arc::default()).await;
        let f = file(body_sha());
        let seen = AtomicU64::new(0);
        SET.fetch(&url, &f, dir.path(), &|n| seen.store(n, Ordering::SeqCst))
            .await
            .unwrap();
        assert!(f.present(dir.path()));
        assert!(!f.part(dir.path()).exists());
        assert_eq!(seen.load(Ordering::SeqCst), f.bytes);
        assert_eq!(std::fs::read(f.path(dir.path())).unwrap(), BODY);
    }

    #[tokio::test]
    async fn a_broken_download_is_picked_up_where_it_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let ranges = Arc::new(Mutex::new(vec![]));
        let url = server(ranges.clone()).await;
        let f = file(body_sha());
        std::fs::write(f.part(dir.path()), &BODY[..20]).unwrap();
        assert_eq!(f.received(dir.path()), 20);
        SET.fetch(&url, &f, dir.path(), &|_| {}).await.unwrap();
        assert_eq!(*ranges.lock().unwrap(), ["bytes=20-"]);
        assert_eq!(std::fs::read(f.path(dir.path())).unwrap(), BODY);
    }

    #[tokio::test]
    async fn a_file_that_fails_the_check_is_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let url = server(Arc::default()).await;
        let f = file(OTHER_SHA);
        let e = SET.fetch(&url, &f, dir.path(), &|_| {}).await.unwrap_err();
        assert_eq!(e.key(), Some("test.corrupt"));
        assert!(!f.present(dir.path()) && !f.part(dir.path()).exists());
    }

    #[tokio::test]
    async fn a_download_that_ends_early_keeps_what_it_got() {
        let dir = tempfile::tempdir().unwrap();
        let url = server(Arc::default()).await;
        let longer = ModelFile {
            bytes: BODY.len() as u64 + 1,
            ..file(body_sha())
        };
        let e = SET
            .fetch(&url, &longer, dir.path(), &|_| {})
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("test.download_failed"));
        assert!(!longer.present(dir.path()));
        assert_eq!(longer.received(dir.path()), BODY.len() as u64);
    }

    #[test]
    fn a_file_changed_after_the_download_is_removed_so_it_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let f = file(body_sha());
        assert!(!set_of(&f).remove_damaged(dir.path()));
        std::fs::write(f.path(dir.path()), BODY).unwrap();
        assert!(!set_of(&f).remove_damaged(dir.path()));
        assert!(f.present(dir.path()));
        let mut changed = BODY.to_vec();
        changed[0] ^= 1;
        std::fs::write(f.path(dir.path()), changed).unwrap();
        assert!(f.present(dir.path()));
        assert!(set_of(&f).remove_damaged(dir.path()));
        assert!(!f.present(dir.path()));
    }

    #[tokio::test]
    async fn a_server_that_cannot_be_reached_is_a_download_error() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("{}/missing", serve(Router::new()).await);
        let e = SET
            .fetch(&url, &file(body_sha()), dir.path(), &|_| {})
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("test.download_failed"));
        assert!(!file(body_sha()).present(dir.path()));
    }
}
