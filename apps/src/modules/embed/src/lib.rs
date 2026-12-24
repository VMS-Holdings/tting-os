//! 앱 안에서 도는 임베딩 모델. 글을 밖으로 보내지 않고 뜻이 가까운 것을 찾는 벡터를 만든다.
//! 모델 파일(214MB)은 처음 켤 때 한 번 받는다.

mod engine;
mod model;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};

use crate::engine::Engine;
use crate::model::FILES;

/// 벡터에 붙는 모델 이름. 바뀌면 색인을 다시 만든다.
pub const MODEL: &str = model::NAME;
pub const DIM: usize = engine::HIDDEN;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Missing,
    Downloading,
    Ready,
    /// 받다가 끊겼다. 받은 데까지는 남아 다음에 이어 받는다.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Status {
    pub state: State,
    pub received: u64,
    pub total: u64,
}

struct Inner {
    dir: PathBuf,
    engine: Mutex<Option<Arc<Engine>>>,
    downloading: AtomicBool,
    failed: AtomicBool,
}

/// 모델 폴더 하나에 하나. 같은 폴더를 다시 열면 같은 것을 돌려준다.
#[derive(Clone)]
pub struct Local(Arc<Inner>);

static ALL: OnceLock<Mutex<Vec<Local>>> = OnceLock::new();

impl Local {
    pub fn at(dir: &Path) -> Self {
        let mut all = ALL
            .get_or_init(Default::default)
            .lock()
            .expect("embedding models lock");
        if let Some(found) = all.iter().find(|l| l.0.dir == dir) {
            return found.clone();
        }
        let local = Self(Arc::new(Inner {
            dir: dir.to_path_buf(),
            engine: Mutex::new(None),
            downloading: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        }));
        all.push(local.clone());
        local
    }

    pub fn present(&self) -> bool {
        FILES.present(&self.0.dir)
    }

    pub fn status(&self) -> Status {
        let state = if self.present() {
            State::Ready
        } else if self.0.downloading.load(Ordering::SeqCst) {
            State::Downloading
        } else if self.0.failed.load(Ordering::SeqCst) {
            State::Failed
        } else {
            State::Missing
        };
        Status {
            state,
            received: FILES.received(&self.0.dir),
            total: FILES.total_bytes(),
        }
    }

    /// 모델이 없으면 뒤에서 받기 시작하고, 다 받으면 `ready` 를 부른다. 이미 있거나 받는 중이면 아무것도 하지 않는다.
    pub fn fetch(&self, ready: impl FnOnce() + Send + 'static) {
        if self.present() || self.0.downloading.swap(true, Ordering::SeqCst) {
            return;
        }
        self.0.failed.store(false, Ordering::SeqCst);
        let local = self.clone();
        tokio::spawn(async move {
            let result = FILES.download(&local.0.dir, &|_| {}).await;
            local.0.downloading.store(false, Ordering::SeqCst);
            match result {
                Ok(()) => ready(),
                Err(e) => {
                    local.0.failed.store(true, Ordering::SeqCst);
                    tracing::warn!(error = %e, "embedding model download failed");
                }
            }
        });
    }

    fn engine_slot(&self) -> MutexGuard<'_, Option<Arc<Engine>>> {
        self.0.engine.lock().expect("embedding engine lock")
    }

    /// 처음 부를 때 모델을 읽는다. 파일이 깨져 못 읽으면 지워서 다음에 다시 받게 한다.
    fn engine(&self) -> AppResult<Arc<Engine>> {
        let mut slot = self.engine_slot();
        if let Some(e) = slot.as_ref() {
            return Ok(e.clone());
        }
        if !self.present() {
            return Err(AppError::unavailable(
                "the embedding model is not downloaded",
            ));
        }
        match Engine::load(&self.0.dir) {
            Ok(e) => Ok(slot.insert(Arc::new(e)).clone()),
            Err(e) => {
                if FILES.remove_damaged(&self.0.dir) {
                    tracing::warn!(error = %e, "embedding model files were damaged and removed");
                }
                Err(e)
            }
        }
    }

    /// 글마다 [`DIM`] 차원, 길이 1인 벡터.
    pub async fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        let (local, texts) = (self.clone(), texts.to_vec());
        tokio::task::spawn_blocking(move || {
            let engine = local.engine()?;
            texts.iter().map(|t| engine.embed(t)).collect()
        })
        .await
        .map_err(AppError::internal)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn without_the_model_it_says_so_and_embeds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let local = Local::at(dir.path());
        assert_eq!(
            local.status(),
            Status {
                state: State::Missing,
                received: 0,
                total: 223_081_614
            }
        );
        let e = local.embed(&["ping".into()]).await.unwrap_err();
        assert!(e.to_string().contains("not downloaded"), "{e}");
        assert!(Arc::ptr_eq(&local.0, &Local::at(dir.path()).0));
    }

    /// 받아 둔 모델이 있을 때만 돈다: `TTING_TASK_MANAGER_EMBED_MODEL=<폴더> cargo test -p tting-task-manager-embed -- --ignored`
    #[tokio::test]
    #[ignore = "needs the downloaded model"]
    async fn near_meanings_land_near_each_other() {
        let dir = std::env::var("TTING_TASK_MANAGER_EMBED_MODEL").unwrap();
        let local = Local::at(Path::new(&dir));
        let texts: Vec<String> = [
            "AI 비서는 Ctrl 을 두 번 눌러 부른다.",
            "how do I summon the assistant with the keyboard",
            "청구 마감은 매일 D+2 에 한다.",
        ]
        .map(String::from)
        .to_vec();
        let v = local.embed(&texts).await.unwrap();
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        assert_eq!(v[0].len(), DIM);
        assert!((dot(&v[0], &v[0]) - 1.0).abs() < 1e-3);
        assert!(
            dot(&v[0], &v[1]) > dot(&v[2], &v[1]) + 0.1,
            "{} {}",
            dot(&v[0], &v[1]),
            dot(&v[2], &v[1])
        );
        let long = "지식 ".repeat(3000);
        assert_eq!(local.embed(&[long]).await.unwrap()[0].len(), DIM);
    }
}
