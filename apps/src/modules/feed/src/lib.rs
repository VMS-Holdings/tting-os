//! 캘린더 주소(ICS) 받기. 주소 자체가 비밀이라 오류 · 로그에는 호스트 이름만 나간다.
//! 리다이렉트마다 주소를 다시 검사하고, 검사한 IP 로만 붙는다(DNS 를 다시 묻지 않는다).

mod guard;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::header::{
    ETAG, HeaderValue, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, LOCATION,
};
use reqwest::{Response, StatusCode};
use tokio::sync::Mutex;
use tting_task_manager_base::{AppError, AppResult, hash::sha256_hex};
use tting_task_manager_secrets::SecretString;
use url::{Host, Url};

pub use guard::is_public;

const TIMEOUT: Duration = Duration::from_secs(30);
const REDIRECTS_MAX: usize = 5;
const BYTES_MAX: usize = 10 * 1024 * 1024;
/// 이 안에 다시 물으면 받아 둔 것을 준다.
const FRESH: Duration = Duration::from_secs(60);
const KEEP_MAX: usize = 32;
const USER_AGENT: &str = concat!("tting-task-manager/", env!("CARGO_PKG_VERSION"));

const BAD_ADDRESS: &str = "server.error.feed_address_invalid";
const REFUSED: &str = "server.error.feed_address_refused";
const GONE: &str = "server.error.feed_gone";
const NOT_CALENDAR: &str = "server.error.feed_not_calendar";
const TOO_BIG: &str = "server.error.feed_too_big";

/// ICS 경계. 앱은 [`LiveFeeds`].
#[async_trait]
pub trait Feeds: Send + Sync {
    async fn fetch(&self, address: &SecretString) -> AppResult<Arc<str>>;
}

struct Kept {
    etag: Option<HeaderValue>,
    modified: Option<HeaderValue>,
    text: Arc<str>,
    at: Instant,
}

#[derive(Default)]
pub struct LiveFeeds {
    kept: Mutex<HashMap<String, Kept>>,
    loopback: bool,
}

fn bad_address() -> AppError {
    AppError::invalid("calendar address must be http(s):// or webcal://")
        .with_key(BAD_ADDRESS, Default::default())
}

/// 사용자가 붙여 넣은 주소. `webcal` 은 https 로 바꾼다. 오류에 주소를 넣지 않는다.
pub fn parse(address: &str) -> AppResult<Url> {
    let a = address.trim();
    let scheme = a.split_once("://").map(|(s, _)| s.to_ascii_lowercase());
    let a = match scheme.as_deref() {
        Some("webcal" | "webcals") => format!("https://{}", &a[a.find("://").unwrap_or(0) + 3..]),
        _ => a.to_string(),
    };
    let u = Url::parse(&a).map_err(|_| bad_address())?;
    if !matches!(u.scheme(), "http" | "https") || u.host().is_none() {
        return Err(bad_address());
    }
    Ok(u)
}

/// 화면 · 설정에 남겨도 되는 부분.
pub fn host(u: &Url) -> String {
    u.host_str().unwrap_or_default().to_string()
}

/// 캘린더가 스스로 적은 이름(`X-WR-CALNAME`).
pub fn name(text: &str) -> Option<String> {
    let line = text.lines().take(50).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        let k = k.split(';').next()?;
        (k.eq_ignore_ascii_case("X-WR-CALNAME") || k.eq_ignore_ascii_case("NAME")).then_some(v)
    })?;
    let name = line.trim().replace("\\,", ",").replace("\\;", ";");
    (!name.is_empty()).then_some(name)
}

fn unavailable(host: &str, e: impl std::fmt::Display) -> AppError {
    AppError::unavailable(format!("calendar address {host}: {e}"))
}

fn keyed(e: fn(String) -> AppError, key: &'static str, host: &str, why: &str) -> AppError {
    e(format!("calendar address {host}: {why}")).keyed(key, "host", host)
}

impl LiveFeeds {
    /// 시험용: 이 컴퓨터의 서버도 받는다.
    #[cfg(any(test, feature = "fake"))]
    pub fn loopback() -> Self {
        Self {
            loopback: true,
            ..Default::default()
        }
    }

    fn allowed(&self, addr: &SocketAddr) -> bool {
        is_public(addr.ip()) || (self.loopback && addr.ip().is_loopback())
    }

    /// 붙을 주소. 하나라도 공개 주소가 아니면 통째로 거절한다.
    async fn resolve(&self, u: &Url) -> AppResult<Vec<SocketAddr>> {
        let name = host(u);
        let port = u.port_or_known_default().unwrap_or(443);
        let addrs: Vec<SocketAddr> = match u.host() {
            Some(Host::Ipv4(ip)) => vec![(ip, port).into()],
            Some(Host::Ipv6(ip)) => vec![(ip, port).into()],
            Some(Host::Domain(d)) => tokio::net::lookup_host((d, port))
                .await
                .map_err(|e| unavailable(&name, e))?
                .collect(),
            None => vec![],
        };
        if addrs.is_empty() {
            return Err(unavailable(&name, "no address"));
        }
        if !addrs.iter().all(|a| self.allowed(a)) {
            return Err(keyed(
                AppError::forbidden,
                REFUSED,
                &name,
                "not a public address",
            ));
        }
        Ok(addrs)
    }

    async fn get(
        &self,
        u: &Url,
        etag: Option<&HeaderValue>,
        modified: Option<&HeaderValue>,
    ) -> AppResult<Response> {
        let name = host(u);
        let addrs = self.resolve(u).await?;
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(USER_AGENT)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve_to_addrs(&name, &addrs)
            .build()
            .map_err(|e| unavailable(&name, e.without_url()))?;
        let mut req = client.get(u.clone());
        if let Some(v) = etag {
            req = req.header(IF_NONE_MATCH, v);
        }
        if let Some(v) = modified {
            req = req.header(IF_MODIFIED_SINCE, v);
        }
        req.send()
            .await
            .map_err(|e| unavailable(&name, e.without_url()))
    }

    async fn follow(
        &self,
        mut u: Url,
        etag: Option<&HeaderValue>,
        modified: Option<&HeaderValue>,
    ) -> AppResult<(Response, String)> {
        for _ in 0..=REDIRECTS_MAX {
            let r = self.get(&u, etag, modified).await?;
            let name = host(&u);
            if !r.status().is_redirection() || r.status() == StatusCode::NOT_MODIFIED {
                return Ok((r, name));
            }
            let next = r.headers().get(LOCATION).and_then(|l| l.to_str().ok());
            let next = next.and_then(|l| u.join(l).ok());
            let next = next.ok_or_else(|| unavailable(&name, "bad redirect"))?;
            let next = parse(next.as_str())?;
            // 주소가 비밀이라 암호화된 길에서 평문으로 내려가지 않는다.
            if u.scheme() == "https" && next.scheme() != "https" {
                return Err(keyed(
                    AppError::forbidden,
                    REFUSED,
                    &name,
                    "redirect to http",
                ));
            }
            u = next;
        }
        Err(unavailable(&host(&u), "too many redirects"))
    }
}

async fn read(mut r: Response, name: &str) -> AppResult<Arc<str>> {
    let too_big = || keyed(AppError::invalid, TOO_BIG, name, "too big");
    if r.content_length().is_some_and(|n| n > BYTES_MAX as u64) {
        return Err(too_big());
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = r
        .chunk()
        .await
        .map_err(|e| unavailable(name, e.without_url()))?
    {
        if body.len() + chunk.len() > BYTES_MAX {
            return Err(too_big());
        }
        body.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&body);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let head = text.get(..15).unwrap_or_default();
    if !head.eq_ignore_ascii_case("BEGIN:VCALENDAR") {
        return Err(keyed(
            AppError::invalid,
            NOT_CALENDAR,
            name,
            "not a calendar",
        ));
    }
    Ok(text.into())
}

#[async_trait]
impl Feeds for LiveFeeds {
    async fn fetch(&self, address: &SecretString) -> AppResult<Arc<str>> {
        let u = parse(address.expose())?;
        let key = sha256_hex(u.as_str());
        let (etag, modified) = match self.kept.lock().await.get(&key) {
            Some(k) if k.at.elapsed() < FRESH => return Ok(k.text.clone()),
            Some(k) => (k.etag.clone(), k.modified.clone()),
            None => (None, None),
        };
        let (r, name) = self.follow(u, etag.as_ref(), modified.as_ref()).await?;
        if r.status() == StatusCode::NOT_MODIFIED
            && let Some(k) = self.kept.lock().await.get_mut(&key)
        {
            k.at = Instant::now();
            return Ok(k.text.clone());
        }
        match r.status() {
            s if s.is_success() => {}
            StatusCode::UNAUTHORIZED
            | StatusCode::FORBIDDEN
            | StatusCode::NOT_FOUND
            | StatusCode::GONE => {
                let why = r.status().to_string();
                return Err(keyed(AppError::forbidden, GONE, &name, &why));
            }
            s => return Err(unavailable(&name, s)),
        }
        let header = |h| r.headers().get(h).cloned();
        let (etag, modified) = (header(ETAG), header(LAST_MODIFIED));
        let text = read(r, &name).await?;
        let mut kept = self.kept.lock().await;
        if kept.len() >= KEEP_MAX && !kept.contains_key(&key) {
            kept.clear();
        }
        let at = Instant::now();
        kept.insert(
            key,
            Kept {
                etag,
                modified,
                text: text.clone(),
                at,
            },
        );
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Redirect};
    use axum::routing::get;

    use super::*;

    const ICS: &str = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:팀 일정\r\nEND:VCALENDAR\r\n";

    async fn serve() -> (String, Arc<AtomicUsize>) {
        let full = Arc::new(AtomicUsize::new(0));
        let n = full.clone();
        let app = Router::new()
            .route(
                "/secret-token/basic.ics",
                get(move |h: HeaderMap| async move {
                    if h.get("if-none-match").is_some_and(|v| v == "\"v1\"") {
                        return StatusCode::NOT_MODIFIED.into_response();
                    }
                    n.fetch_add(1, Ordering::SeqCst);
                    ([("etag", "\"v1\"")], ICS).into_response()
                }),
            )
            .route(
                "/moved",
                get(|| async { Redirect::temporary("/secret-token/basic.ics") }),
            )
            .route(
                "/inside",
                get(|| async { Redirect::temporary("http://169.254.169.254/latest/meta-data") }),
            )
            .route("/loop", get(|| async { Redirect::temporary("/loop") }))
            .route("/html", get(|| async { "<html>" }))
            .route(
                "/big",
                get(|| async { format!("BEGIN:VCALENDAR{}", "x".repeat(BYTES_MAX)) }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        (base, full)
    }

    fn secret(s: String) -> SecretString {
        SecretString::new(s)
    }

    #[test]
    fn addresses() {
        let u = parse(" webcal://cal.example.com/a/private-123/basic.ics ").unwrap();
        assert_eq!(
            u.as_str(),
            "https://cal.example.com/a/private-123/basic.ics"
        );
        assert_eq!(host(&u), "cal.example.com");
        for bad in [
            "",
            "cal.example.com/secret-9",
            "file:///etc/secret-9",
            "ftp://x/secret-9",
        ] {
            let e = parse(bad).unwrap_err();
            assert!(!e.text().contains("secret-9"), "{e}");
        }
        assert_eq!(name(ICS).as_deref(), Some("팀 일정"));
    }

    #[tokio::test]
    async fn fetches_with_etag_and_redirects() {
        let (base, full) = serve().await;
        let f = LiveFeeds::loopback();
        let url = secret(format!("{base}/secret-token/basic.ics"));
        assert!(f.fetch(&url).await.unwrap().contains("팀 일정"));
        f.fetch(&url).await.unwrap();
        for k in f.kept.lock().await.values_mut() {
            k.at = Instant::now().checked_sub(FRESH * 2).unwrap();
        }
        assert!(f.fetch(&url).await.unwrap().contains("팀 일정"));
        assert_eq!(
            full.load(Ordering::SeqCst),
            1,
            "안 바뀌었으면 본문을 다시 받지 않는다"
        );
        assert!(f.fetch(&secret(format!("{base}/moved"))).await.is_ok());
    }

    #[tokio::test]
    async fn refuses_inside_addresses_and_bad_bodies() {
        let (base, _) = serve().await;
        let url = secret(format!("{base}/secret-token/basic.ics"));
        let e = LiveFeeds::default().fetch(&url).await.unwrap_err();
        assert_eq!(e.key(), Some(REFUSED));
        let port = base.rsplit(':').next().unwrap().to_string();
        let e = LiveFeeds::default()
            .fetch(&secret(format!(
                "http://localhost:{port}/secret-token/basic.ics"
            )))
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some(REFUSED), "이름이 루프백으로 풀려도");
        let f = LiveFeeds::loopback();
        for (path, key) in [
            ("inside", Some(REFUSED)),
            ("loop", None),
            ("html", Some(NOT_CALENDAR)),
            ("big", Some(TOO_BIG)),
            ("secret-none", Some(GONE)),
        ] {
            let e = f
                .fetch(&secret(format!("{base}/{path}")))
                .await
                .unwrap_err();
            assert_eq!(e.key(), key, "{path}");
            assert!(!format!("{e:?}").contains(&format!("/{path}")), "{e:?}");
        }
        let e = f
            .fetch(&secret("http://127.0.0.1:9/secret-token".into()))
            .await
            .unwrap_err();
        assert!(!format!("{e:?}").contains("secret-token"), "{e:?}");
    }
}
