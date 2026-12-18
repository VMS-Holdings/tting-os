//! tting 알림을 5분마다 읽어 알림 종에 남기고, 설정에서 켠 종류의 알림과 읽은 것을 tting 에 알린다.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, SecondsFormat, Utc};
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
const SEEN_FILE: &str = "tting-notices.json";
/// 이 일에 필요한 스코프(`mcp:write`)가 없는 옛 로그인에 서버가 403 과 함께 주는 코드.
const SCOPE_FORBIDDEN: &str = "OAUTH_SCOPE_FORBIDDEN";

/// 새것부터 (생긴 시각, id) 내림차순. `nextCursor` 는 더 오래된 쪽이다.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    items: Vec<Received>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Received {
    id: String,
    title: String,
    body: Option<String>,
    #[serde(default)]
    read_at: Option<String>,
    #[serde(default)]
    push_suppressed: bool,
    created_at: DateTime<Utc>,
}

impl Received {
    /// 서버가 푸시를 막았거나 이미 읽은 것은 알림 종에만 남긴다.
    fn quiet(&self) -> bool {
        self.push_suppressed || self.read_at.is_some()
    }
}

/// 본 것 가운데 가장 새것의 시각과, 그 시각에 생긴 알림의 id.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Marker {
    at: DateTime<Utc>,
    ids: Vec<String>,
}

/// 어디까지 보았나. 다른 사람 · 다른 서버의 것이나 `marker` 가 없는 옛 모양이면 쓰지 않는다.
#[derive(Serialize, Deserialize)]
struct Seen {
    api_url: String,
    account: String,
    /// 받은 알림이 하나도 없었으면 `null`.
    #[serde(deserialize_with = "Option::deserialize")]
    marker: Option<Marker>,
}

/// 표시보다 새것인가. 표시가 없으면 모두 새것이다.
fn newer(mark: Option<&Marker>, n: &Received) -> bool {
    mark.is_none_or(|m| n.created_at > m.at || (n.created_at == m.at && !m.ids.contains(&n.id)))
}

/// 새로 받은 것(새것부터)의 맨 앞으로 옮긴 표시. 받은 것이 없으면 그대로다.
fn moved(old: Option<Marker>, fresh: &[Received]) -> Option<Marker> {
    let Some(top) = fresh.first() else {
        return old;
    };
    let at = top.created_at;
    let mut ids = old
        .filter(|m| m.at == at)
        .map(|m| m.ids)
        .unwrap_or_default();
    for n in fresh.iter().filter(|n| n.created_at == at) {
        if !ids.contains(&n.id) {
            ids.push(n.id.clone());
        }
    }
    Some(Marker { at, ids })
}

/// 한 번 읽은 결과.
struct Walk {
    /// 표시보다 새것. 새것부터.
    fresh: Vec<Received>,
    /// 서버가 한 쪽이라도 답했나.
    answered: bool,
    /// 표시에 닿았거나 더 읽을 쪽이 없거나 쪽 수 한도까지 읽었다. 거짓이면 도중에 멈춰 표시와 `fresh` 사이가 비어 있다.
    complete: bool,
    /// 도중에 난 오류.
    res: AppResult<()>,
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

fn seen_file(ctx: &Ctx) -> PathBuf {
    ctx.paths.data_dir().join(SEEN_FILE)
}

pub(crate) fn forget(ctx: &Ctx) {
    if let Err(e) = std::fs::remove_file(seen_file(ctx))
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "tting notice marker not removed");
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

/// 이 로그인의 첫 회차는 지금 자리만 적고 아무것도 띄우지 않는다. 그 뒤로는 표시보다 새것을 오래된 것부터 띄운다.
async fn poll(ctx: &Arc<Ctx>, account: &str) -> AppResult<()> {
    let t = adapter(ctx);
    let file = seen_file(ctx);
    let saved = std::fs::read_to_string(&file)
        .ok()
        .and_then(|s| serde_json::from_str::<Seen>(&s).ok())
        .filter(|c| c.account == account && c.api_url == t.api_url)
        .map(|c| c.marker);
    let mark = saved.clone().flatten();
    let pages = if saved.is_some() { MAX_PAGES } else { 1 };
    let w = t.walk(mark.as_ref(), pages).await;
    // 도중에 멈췄으면 띄우지도 표시를 옮기지도 않는다. 옮기면 못 읽은 쪽의 알림을 잃는다. 다음 차례에 같은 자리부터 다시 읽는다.
    if saved.is_some() && !w.complete {
        return w.res;
    }
    if saved.is_some() {
        let backlog = w.fresh.len().saturating_sub(SHOWN_AT_ONCE);
        for (i, n) in w.fresh.iter().rev().enumerate() {
            receive(ctx, n, n.quiet() || i < backlog);
        }
    }
    let marker = moved(mark, &w.fresh);
    let changed = match &saved {
        None => w.answered,
        Some(old) => *old != marker,
    };
    if changed {
        let c = Seen {
            api_url: t.api_url,
            account: account.to_string(),
            marker,
        };
        let text = serde_json::to_string(&c).map_err(AppError::internal)?;
        std::fs::create_dir_all(ctx.paths.data_dir()).map_err(AppError::internal)?;
        std::fs::write(&file, text).map_err(AppError::internal)?;
    }
    w.res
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
        at: &n.created_at.to_rfc3339_opts(SecondsFormat::AutoSi, true),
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
    /// 401 이면 토큰을 한 번 갱신해 다시 부르고, 그래도 401 이거나 로그인에 이 일의 스코프가 없으면(403
    /// `OAUTH_SCOPE_FORBIDDEN`) 다시 로그인하게 한다.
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
        let mut token = self.token().await?;
        let mut r = call(&token).await?;
        if r.status == 401 {
            let renewed = self.tokens.renew(ACCOUNT, &token).await;
            token = renewed.map_err(account_error)?;
            r = call(&token).await?;
        }
        if r.status == 401 || scope_missing(&r) {
            self.tokens.expire(ACCOUNT, &token).await?;
            return Err(signed_out());
        }
        Ok(r)
    }

    /// 표시보다 새것을 새것부터 `pages` 쪽까지 모은다. 표시에 닿거나 더 오래된 쪽이 없으면 멈춘다.
    async fn walk(&self, mark: Option<&Marker>, pages: usize) -> Walk {
        let mut w = Walk {
            fresh: Vec::new(),
            answered: false,
            complete: false,
            res: Ok(()),
        };
        let mut cursor = None;
        for turn in 1..=pages {
            let page = match self.notifications(cursor.as_deref()).await {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(e) => {
                    w.res = Err(e);
                    break;
                }
            };
            w.answered = true;
            let (total, before) = (page.items.len(), w.fresh.len());
            let fresh = page.items.into_iter().take_while(|n| newer(mark, n));
            w.fresh.extend(fresh);
            let reached = w.fresh.len() - before < total;
            match page.next_cursor {
                // 한도까지 읽었으면 그보다 오래된 것은 웹 알림함에만 남긴다.
                Some(_) if !reached && turn == pages => w.complete = true,
                Some(c) if !reached => cursor = Some(c),
                _ => {
                    w.complete = true;
                    break;
                }
            }
        }
        w
    }

    /// 다음 차례까지 기다릴 답이면 `None`: 끊긴 로그인, 정지된 계정(403), 이 경로를 모르는 옛 서버(404), 너무 잦은 호출(429).
    async fn notifications(&self, cursor: Option<&str>) -> AppResult<Option<Page>> {
        let path = paths::NOTIFICATIONS;
        let mut params = vec![("limit", PAGE.to_string())];
        params.extend(cursor.map(|c| ("cursor", c.to_string())));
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

fn scope_missing(r: &Exchange) -> bool {
    r.status == 403 && r.json()["code"] == SCOPE_FORBIDDEN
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

    fn item(id: &str, at: &str) -> Received {
        serde_json::from_value(json!({
            "id": id, "type": "WORKFLOW_COMPLETED", "title": id, "body": null,
            "referenceType": null, "referenceId": null, "workspaceId": "w-1", "workflowId": null,
            "agentId": null, "bundleId": null, "target": null, "readAt": null,
            "pushSuppressed": false, "createdAt": at,
        }))
        .unwrap()
    }

    fn mark(at: &str, ids: &[&str]) -> Marker {
        Marker {
            at: at.parse().unwrap(),
            ids: ids.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn newer_than_the_marker_by_time_then_by_id() {
        let m = mark("2026-12-18T01:02:03.456Z", &["a", "b"]);
        let at = |id, at| newer(Some(&m), &item(id, at));
        assert!(at("x", "2026-12-18T01:02:03.457Z"));
        assert!(
            at("c", "2026-12-18T01:02:03.456Z"),
            "같은 밀리초의 다른 알림"
        );
        assert!(!at("a", "2026-12-18T01:02:03.456Z"));
        assert!(!at("y", "2026-12-18T01:02:03.455Z"));
        assert!(
            at("z", "2026-12-18T10:02:03.457+09:00") == at("z", "2026-12-18T01:02:03.457Z"),
            "글자가 아니라 시각으로 견준다"
        );
        assert!(!at("z", "2026-12-18T10:02:03.400+09:00"));
        assert!(newer(None, &item("a", "2000-01-01T00:00:00Z")));
    }

    #[test]
    fn the_marker_moves_to_the_newest_and_keeps_its_millisecond() {
        let t = "2026-12-18T01:02:03.456Z";
        let fresh = [
            item("c", t),
            item("b", t),
            item("a", "2026-12-18T01:02:03.000Z"),
        ];
        assert!(moved(None, &fresh) == Some(mark(t, &["c", "b"])));
        let old = Some(mark(t, &["a"]));
        assert!(moved(old.clone(), &fresh[..1]) == Some(mark(t, &["a", "c"])));
        assert!(moved(old.clone(), &[]) == old);
        assert!(moved(None, &[]).is_none());
    }

    #[test]
    fn quiet_when_suppressed_or_read() {
        let n = |extra: Value| {
            let mut v =
                json!({"id": "a", "title": "t", "body": null, "createdAt": "2026-12-18T01:02:03Z"});
            v.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::from_value::<Received>(v).unwrap().quiet()
        };
        assert!(!n(json!({"readAt": null, "pushSuppressed": false})));
        assert!(n(json!({"pushSuppressed": true})));
        assert!(n(json!({"readAt": "2026-12-18T01:02:04.000Z"})));
    }

    #[test]
    fn an_old_or_broken_marker_file_is_not_used() {
        let seen = |s: &str| serde_json::from_str::<Seen>(s).map(|c| c.marker);
        assert!(seen(r#"{"api_url": "a", "account": "u", "after": "3"}"#).is_err());
        assert!(
            seen(r#"{"api_url": "a", "account": "u", "marker": {"at": "어제", "ids": []}}"#)
                .is_err()
        );
        assert!(
            seen(r#"{"api_url": "a", "account": "u", "marker": null}"#)
                .unwrap()
                .is_none()
        );
        let kept = Seen {
            api_url: "a".into(),
            account: "u".into(),
            marker: Some(mark("2026-12-18T01:02:03.456Z", &["a"])),
        };
        let text = serde_json::to_string(&kept).unwrap();
        assert!(
            text.contains(r#""at":"2026-12-18T01:02:03.456Z""#),
            "{text}"
        );
        assert!(seen(&text).unwrap() == kept.marker);
    }

    #[derive(Default)]
    struct SignedIn {
        out: bool,
        expired: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl Tokens for SignedIn {
        async fn access_token(&self, account: &str, _: Option<&str>) -> AppResult<String> {
            match self.out {
                false => Ok("at-1".into()),
                true => Err(not_connected(account)),
            }
        }

        async fn expire(&self, _: &str, refused: &str) -> AppResult<()> {
            self.expired.lock().unwrap().push(refused.into());
            Ok(())
        }
    }

    /// 서버가 `answer` 로만 답할 때 알림 하나를 보내느라 부른 횟수와 다시 로그인하게 한 토큰.
    async fn tries_with(answer: Value, signed_in: bool) -> (usize, Vec<String>) {
        let http = Arc::new(FakeHttp::default().route("POST", "/v1/notifications", answer));
        let tokens = Arc::new(SignedIn {
            out: !signed_in,
            ..Default::default()
        });
        let t = LiveTting {
            api_url: "https://api.test".into(),
            mcp_url: "https://mcp.test/mcp".into(),
            http: http.clone(),
            tokens: tokens.clone(),
        };
        deliver(&t, Job::Tell(json!({"noticeId": "n", "kind": "RESULT"}))).await;
        deliver(&t, Job::Read("n-1".into())).await;
        let calls = http.calls.lock().unwrap().clone();
        assert!(
            calls
                .iter()
                .all(|c| c.starts_with("POST https://api.test/v1/notifications"))
        );
        if let Some(read) = calls.last() {
            assert!(
                read.starts_with("POST https://api.test/v1/notifications/n-1/read "),
                "{read}"
            );
        }
        let expired = tokens.expired.lock().unwrap().clone();
        (calls.len() / 2, expired)
    }

    async fn tries(status: u16, signed_in: bool) -> usize {
        let answer = json!({"__status": status, "__body": "{}"});
        let (n, expired) = tries_with(answer, signed_in).await;
        assert!(expired.is_empty(), "{status}");
        n
    }

    #[tokio::test(start_paused = true)]
    async fn sending_gives_up_after_a_few_tries() {
        assert_eq!(tries(502, true).await, 3);
        for status in [200, 400, 403, 404, 429] {
            assert_eq!(tries(status, true).await, 1, "{status}");
        }
        assert_eq!(tries(200, false).await, 0, "로그인하지 않았다");
    }

    #[tokio::test(start_paused = true)]
    async fn a_login_without_the_write_scope_must_sign_in_again() {
        let body = json!({"code": "OAUTH_SCOPE_FORBIDDEN", "message": "mcp:write required"});
        let answer = json!({"__status": 403, "__body": body.to_string()});
        assert_eq!(
            tries_with(answer, true).await,
            (1, vec!["at-1".to_string(), "at-1".to_string()])
        );
    }
}
