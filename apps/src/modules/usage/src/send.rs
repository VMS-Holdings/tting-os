//! 모은 이벤트를 tting.ai 로 보낸다. 저장소가 공개라 GA4 비밀값을 앱에 넣지 않고, 서버가 GA4 로 넘긴다.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::json;
use tokio::time::Instant;
use tting_task_manager_runtime::Ctx;

use crate::log::{Event, Log};

/// GA4 가 한 번에 받는 수.
const BATCH: usize = 25;
const TIMEOUT: Duration = Duration::from_secs(10);
const RETRY_MIN: Duration = Duration::from_secs(60);
const RETRY_MAX: Duration = Duration::from_secs(60 * 60);
/// 「공개」를 고른 뒤 만든 무작위 값. 계정 · 불만 신고의 기기 값과 잇지 않는다.
const ID_FILE: &str = "usage-id";

static CLIENT: LazyLock<reqwest::Client> =
    LazyLock::new(|| tting_task_manager_server_kit::http_client(TIMEOUT));

enum Outcome {
    Sent,
    /// 다시 보내도 받지 않는다.
    Refused(StatusCode),
    Later(String),
}

#[derive(Default)]
pub(crate) struct Sender {
    retry: Option<(Instant, Duration)>,
}

impl Sender {
    pub async fn send(&mut self, ctx: &Ctx, log: &Mutex<Log>) {
        if self.retry.is_some_and(|(at, _)| Instant::now() < at) {
            return;
        }
        loop {
            let batch = log.lock().expect("usage log lock").batch(BATCH);
            if batch.is_empty() {
                return;
            }
            let id = match client_id(ctx) {
                Ok(id) => id,
                Err(e) => return tracing::warn!(error = %e, "usage id not saved"),
            };
            match post(ctx, &id, &batch).await {
                Outcome::Sent => self.retry = None,
                Outcome::Refused(status) => {
                    tracing::warn!(%status, events = batch.len(), "usage events refused")
                }
                Outcome::Later(why) => {
                    let wait = self
                        .retry
                        .map_or(RETRY_MIN, |(_, w)| (w * 2).min(RETRY_MAX));
                    self.retry = Some((Instant::now() + wait, wait));
                    return tracing::debug!(%why, ?wait, "usage events kept for later");
                }
            }
            log.lock().expect("usage log lock").sent(&batch);
        }
    }

    /// 다시 공개하면 새 값으로 시작한다.
    pub fn forget(&mut self, ctx: &Ctx) {
        self.retry = None;
        let file = id_file(ctx);
        if file.exists()
            && let Err(e) = std::fs::remove_file(&file)
        {
            tracing::warn!(error = %e, "usage id not removed");
        }
    }
}

fn id_file(ctx: &Ctx) -> PathBuf {
    ctx.paths.data_dir().join(ID_FILE)
}

fn client_id(ctx: &Ctx) -> std::io::Result<String> {
    let file = id_file(ctx);
    if let Ok(saved) = std::fs::read_to_string(&file)
        && !saved.trim().is_empty()
    {
        return Ok(saved.trim().to_string());
    }
    let id = tting_task_manager_base::ids::new_uuid();
    std::fs::create_dir_all(ctx.paths.data_dir())?;
    std::fs::write(&file, &id)?;
    Ok(id)
}

async fn post(ctx: &Ctx, client_id: &str, batch: &[Event]) -> Outcome {
    let base = ctx.config().tting.api_url;
    let body = json!({
        "clientId": client_id,
        "sessionId": batch[0].session,
        "app": {"version": tting_task_manager_base::VERSION, "os": std::env::consts::OS},
        "language": ctx.lang(),
        "events": batch,
    });
    let url = format!("{}/v1/task-manager/events", base.trim_end_matches('/'));
    match CLIENT.post(url).json(&body).send().await {
        Err(e) => Outcome::Later(e.without_url().to_string()),
        Ok(r) => match r.status() {
            s if s.is_success() => Outcome::Sent,
            StatusCode::TOO_MANY_REQUESTS | StatusCode::REQUEST_TIMEOUT => {
                Outcome::Later(r.status().to_string())
            }
            s if s.is_client_error() => Outcome::Refused(s),
            s => Outcome::Later(s.to_string()),
        },
    }
}
