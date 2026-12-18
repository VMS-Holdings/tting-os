//! 시험용 가짜 세션 엔진. 보낸 글 · 다시 띄우기를 기록하고 실제 프로세스는 띄우지 않는다.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use serde_json::Value;
use tting_os_base::AppResult;

use crate::Driver;

#[derive(Default)]
pub struct FakeDriver {
    pub sends: Mutex<Vec<(String, String)>>,
    pub files: Mutex<Vec<String>>,
    pub restarts: Mutex<Vec<(String, Option<String>)>>,
    pub handoffs: Mutex<Vec<(String, String)>>,
    pub busy: AtomicBool,
}

#[async_trait]
impl Driver for FakeDriver {
    async fn send_with(
        &self,
        session: &str,
        text: &str,
        _meta: Value,
        files: &[String],
    ) -> AppResult<()> {
        self.files
            .lock()
            .expect("files lock")
            .extend_from_slice(files);
        self.sends
            .lock()
            .expect("sends lock")
            .push((session.into(), text.into()));
        Ok(())
    }
    fn stop(&self, _session: &str) -> bool {
        true
    }
    fn is_busy(&self, _session: &str) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    async fn restart(&self, session: &str, message: Option<&str>) -> AppResult<bool> {
        self.restarts
            .lock()
            .expect("restarts lock")
            .push((session.into(), message.map(String::from)));
        Ok(self.is_busy(session))
    }
    async fn handoff(&self, session: &str, model: &str) -> AppResult<()> {
        self.handoffs
            .lock()
            .expect("handoffs lock")
            .push((session.into(), model.into()));
        Ok(())
    }
}
