//! CalDAV 캘린더 (네이버 캘린더 등). 계정 `url` · `username` 과 키체인 비밀번호로 Basic 인증해 일정만 읽는다.
//!
//! 네이버는 OAuth API 로 일정을 읽을 수 없어 2단계 인증의 애플리케이션 비밀번호로 CalDAV 에 붙는다.

use std::sync::LazyLock;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use regex::Regex;
use serde_json::json;
use tting_os_base::{AppError, AppResult};
use tting_os_store::items::NewItem;
use tting_os_store::ops;

use crate::Collector;
use crate::common::save;
use crate::env::{Account, Body, CollectEnv, Http, Report};

pub const NAVER_URL: &str = "https://caldav.calendar.naver.com";
const BACK_DEFAULT: Duration = Duration::days(7);
const BACK_MAX: Duration = Duration::days(30);
const AHEAD: Duration = Duration::days(14);
/// 시간대 없는(floating) 일정과 모르는 TZID 는 한국 시간으로 본다.
const DEFAULT_TZ: Tz = chrono_tz::Asia::Seoul;

const PRINCIPAL_QUERY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#;
const HOME_QUERY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-home-set/></d:prop></d:propfind>"#;
const LIST_QUERY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:displayname/></d:prop></d:propfind>"#;

pub struct CalDav;

/// 서버 하나에 붙은 Basic 인증 클라이언트.
pub struct Dav<'a> {
    http: &'a dyn Http,
    origin: String,
    auth: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Calendar {
    pub href: String,
    pub name: Option<String>,
}

impl<'a> Dav<'a> {
    pub fn new(http: &'a dyn Http, url: &str, username: &str, password: &str) -> AppResult<Self> {
        let u =
            reqwest::Url::parse(url).map_err(|e| AppError::invalid(format!("CalDAV URL: {e}")))?;
        if u.scheme() != "https" {
            return Err(AppError::invalid("CalDAV URL must be https"));
        }
        let basic = tting_os_accounts::oauth::basic_auth(username, password);
        Ok(Self {
            http,
            origin: u.origin().ascii_serialization(),
            auth: vec![("Authorization".into(), format!("Basic {basic}"))],
        })
    }

    fn url(&self, href: &str) -> String {
        if href.starts_with("http://") || href.starts_with("https://") {
            href.to_string()
        } else {
            format!("{}/{}", self.origin, href.trim_start_matches('/'))
        }
    }

    async fn call(&self, method: &str, href: &str, depth: &str, body: &str) -> AppResult<String> {
        let mut headers = self.auth.clone();
        headers.push(("Depth".into(), depth.into()));
        self.http
            .request_text(
                method,
                &self.url(href),
                &headers,
                Some(Body::Xml(body.into())),
            )
            .await
    }

    /// 주소 → 사용자 principal → calendar home → 캘린더 목록.
    pub async fn calendars(&self, start: &str) -> AppResult<Vec<Calendar>> {
        let xml = self.call("PROPFIND", start, "0", PRINCIPAL_QUERY).await?;
        let principal = responses(&xml)
            .iter()
            .find_map(|r| inner_href(&r.props, "current-user-principal"))
            .unwrap_or_else(|| start.to_string());
        let xml = self.call("PROPFIND", &principal, "0", HOME_QUERY).await?;
        let home = responses(&xml)
            .iter()
            .find_map(|r| inner_href(&r.props, "calendar-home-set"))
            .unwrap_or(principal);
        let xml = self.call("PROPFIND", &home, "1", LIST_QUERY).await?;
        Ok(responses(&xml)
            .into_iter()
            .filter(|r| is_calendar(&r.props))
            .map(|r| Calendar {
                name: element(&r.props, "displayname")
                    .map(|t| xml_text(&t))
                    .filter(|t| !t.is_empty()),
                href: r.href,
            })
            .collect())
    }

    /// 기간 안의 일정 iCalendar 원문들. 반복 일정 펼치기(expand)를 못 하는 서버면 펼치지 않고 다시 묻는다.
    pub async fn events(
        &self,
        cal: &Calendar,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AppResult<Vec<String>> {
        let xml = match self
            .call("REPORT", &cal.href, "1", &event_query(from, to, true))
            .await
        {
            Ok(x) => x,
            Err(AppError::Forbidden(m)) => return Err(AppError::Forbidden(m)),
            Err(_) => {
                self.call("REPORT", &cal.href, "1", &event_query(from, to, false))
                    .await?
            }
        };
        Ok(responses(&xml)
            .iter()
            .filter_map(|r| element(&r.props, "calendar-data"))
            .map(|d| xml_text(&d))
            .collect())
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

/// multistatus 의 `response` 하나.
#[derive(Debug)]
pub struct DavResponse {
    pub href: String,
    pub props: String,
}

static RESPONSE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<(?:[\w.-]+:)?response(?:\s[^>]*)?>(.*?)</(?:[\w.-]+:)?response>").expect("re")
});
static CAL_TYPE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<(?:[\w.-]+:)?calendar(?:\s[^>]*)?/?>").expect("re"));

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

pub fn responses(xml: &str) -> Vec<DavResponse> {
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

fn is_calendar(props: &str) -> bool {
    element(props, "resourcetype").is_some_and(|t| CAL_TYPE_RE.is_match(&t))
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

/// iCalendar `VEVENT` 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct IcsEvent {
    pub uid: String,
    pub recurrence_id: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
    pub all_day: bool,
    pub status: Option<String>,
    pub updated: Option<DateTime<Utc>>,
}

impl IcsEvent {
    /// 반복 일정의 각 회차는 UID 가 같아 회차 시각을 붙인다.
    pub fn source_id(&self) -> String {
        match &self.recurrence_id {
            Some(r) => format!("{}/{r}", self.uid),
            None => self.uid.clone(),
        }
    }
}

/// `NAME;P=V;...:VALUE` → (이름, 매개변수, 값). 매개변수의 따옴표 안 `:` 은 건너뛴다.
fn split_prop(line: &str) -> Option<(String, Vec<(String, String)>, String)> {
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.to_ascii_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
        .collect();
    Some((name, params, value.to_string()))
}

fn ics_text(v: &str) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// DTSTART · DTEND 값 → (UTC 시각, 하루 종일).
fn ics_time(value: &str, params: &[(String, String)]) -> Option<(DateTime<Utc>, bool)> {
    let p = |k: &str| {
        params
            .iter()
            .find(|(pk, _)| pk == k)
            .map(|(_, v)| v.as_str())
    };
    let tz: Tz = p("TZID").and_then(|t| t.parse().ok()).unwrap_or(DEFAULT_TZ);
    let v = value.trim();
    if p("VALUE") == Some("DATE") || v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        let local = tz
            .from_local_datetime(&d.and_hms_opt(0, 0, 0)?)
            .earliest()?;
        return Some((local.with_timezone(&Utc), true));
    }
    if let Some(z) = v.strip_suffix('Z') {
        let t = NaiveDateTime::parse_from_str(z, "%Y%m%dT%H%M%S").ok()?;
        return Some((Utc.from_utc_datetime(&t), false));
    }
    let t = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    Some((
        tz.from_local_datetime(&t).earliest()?.with_timezone(&Utc),
        false,
    ))
}

pub fn parse_ics(text: &str) -> Vec<IcsEvent> {
    let unfolded = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut out = Vec::new();
    let mut depth_alarm = 0usize;
    let mut cur: Option<Vec<(String, Vec<(String, String)>, String)>> = None;
    for line in unfolded.lines() {
        match line.trim_end() {
            "BEGIN:VEVENT" => cur = Some(Vec::new()),
            "BEGIN:VALARM" => depth_alarm += 1,
            "END:VALARM" => depth_alarm = depth_alarm.saturating_sub(1),
            "END:VEVENT" => {
                if let Some(ev) = cur.take().and_then(|props| event_of(&props)) {
                    out.push(ev);
                }
            }
            l if depth_alarm == 0 => {
                if let (Some(props), Some(p)) = (cur.as_mut(), split_prop(l)) {
                    props.push(p);
                }
            }
            _ => {}
        }
    }
    out
}

fn event_of(props: &[(String, Vec<(String, String)>, String)]) -> Option<IcsEvent> {
    let get = |n: &str| props.iter().find(|(k, _, _)| k == n);
    let text = |n: &str| {
        get(n)
            .map(|(_, _, v)| ics_text(v))
            .filter(|v| !v.is_empty())
    };
    let time = |n: &str| get(n).and_then(|(_, p, v)| ics_time(v, p));
    let (start, all_day) = time("DTSTART")?;
    Some(IcsEvent {
        uid: text("UID")?,
        recurrence_id: get("RECURRENCE-ID").map(|(_, _, v)| v.trim().to_string()),
        summary: text("SUMMARY"),
        description: text("DESCRIPTION"),
        location: text("LOCATION"),
        start,
        end: time("DTEND").map(|(t, _)| t),
        all_day,
        status: text("STATUS").map(|s| s.to_ascii_lowercase()),
        updated: time("LAST-MODIFIED").map(|(t, _)| t),
    })
}

#[async_trait]
impl Collector for CalDav {
    fn source(&self) -> &'static str {
        "caldav"
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let pool = &env.pool;
        let password = env
            .secrets
            .get(&acc.name)
            .await
            .ok_or_else(|| AppError::unavailable(crate::missing_token_note(&acc.name)))?;
        let username = acc
            .extra_str("username")
            .ok_or_else(|| AppError::invalid(format!("{}: no username", acc.name)))?;
        let url = acc
            .extra_str("url")
            .unwrap_or_else(|| NAVER_URL.to_string());
        let dav = Dav::new(env.http.as_ref(), &url, &username, &password)?;
        let sub =
            ops::ensure_subscription(pool, &acc.name, self.source(), "account", &acc.name, None)
                .await?;
        let now = Utc::now();
        let from = acc
            .collect_from
            .unwrap_or(now - BACK_DEFAULT)
            .max(now - BACK_MAX);
        let to = now + AHEAD;
        for cal in dav.calendars(&url).await? {
            rep.bump("calendars");
            for ics in dav.events(&cal, from, to).await? {
                for ev in parse_ics(&ics) {
                    save_event(env, acc, rep, &cal, &ev).await?;
                }
            }
        }
        ops::set_sync(pool, &sub.id, Some(&now.to_rfc3339()), "ok", None).await?;
        Ok(())
    }
}

async fn save_event(
    env: &CollectEnv,
    acc: &Account,
    rep: &mut Report,
    cal: &Calendar,
    ev: &IcsEvent,
) -> AppResult<()> {
    let sid = ev.source_id();
    save(
        &env.pool,
        acc,
        rep,
        NewItem {
            kind: "event".into(),
            title: ev.summary.clone(),
            body: ev.description.clone(),
            source: "caldav".into(),
            source_id: sid.clone(),
            account: Some(acc.name.clone()),
            status: ev.status.clone(),
            meta: json!({
                "start": ev.start,
                "end": ev.end,
                "all_day": ev.all_day,
                "location": ev.location,
                "calendar": cal.name,
                "thread_key": format!("caldav:{sid}"),
            }),
            created_at: Some(ev.start),
            updated_at: ev.updated,
            ..Default::default()
        },
        None,
        "meeting",
        ev.start,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICS: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a1@naver\r\nDTSTART;TZID=Asia/Seoul:20261214T100000\r\nDTEND;TZID=Asia/Seoul:20261214T110000\r\nSUMMARY:주간 회의\\, 3층\r\nDESCRIPTION:첫 줄\\n둘째 줄이 아주 길어서 접\r\n 힘\r\nLAST-MODIFIED:20261210T010203Z\r\nBEGIN:VALARM\r\nDESCRIPTION:알림\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a2\r\nRECURRENCE-ID:20261215T000000Z\r\nDTSTART;VALUE=DATE:20261215\r\nDTEND;VALUE=DATE:20261216\r\nSUMMARY:휴가\r\nSTATUS:CONFIRMED\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a3\r\nDTSTART:20261216T090000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn ics_events() {
        let ev = parse_ics(ICS);
        assert_eq!(ev.len(), 3);
        assert_eq!(ev[0].summary.as_deref(), Some("주간 회의, 3층"));
        assert_eq!(
            ev[0].description.as_deref(),
            Some("첫 줄\n둘째 줄이 아주 길어서 접힘"),
            "VALARM 설명은 무시"
        );
        assert_eq!(ev[0].start.to_rfc3339(), "2026-12-14T01:00:00+00:00");
        assert_eq!(
            ev[0].updated.unwrap().to_rfc3339(),
            "2026-12-10T01:02:03+00:00"
        );
        assert!(ev[1].all_day);
        assert_eq!(ev[1].start.to_rfc3339(), "2026-12-14T15:00:00+00:00");
        assert_eq!(ev[1].source_id(), "a2/20261215T000000Z");
        assert_eq!(ev[1].status.as_deref(), Some("confirmed"));
        assert_eq!(
            ev[2].start.to_rfc3339(),
            "2026-12-16T00:00:00+00:00",
            "floating = KST"
        );
    }

    #[test]
    fn multistatus_any_prefix() {
        let xml = r#"<?xml version="1.0"?><D:multistatus xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
<D:response><D:href>/calendar/me/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat></D:response>
<D:response><D:href>/calendar/me/default/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/><C:calendar/></D:resourcetype><D:displayname>내 캘린더 &amp; 일</D:displayname></D:prop></D:propstat></D:response>
<response xmlns="DAV:"><href>/calendar/me/a.ics</href><propstat><prop><C:calendar-data><![CDATA[BEGIN:VCALENDAR]]></C:calendar-data></prop></propstat></response>
</D:multistatus>"#;
        let rs = responses(xml);
        assert_eq!(rs.len(), 3);
        assert!(!is_calendar(&rs[0].props));
        assert!(is_calendar(&rs[1].props));
        assert_eq!(
            element(&rs[1].props, "displayname")
                .map(|t| xml_text(&t))
                .as_deref(),
            Some("내 캘린더 & 일")
        );
        assert_eq!(
            element(&rs[2].props, "calendar-data")
                .map(|t| xml_text(&t))
                .as_deref(),
            Some("BEGIN:VCALENDAR")
        );
        assert!(
            !is_calendar(&rs[2].props),
            "calendar-data 는 캘린더 종류가 아니다"
        );
        let p = r#"<d:current-user-principal><d:href>/principals/me/</d:href></d:current-user-principal>"#;
        assert_eq!(
            inner_href(p, "current-user-principal").as_deref(),
            Some("/principals/me/")
        );
        assert_eq!(xml_text("a&#13;&#x41;&lt;"), "a\rA<");
    }
}
