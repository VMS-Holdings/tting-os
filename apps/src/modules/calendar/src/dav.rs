//! CalDAV(RFC 4791) 클라이언트: 캘린더 찾기 · 기간 일정 · 한 개 읽기 · 쓰기 · 지우기. Basic 인증.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Body, Exchange, Http};

const XML: &str = "application/xml; charset=utf-8";
const ICS: &str = "text/calendar; charset=utf-8";
const PRINCIPAL_QUERY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
const HOME_QUERY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-home-set/></d:prop></d:propfind>"#;
const LIST_QUERY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:resourcetype/><d:displayname/><c:supported-calendar-component-set/></d:prop></d:propfind>"#;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Calendar {
    pub href: String,
    pub name: Option<String>,
}

/// 서버에 있는 일정 원문 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct Resource {
    pub href: String,
    pub etag: Option<String>,
    pub ics: String,
}

pub struct Dav<'a> {
    http: &'a dyn Http,
    base: url::Url,
    auth: (String, String),
}

/// `https://` 가 없으면 붙인다. http 는 개발용 루프백만.
pub fn server_url(server: &str) -> AppResult<url::Url> {
    let s = if server.contains("://") {
        server.to_string()
    } else {
        format!("https://{server}")
    };
    let u = url::Url::parse(&s).map_err(|_| AppError::invalid(format!("CalDAV url: {server}")))?;
    let loopback = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if u.scheme() == "https" || (u.scheme() == "http" && loopback) {
        Ok(u)
    } else {
        Err(AppError::invalid(format!(
            "CalDAV url must be https: {server}"
        )))
    }
}

impl<'a> Dav<'a> {
    pub fn new(
        http: &'a dyn Http,
        server: &str,
        username: &str,
        password: &str,
    ) -> AppResult<Self> {
        Ok(Self {
            http,
            base: server_url(server)?,
            auth: (
                "Authorization".into(),
                format!(
                    "Basic {}",
                    tting_task_manager_accounts::oauth::basic_auth(username, password)
                ),
            ),
        })
    }

    /// 서버가 준 href(절대 경로 · 전체 주소)를 이 서버 주소로. 다른 호스트로는 비밀번호를 보내지 않는다.
    fn url(&self, href: &str) -> AppResult<String> {
        let u = self
            .base
            .join(href)
            .map_err(|_| AppError::invalid(format!("CalDAV href: {href}")))?;
        if u.origin() != self.base.origin() {
            return Err(AppError::forbidden(format!(
                "CalDAV href on another host: {href}"
            )));
        }
        Ok(u.to_string())
    }

    async fn send(
        &self,
        method: &str,
        href: &str,
        extra: &[(&str, &str)],
        body: Option<Body>,
    ) -> AppResult<Exchange> {
        let mut headers = vec![self.auth.clone()];
        headers.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let r = self
            .http
            .exchange(method, &self.url(href)?, &headers, body)
            .await?;
        let line = || tting_task_manager_scrub::scrubbed_line(&r.body, 200);
        match r.status {
            200..=299 => Ok(r),
            401 | 403 => Err(AppError::forbidden(format!(
                "CalDAV {method} {}: {}",
                r.status,
                line()
            ))),
            404 | 410 => Err(AppError::not_found(format!("CalDAV {method} {href}"))
                .with_key("server.error.calendar_event_not_found", Default::default())),
            412 => Err(AppError::conflict(format!(
                "CalDAV {method} {href}: changed on the server"
            ))
            .with_key("server.error.calendar_event_changed", Default::default())),
            s => Err(AppError::unavailable(format!(
                "CalDAV {method} {s}: {}",
                line()
            ))),
        }
    }

    async fn xml(&self, method: &str, href: &str, depth: &str, body: &str) -> AppResult<String> {
        let body = Body::Text {
            content_type: XML,
            text: body.into(),
        };
        Ok(self
            .send(method, href, &[("Depth", depth)], Some(body))
            .await?
            .body)
    }

    /// 주소 → 사용자 principal → calendar home → 일정을 담는 캘린더.
    pub async fn calendars(&self) -> AppResult<Vec<Calendar>> {
        let start = self.base.path().to_string();
        let xml = self.xml("PROPFIND", &start, "0", PRINCIPAL_QUERY).await?;
        let principal = responses(&xml)
            .iter()
            .find_map(|r| inner_href(&r.props, "current-user-principal"))
            .unwrap_or(start);
        let xml = self.xml("PROPFIND", &principal, "0", HOME_QUERY).await?;
        let home = responses(&xml)
            .iter()
            .find_map(|r| inner_href(&r.props, "calendar-home-set"))
            .unwrap_or(principal);
        let xml = self.xml("PROPFIND", &home, "1", LIST_QUERY).await?;
        Ok(responses(&xml)
            .into_iter()
            .filter(|r| is_event_calendar(&r.props))
            .map(|r| Calendar {
                name: element(&r.props, "displayname")
                    .map(|t| xml_text(&t))
                    .filter(|t| !t.is_empty()),
                href: r.href,
            })
            .collect())
    }

    /// 기간에 걸친 일정 원문. 반복 일정 펼치기를 못 하는 서버면 펼치지 않고 다시 묻는다.
    pub async fn events(
        &self,
        cal: &Calendar,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AppResult<Vec<Resource>> {
        let xml = match self
            .xml("REPORT", &cal.href, "1", &event_query(from, to, true))
            .await
        {
            Ok(x) => x,
            Err(e @ AppError::Forbidden(_)) => return Err(e),
            Err(_) => {
                self.xml("REPORT", &cal.href, "1", &event_query(from, to, false))
                    .await?
            }
        };
        Ok(responses(&xml)
            .into_iter()
            .filter_map(|r| {
                Some(Resource {
                    ics: xml_text(&element(&r.props, "calendar-data")?),
                    etag: element(&r.props, "getetag").map(|t| xml_text(&t)),
                    href: r.href,
                })
            })
            .collect())
    }

    pub async fn get(&self, href: &str) -> AppResult<Resource> {
        let r = self.send("GET", href, &[], None).await?;
        Ok(Resource {
            href: href.into(),
            etag: r.header("etag").map(str::to_string),
            ics: r.body,
        })
    }

    /// 새로 만들기(`etag` 없음 = 같은 이름이 있으면 실패) 또는 그 판에서만 고치기. 새 ETag 를 돌려준다(서버가 주면).
    pub async fn put(
        &self,
        href: &str,
        ics: String,
        etag: Option<&str>,
    ) -> AppResult<Option<String>> {
        let guard = match etag {
            Some(e) => ("If-Match", e),
            None => ("If-None-Match", "*"),
        };
        let body = Body::Text {
            content_type: ICS,
            text: ics,
        };
        let r = self.send("PUT", href, &[guard], Some(body)).await?;
        Ok(r.header("etag").map(str::to_string))
    }

    pub async fn delete(&self, href: &str, etag: Option<&str>) -> AppResult<()> {
        let extra: Vec<(&str, &str)> = etag.map(|e| ("If-Match", e)).into_iter().collect();
        self.send("DELETE", href, &extra, None).await.map(|_| ())
    }
}

fn dav_time(t: DateTime<Utc>) -> String {
    t.format("%Y%m%dT%H%M%SZ").to_string()
}

fn event_query(from: DateTime<Utc>, to: DateTime<Utc>, expand: bool) -> String {
    let (s, e) = (dav_time(from), dav_time(to));
    let data = if expand {
        format!(r#"<c:calendar-data><c:expand start="{s}" end="{e}"/></c:calendar-data>"#)
    } else {
        "<c:calendar-data/>".to_string()
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/>{data}</d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{s}" end="{e}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#
    )
}

#[derive(Debug)]
struct DavResponse {
    href: String,
    props: String,
}

static RESPONSE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<(?:[\w.-]+:)?response(?:\s[^>]*)?>(.*?)</(?:[\w.-]+:)?response>").unwrap()
});
static CAL_TYPE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(?:[\w.-]+:)?calendar(?:\s[^>]*)?/?>").unwrap());
static COMP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<(?:[\w.-]+:)?comp\s[^>]*name="([A-Z]+)""#).unwrap());

/// 이름공간 접두사와 상관없이 요소 하나의 안쪽.
fn element(xml: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(
        r"(?s)<(?:[\w.-]+:)?{n}(?:\s[^>]*)?>(.*?)</(?:[\w.-]+:)?{n}>",
        n = regex::escape(name)
    ))
    .ok()?;
    re.captures(xml).map(|c| c[1].to_string())
}

fn inner_href(props: &str, name: &str) -> Option<String> {
    element(&element(props, name)?, "href")
        .map(|h| xml_text(&h))
        .filter(|h| !h.is_empty())
}

fn responses(xml: &str) -> Vec<DavResponse> {
    RESPONSE_RE
        .captures_iter(xml)
        .filter_map(|c| {
            let body = c[1].to_string();
            Some(DavResponse {
                href: xml_text(&element(&body, "href")?),
                props: body,
            })
        })
        .collect()
}

/// 캘린더이고, 담는 종류를 밝혔다면 VEVENT 를 담는 것.
fn is_event_calendar(props: &str) -> bool {
    let calendar = element(props, "resourcetype").is_some_and(|t| CAL_TYPE_RE.is_match(&t));
    let comps: Vec<String> = element(props, "supported-calendar-component-set")
        .map(|s| {
            COMP_RE
                .captures_iter(&s)
                .map(|c| c[1].to_string())
                .collect()
        })
        .unwrap_or_default();
    calendar && (comps.is_empty() || comps.iter().any(|c| c == "VEVENT"))
}

/// XML 글자 참조 · CDATA 풀기.
fn xml_text(s: &str) -> String {
    let s = s.trim();
    if let Some(inner) = s
        .strip_prefix("<![CDATA[")
        .and_then(|r| r.strip_suffix("]]>"))
    {
        return inner.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let ent = &tail[1..end];
        let ch = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            server_url("caldav.calendar.naver.com").unwrap().as_str(),
            "https://caldav.calendar.naver.com/"
        );
        assert!(server_url("http://dav.example.com").is_err());
        assert!(server_url("http://127.0.0.1:5232/").is_ok());
    }

    #[test]
    fn reads_multistatus() {
        let xml = r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:response><d:href>/cal/me/a/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>업무 &amp; 개인</d:displayname><c:supported-calendar-component-set><c:comp name="VEVENT"/></c:supported-calendar-component-set></d:prop></d:propstat></d:response><d:response><d:href>/cal/me/todo/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/><c:calendar/></d:resourcetype><c:supported-calendar-component-set><c:comp name="VTODO"/></c:supported-calendar-component-set></d:prop></d:propstat></d:response><d:response><d:href>/cal/me/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response></d:multistatus>"#;
        let rs = responses(xml);
        assert_eq!(rs.len(), 3);
        let cals: Vec<_> = rs.iter().filter(|r| is_event_calendar(&r.props)).collect();
        assert_eq!(cals.len(), 1);
        assert_eq!(
            element(&cals[0].props, "displayname")
                .map(|t| xml_text(&t))
                .as_deref(),
            Some("업무 & 개인")
        );
        assert_eq!(xml_text("<![CDATA[a<b]]>"), "a<b");
        assert_eq!(xml_text("&#x41;&#66;&bogus"), "AB&bogus");
    }
}
