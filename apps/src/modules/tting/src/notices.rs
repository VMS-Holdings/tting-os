//! tting 알림을 5분마다 읽어 알림 종에 남기고, 설정에서 켠 종류의 알림과 읽은 것을 tting 에 알린다.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::sync::mpsc;
use tting_os_accounts::store::{self, Owner};
use tting_os_base::text::clip_line;
use tting_os_base::{AppError, AppResult};
use tting_os_mcp::{Body, Exchange};
use tting_os_runtime::Ctx;
use tting_os_server_kit::{ReceivedNotice, ServerEvent};

use crate::live::{LiveTting, account_error, contract, unavailable};
use crate::{ACCOUNT, adapter, paths, signed_out};

/// 벽시계로 재므로 잠자기에서 깨면 이 안에 다시 읽는다.
const TICK: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_secs(5 * 60);
const POLL_RETRY: Duration = Duration::from_secs(60);
const PAGE: usize = 50;
const MAX_PAGES: usize = 10;
/// 오래 꺼 둔 앱을 켤 때 밀린 알림을 쏟지 않는다. 나머지는 알림 종에만 남는다.
const SHOWN_AT_ONCE: usize = 5;
const TITLE_MAX: usize = 120;
const BODY_MAX: usize = 300;
/// 서버 한도 300자에서 말줄임표 하나를 뺐다.
const TEXT_MAX: usize = 299;
const RETRY_AFTER: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(20)];
const QUEUE: usize = 512;
const ID_PREFIX: &str = "tting:";
const CURSOR_FILE: &str = "tting-notices.json";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    items: Vec<Received>,
    next_cursor: Option<String>,
    latest_cursor: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Received {
    id: String,
    title: String,
    body: Option<String>,
    #[serde(default)]
    quiet: bool,
    created_at: String,
}

/// 어디까지 읽었나. 다른 사람 · 다른 서버의 것이면 쓰지 않는다.
#[derive(Serialize, Deserialize)]
struct Cursor {
    api_url: String,
    account: String,
    after: String,
}

enum Job {
    Tell(Value),
    Read(String),
}

pub type NextPoll = Mutex<Option<(String, SystemTime)>>;

pub fn spawn_loops(ctx: Arc<Ctx>) {
    tokio::spawn(relay(ctx.clone(), ctx.events.subscribe()));
    let next = Arc::new(NextPoll::default());
    tting_os_runtime::every("tting.notices", TICK, move || {
        let (ctx, next) = (ctx.clone(), next.clone());
        async move { tick(&ctx, &next).await }
    });
}

fn cursor_file(ctx: &Ctx) -> PathBuf {
    ctx.paths.data_dir().join(CURSOR_FILE)
}

pub(crate) fn forget(ctx: &Ctx) {
    if let Err(e) = std::fs::remove_file(cursor_file(ctx))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "tting notice cursor not removed");
    }
}

/// 로그인한 사람. 로그인하지 않았거나 다시 로그인해야 하면 `None`.
async fn who(ctx: &Ctx) -> AppResult<Option<String>> {
    match store::load_bundle(ctx.secrets.as_ref(), &Owner::account(ACCOUNT)).await? {
        None => {
            forget(ctx);
            Ok(None)
        }
        Some(b) if b.needs_reauth => Ok(None),
        Some(_) => Ok(Some(crate::identity(&ctx.config()).0.unwrap_or_default())),
    }
}

fn due(next: SystemTime, now: SystemTime) -> bool {
    next.duration_since(now)
        .map_or(true, |left| left > POLL_EVERY)
}

pub async fn tick(ctx: &Arc<Ctx>, next: &NextPoll) -> AppResult<()> {
    let Some(account) = who(ctx).await? else {
        *next.lock().expect("next poll lock") = None;
        return Ok(());
    };
    let waiting = matches!(&*next.lock().expect("next poll lock"), Some((a, at)) if *a == account && !due(*at, SystemTime::now()));
    if waiting {
        return Ok(());
    }
    let res = poll(ctx, &account).await;
    let wait = if res.is_ok() { POLL_EVERY } else { POLL_RETRY };
    *next.lock().expect("next poll lock") = Some((account, SystemTime::now() + wait));
    res
}

async fn poll(ctx: &Arc<Ctx>, account: &str) -> AppResult<()> {
    let t = adapter(ctx);
    let file = cursor_file(ctx);
    let saved = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| serde_json::from_str::<Cursor>(&s).ok())
        .filter(|c| c.account == account && c.api_url == t.api_url)
        .map(|c| c.after);
    let mut after = saved.clone();
    let mut items = Vec::new();
    let mut res = Ok(());
    for _ in 0..MAX_PAGES {
        let page = match t.notifications(after.as_deref()).await {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                res = Err(e);
                break;
            }
        };
        items.extend(page.items);
        let last = page.next_cursor.is_none();
        after = Some(page.next_cursor.unwrap_or(page.latest_cursor));
        if last {
            break;
        }
    }
    let backlog = items.len().saturating_sub(SHOWN_AT_ONCE);
    for (i, n) in items.iter().enumerate() {
        receive(ctx, n, n.quiet || i < backlog);
    }
    if let Some(after) = after.filter(|a| saved.as_ref() != Some(a)) {
        let c = Cursor {
            api_url: t.api_url,
            account: account.to_string(),
            after,
        };
        let text = serde_json::to_string(&c).map_err(AppError::internal)?;
        std::fs::create_dir_all(ctx.paths.data_dir()).map_err(AppError::internal)?;
        std::fs::write(&file, text).map_err(AppError::internal)?;
    }
    res
}

fn receive(ctx: &Ctx, n: &Received, quiet: bool) {
    let body = clip_line(n.body.as_deref().unwrap_or_default(), BODY_MAX);
    let key = if body.is_empty() {
        "server.notice.tting_title"
    } else {
        "server.notice.tting_message"
    };
    ctx.events.notice_received(&ReceivedNotice {
        id: &format!("{ID_PREFIX}{}", n.id),
        key,
        vars: json!({"title": clip_line(&n.title, TITLE_MAX), "body": body}),
        route: json!({"url": paths::WEB_NOTIFICATIONS}),
        at: &n.created_at,
        quiet,
    });
}

async fn relay(ctx: Arc<Ctx>, mut bus: Receiver<ServerEvent>) {
    let (tx, mut rx) = mpsc::channel::<Job>(QUEUE);
    let sender = ctx.clone();
    tokio::spawn(async move {
        while let Some(job) = rx.recv().await {
            deliver(&adapter(&sender), job).await;
        }
    });
    loop {
        let jobs = match bus.recv().await {
            Ok(e) => jobs(&ctx, &e),
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        for job in jobs {
            if tx.try_send(job).is_err() {
                tracing::debug!("too many notices waiting for tting; one dropped");
            }
        }
    }
}

fn jobs(ctx: &Ctx, e: &ServerEvent) -> Vec<Job> {
    let d = &e.data;
    match e.kind.as_str() {
        "notice" if d["tting"] == true => vec![Job::Tell(tell(ctx, d))],
        "changed" if d["scope"] == "notices" => d["read"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str()?.strip_prefix(ID_PREFIX))
            .map(|id| Job::Read(id.to_string()))
            .collect(),
        _ => vec![],
    }
}

fn tell(ctx: &Ctx, d: &Value) -> Value {
    let kind = d["kind"].as_str().unwrap_or_default().to_uppercase();
    let mut body = json!({"noticeId": d["id"], "kind": kind});
    if ctx.config().notifications.tting_text {
        let vars = d["vars"].as_object().cloned().unwrap_or_default();
        let text = ctx.t(
            d["key"].as_str().unwrap_or_default(),
            &vars.into_iter().collect(),
        );
        body["text"] = json!(tting_os_scrub::scrubbed_line(&text, TEXT_MAX));
    }
    body
}

/// 닿지 않거나 서버 오류면 몇 번 다시 해 보고 버린다.
async fn deliver(t: &LiveTting, job: Job) {
    let (path, body) = match job {
        Job::Tell(v) => (paths::NOTIFICATIONS.to_string(), Some(Body::Json(v))),
        Job::Read(id) => (paths::notification_read(&id), None),
    };
    for wait in RETRY_AFTER.map(Some).into_iter().chain([None]) {
        let why = match t.notice_call("POST", &path, &[], body.clone()).await {
            Ok(r) if r.status >= 500 => r.status.to_string(),
            Ok(r) => {
                if !r.ok() {
                    tracing::debug!(path, status = r.status, "tting did not take a notice");
                }
                return;
            }
            Err(AppError::Forbidden(_)) => return,
            Err(e) => e.to_string(),
        };
        match wait {
            Some(d) => tokio::time::sleep(d).await,
            None => tracing::debug!(path, why, "notice not delivered to tting"),
        }
    }
}

impl LiveTting {
    /// 401 이면 토큰을 한 번 갱신해 다시 부르고, 그래도 401 이면 다시 로그인하게 한다.
    async fn notice_call(
        &self,
        method: &str,
        path: &str,
        params: &[(&str, String)],
        body: Option<Body>,
    ) -> AppResult<Exchange> {
        let url = self.url(path, params)?;
        let call = async |token: &str| {
            let headers = [
                ("Accept".to_string(), "application/json".to_string()),
                ("Authorization".to_string(), format!("Bearer {token}")),
            ];
            self.http
                .exchange(method, url.as_str(), &headers, body.clone())
                .await
                .map_err(unavailable)
        };
        let token = self.token().await?;
        let r = call(&token).await?;
        if r.status != 401 {
            return Ok(r);
        }
        let renewed = self.tokens.renew(ACCOUNT, &token).await;
        let token = renewed.map_err(account_error)?;
        let r = call(&token).await?;
        if r.status != 401 {
            return Ok(r);
        }
        self.tokens.expire(ACCOUNT, &token).await?;
        Err(signed_out())
    }

    /// 다음 차례까지 기다릴 답이면 `None`: 끊긴 로그인, 정지된 계정(403), 이 경로를 모르는 옛 서버(404), 너무 잦은 호출(429).
    async fn notifications(&self, after: Option<&str>) -> AppResult<Option<Page>> {
        let path = paths::NOTIFICATIONS;
        let mut params = vec![("limit", PAGE.to_string())];
        params.extend(after.map(|a| ("after", a.to_string())));
        let r = match self.notice_call("GET", path, &params, None).await {
            Err(AppError::Forbidden(_)) => return Ok(None),
            r => r?,
        };
        if matches!(r.status, 403 | 404 | 429) {
            tracing::debug!(status = r.status, "tting notices not available");
            return Ok(None);
        }
        if !r.ok() {
            return Err(unavailable(format!("{path} {}", r.status)));
        }
        let page = serde_json::from_str(&r.body).map_err(|e| contract(path, e))?;
        Ok(Some(page))
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use tting_os_accounts::client::{Tokens, not_connected};
    use tting_os_mcp::fake::FakeHttp;

    use super::*;

    #[test]
    fn polls_by_the_wall_clock() {
        let now = SystemTime::now();
        let next = now + POLL_EVERY;
        assert!(!due(next, now));
        assert!(!due(next, now + POLL_EVERY - Duration::from_secs(1)));
        assert!(due(next, now + POLL_EVERY + Duration::from_secs(1)));
        assert!(due(next, now + Duration::from_secs(8 * 3600)), "잠자기");
        assert!(due(next, now - Duration::from_secs(3600)), "시계를 뒤로");
    }

    struct SignedIn(bool);

    #[async_trait]
    impl Tokens for SignedIn {
        async fn access_token(&self, account: &str, _: Option<&str>) -> AppResult<String> {
            match self.0 {
                true => Ok("at-1".into()),
                false => Err(not_connected(account)),
            }
        }
    }

    /// 서버가 `status` 로만 답할 때 알림 하나를 보내느라 부른 횟수.
    async fn tries(status: u16, signed_in: bool) -> usize {
        let answer = json!({"__status": status, "__body": "{}"});
        let http = Arc::new(FakeHttp::default().route("POST", "/v1/os/notifications", answer));
        let t = LiveTting {
            api_url: "https://api.test".into(),
            mcp_url: "https://mcp.test/mcp".into(),
            http: http.clone(),
            tokens: Arc::new(SignedIn(signed_in)),
        };
        deliver(&t, Job::Tell(json!({"noticeId": "n", "kind": "RESULT"}))).await;
        let calls = http.calls.lock().unwrap();
        calls.len()
    }

    #[tokio::test(start_paused = true)]
    async fn sending_gives_up_after_a_few_tries() {
        assert_eq!(tries(502, true).await, 3);
        for status in [200, 400, 403, 404, 429] {
            assert_eq!(tries(status, true).await, 1, "{status}");
        }
        assert_eq!(tries(200, false).await, 0, "로그인하지 않았다");
    }
}
