//! 받아쓰기 모델 파일. `<home>/models/whisper/` 에 두고, 없으면 Hugging Face 에서 받는다.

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

pub(crate) struct ModelFile {
    pub(crate) file: &'static str,
    url: &'static str,
    pub(crate) bytes: u64,
    sha256: &'static str,
}

pub(crate) const NAME: &str = "large-v3-turbo-q5_0";

/// 말을 글로 바꾸는 모델. M3 Pro 에서 `say` 로 만든 한국어 명령 100개로 견주어 골랐다:
/// small 은 글자 오류 6%(소음을 섞으면 18%) · 한 마디 0.2초, 이 모델은 3%(7%) · 0.7초.
pub(crate) const WHISPER: ModelFile = ModelFile {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
    bytes: 574_041_195,
    sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
};

/// 소리에 사람 말이 있는지 가리는 모델 (Silero VAD). Whisper 는 소음만 줘도 글을 지어낸다.
pub(crate) const SPEECH: ModelFile = ModelFile {
    file: "ggml-silero-v6.2.0.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin",
    bytes: 885_098,
    sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
};

const FILES: [&ModelFile; 2] = [&SPEECH, &WHISPER];
pub(crate) const TOTAL_BYTES: u64 = SPEECH.bytes + WHISPER.bytes;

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
    pub(crate) fn path(&self, dir: &Path) -> PathBuf {
        dir.join(self.file)
    }

    fn part(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.part", self.file))
    }

    /// 다 받은 파일만 이 이름으로 있다. 내용은 받을 때 SHA-256 으로 확인했다.
    fn present(&self, dir: &Path) -> bool {
        std::fs::metadata(self.path(dir)).is_ok_and(|m| m.len() == self.bytes)
    }

    fn received(&self, dir: &Path) -> u64 {
        if self.present(dir) {
            return self.bytes;
        }
        std::fs::metadata(self.part(dir)).map_or(0, |m| m.len().min(self.bytes))
    }
}

pub(crate) fn present(dir: &Path) -> bool {
    FILES.iter().all(|f| f.present(dir))
}

pub(crate) fn received(dir: &Path) -> u64 {
    FILES.iter().map(|f| f.received(dir)).sum()
}

/// 받을 때와 내용이 달라진 파일을 지운다. 지운 것이 있으면 참.
pub(crate) fn remove_damaged(dir: &Path) -> bool {
    remove_damaged_of(&FILES, dir)
}

fn remove_damaged_of(files: &[&ModelFile], dir: &Path) -> bool {
    let damaged = |f: &&&ModelFile| {
        let digest = sha256(&f.path(dir), f.bytes);
        f.path(dir).exists() && !digest.is_ok_and(|d| d.as_deref() == Some(f.sha256))
    };
    let removed = files
        .iter()
        .filter(damaged)
        .filter(|f| std::fs::remove_file(f.path(dir)).is_ok())
        .count();
    removed > 0
}

/// 없는 파일을 받는다. `progress` 는 받은 바이트(모든 파일을 합쳐)를 알린다.
pub(crate) async fn download(dir: &Path, progress: &(dyn Fn(u64) + Send + Sync)) -> AppResult<()> {
    for file in FILES {
        if file.present(dir) {
            continue;
        }
        let others: u64 = FILES
            .iter()
            .filter(|f| f.file != file.file)
            .map(|f| f.received(dir))
            .sum();
        fetch(file.url, file, dir, &|got| progress(others + got)).await?;
    }
    Ok(())
}

fn offline(e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(e.to_string()).with_key("voice.error.download_failed", Map::new())
}

fn unwritable(e: std::io::Error) -> AppError {
    AppError::internal(e).with_key("voice.error.model_unwritable", Map::new())
}

/// `<파일>.part` 에 이어 받고, 크기와 SHA-256 이 맞을 때만 제 이름으로 바꾼다.
async fn fetch(
    url: &str,
    file: &ModelFile,
    dir: &Path,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> AppResult<()> {
    tokio::fs::create_dir_all(dir).await.map_err(unwritable)?;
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
        let response = request.send().await.map_err(offline)?;
        if response.status() != StatusCode::PARTIAL_CONTENT {
            have = 0;
        }
        let response = response.error_for_status().map_err(offline)?;
        let mut out = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(&part)
            .await
            .map_err(unwritable)?;
        let mut body = response.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(offline)?;
            out.write_all(&chunk).await.map_err(unwritable)?;
            have += chunk.len() as u64;
            progress(have.min(file.bytes));
        }
        out.flush().await.map_err(unwritable)?;
        if have < file.bytes {
            return Err(offline("the download ended early"));
        }
    }
    let (check, expected) = (part.clone(), file.bytes);
    let digest = tokio::task::spawn_blocking(move || sha256(&check, expected))
        .await
        .map_err(AppError::internal)?
        .map_err(unwritable)?;
    if digest.as_deref() != Some(file.sha256) {
        tokio::fs::remove_file(&part).await.map_err(unwritable)?;
        return Err(
            AppError::unavailable(format!("{} failed its check", file.file))
                .with_key("voice.error.model_corrupt", Map::new()),
        );
    }
    tokio::fs::rename(&part, file.path(dir))
        .await
        .map_err(unwritable)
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

    fn file(sha256: &'static str) -> ModelFile {
        ModelFile {
            file: "ggml-test.bin",
            url: "",
            bytes: BODY.len() as u64,
            sha256,
        }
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
        format!(
            "{}/ggml-test.bin",
            tting_task_manager_testkit::serve(app).await
        )
    }

    #[tokio::test]
    async fn a_download_lands_under_its_name_only_after_the_check() {
        let dir = tempfile::tempdir().unwrap();
        let url = server(Arc::default()).await;
        let f = file(body_sha());
        let seen = AtomicU64::new(0);
        fetch(&url, &f, dir.path(), &|n| seen.store(n, Ordering::SeqCst))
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
        fetch(&url, &f, dir.path(), &|_| {}).await.unwrap();
        assert_eq!(*ranges.lock().unwrap(), ["bytes=20-"]);
        assert_eq!(std::fs::read(f.path(dir.path())).unwrap(), BODY);
    }

    #[tokio::test]
    async fn a_file_that_fails_the_check_is_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let url = server(Arc::default()).await;
        let f = file(OTHER_SHA);
        let e = fetch(&url, &f, dir.path(), &|_| {}).await.unwrap_err();
        assert_eq!(e.key(), Some("voice.error.model_corrupt"));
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
        let e = fetch(&url, &longer, dir.path(), &|_| {}).await.unwrap_err();
        assert_eq!(e.key(), Some("voice.error.download_failed"));
        assert!(!longer.present(dir.path()));
        assert_eq!(longer.received(dir.path()), BODY.len() as u64);
    }

    #[test]
    fn a_file_changed_after_the_download_is_removed_so_it_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let f = file(body_sha());
        assert!(!remove_damaged_of(&[&f], dir.path()));
        std::fs::write(f.path(dir.path()), BODY).unwrap();
        assert!(!remove_damaged_of(&[&f], dir.path()));
        assert!(f.present(dir.path()));
        let mut changed = BODY.to_vec();
        changed[0] ^= 1;
        std::fs::write(f.path(dir.path()), changed).unwrap();
        assert!(f.present(dir.path()));
        assert!(remove_damaged_of(&[&f], dir.path()));
        assert!(!f.present(dir.path()));
    }

    #[tokio::test]
    async fn a_server_that_cannot_be_reached_is_a_download_error() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!(
            "{}/missing",
            tting_task_manager_testkit::serve(Router::new()).await
        );
        let e = fetch(&url, &file(body_sha()), dir.path(), &|_| {})
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("voice.error.download_failed"));
        assert!(!present(dir.path()));
    }
}
