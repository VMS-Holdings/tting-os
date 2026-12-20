//! Microsoft Graph 캘린더(Outlook). 시각은 `Prefer: outlook.timezone="UTC"` 로 받고, 쓸 때는 서울 시각 + `timeZone` 으로 보낸다.
//! <https://learn.microsoft.com/graph/api/resources/event>

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::time::{TZ, TZ_NAME, day_range, zoned_to_utc};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Body, Http};

use crate::dav::Calendar;
use crate::ics::{self, Event, Fields, When};

pub const SOURCE: &str = "outlook_calendar";
pub const API: &str = "https://graph.microsoft.com/v1.0";
const SELECT: &str = "id,subject,bodyPreview,start,end,isAllDay,location,attendees,organizer,isCancelled,lastModifiedDateTime";
const PAGE: u32 = 100;
const PAGES_MAX: usize = 20;

pub struct Graph<'a> {
    http: &'a dyn Http,
    token: String,
}

fn text(v: &Value, ptr: &str) -> Option<String> {
    v.pointer(ptr)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn address(v: &Value) -> Option<String> {
    text(v, "/emailAddress/address")
        .filter(|e| e.contains('@'))
        .map(|e| e.to_ascii_lowercase())
}

fn naive(v: &Value) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(&text(v, "/dateTime")?, "%Y-%m-%dT%H:%M:%S%.f").ok()
}

fn when(v: &Value, all_day: bool) -> Option<DateTime<Utc>> {
    let n = naive(v)?;
    if all_day {
        return Some(day_range(n.date()).0);
    }
    zoned_to_utc(n, text(v, "/timeZone").as_deref())
}

/// Graph 일정 → [`Event`].
pub fn event(v: &Value) -> Option<Event> {
    let all_day = v.get("isAllDay").and_then(Value::as_bool) == Some(true);
    Some(Event {
        uid: text(v, "/id")?,
        recurrence_id: None,
        occurrence: None,
        summary: text(v, "/subject"),
        description: text(v, "/bodyPreview"),
        location: text(v, "/location/displayName"),
        start: when(v.get("start")?, all_day)?,
        end: v.get("end").and_then(|e| when(e, all_day)),
        all_day,
        status: (v.get("isCancelled").and_then(Value::as_bool) == Some(true))
            .then(|| "CANCELLED".to_string()),
        updated: text(v, "/lastModifiedDateTime")
            .and_then(|t| DateTime::parse_from_rfc3339(&t).ok())
            .map(|t| t.to_utc()),
        attendees: v
            .get("attendees")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|a| a.get("type").and_then(Value::as_str) != Some("resource"))
            .filter_map(address)
            .collect(),
        organizer: v.get("organizer").and_then(address),
    })
}

fn local(t: DateTime<Utc>) -> String {
    t.with_timezone(&TZ).format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn day(d: NaiveDate) -> String {
    format!("{d}T00:00:00")
}

fn at(w: When) -> Value {
    let t = match w {
        When::At(t) => local(t),
        When::Day(d) => day(d),
    };
    json!({"dateTime": t, "timeZone": TZ_NAME})
}

/// 만들기 · 고치기 본문. 참석자는 통째로 바꾼다.
pub(crate) fn body(f: &Fields) -> Value {
    let mut b = json!({});
    if let Some(t) = &f.title {
        b["subject"] = json!(t.trim());
    }
    if let Some(s) = f.start {
        b["start"] = at(s);
        b["end"] = at(ics::end_for(s, f.end));
        b["isAllDay"] = json!(matches!(s, When::Day(_)));
    } else if let Some(e) = f.end {
        b["end"] = at(e);
    }
    if let Some(l) = &f.location {
        b["location"] = json!({"displayName": l});
    }
    if let Some(d) = &f.description {
        b["body"] = json!({"contentType": "text", "content": d});
    }
    if let Some(a) = &f.attendees {
        b["attendees"] = json!(
            a.iter()
                .map(|e| json!({"emailAddress": {"address": e.trim().to_ascii_lowercase()}, "type": "required"}))
                .collect::<Vec<_>>()
        );
    }
    b
}

fn segment(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

fn not_found(id: &str) -> AppError {
    AppError::not_found(format!("event {id}"))
        .with_key("server.error.calendar_event_not_found", Default::default())
}

impl<'a> Graph<'a> {
    pub fn new(http: &'a dyn Http, token: &str) -> Self {
        Self {
            http,
            token: token.into(),
        }
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![
            ("Authorization".into(), format!("Bearer {}", self.token)),
            ("Prefer".into(), "outlook.timezone=\"UTC\"".into()),
        ]
    }

    pub async fn get(&self, url: &str) -> AppResult<Value> {
        self.http.request("GET", url, &self.headers(), None).await
    }

    /// `value` 를 `@odata.nextLink` 따라 모은다.
    pub async fn pages(&self, first: String) -> AppResult<Vec<Value>> {
        let mut out = Vec::new();
        let mut next = Some(first);
        for _ in 0..PAGES_MAX {
            let Some(url) = next.take() else { break };
            let v = self.get(&url).await?;
            out.extend(
                v.get("value")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            );
            next = text(&v, "/@odata.nextLink").filter(|n| n.starts_with(API));
        }
        Ok(out)
    }

    async fn send(&self, method: &str, url: &str, body: Option<Value>) -> AppResult<Value> {
        let r = self
            .http
            .exchange(method, url, &self.headers(), body.map(Body::Json))
            .await?;
        match r.status {
            200..=299 => Ok(r.json()),
            401 | 403 => Err(AppError::forbidden(format!("Graph {method}: {}", r.status))),
            404 => Err(not_found(url.rsplit('/').next().unwrap_or(url))),
            s => Err(AppError::unavailable(format!(
                "Graph {method} {s}: {}",
                tting_task_manager_scrub::scrubbed_line(&r.body, 200)
            ))),
        }
    }

    pub async fn calendars(&self) -> AppResult<Vec<Calendar>> {
        let all = self
            .pages(format!("{API}/me/calendars?$select=id,name&$top={PAGE}"))
            .await?;
        Ok(all
            .iter()
            .filter_map(|c| {
                Some(Calendar {
                    href: text(c, "/id")?,
                    name: text(c, "/name"),
                })
            })
            .collect())
    }

    pub async fn events(
        &self,
        calendar: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AppResult<Vec<Event>> {
        let url = format!(
            "{API}/me/calendars/{}/calendarView?startDateTime={}&endDateTime={}&$select={SELECT}&$top={PAGE}",
            segment(calendar),
            from.format("%Y-%m-%dT%H:%M:%SZ"),
            to.format("%Y-%m-%dT%H:%M:%SZ"),
        );
        Ok(self.pages(url).await?.iter().filter_map(event).collect())
    }

    pub async fn event(&self, id: &str) -> AppResult<Event> {
        let v = self
            .send(
                "GET",
                &format!("{API}/me/events/{}?$select={SELECT}", segment(id)),
                None,
            )
            .await?;
        event(&v).ok_or_else(|| not_found(id))
    }

    pub async fn create(&self, calendar: Option<&str>, f: &Fields) -> AppResult<Event> {
        ics::check(f, true)?;
        let url = match calendar {
            Some(c) => format!("{API}/me/calendars/{}/events", segment(c)),
            None => format!("{API}/me/events"),
        };
        let v = self.send("POST", &url, Some(body(f))).await?;
        event(&v).ok_or_else(|| AppError::internal("created event did not parse"))
    }

    pub async fn update(&self, id: &str, f: &Fields) -> AppResult<Event> {
        ics::check(f, false)?;
        let v = self
            .send(
                "PATCH",
                &format!("{API}/me/events/{}", segment(id)),
                Some(body(f)),
            )
            .await?;
        event(&v).ok_or_else(|| AppError::internal("updated event did not parse"))
    }

    pub async fn delete(&self, id: &str) -> AppResult<()> {
        self.send("DELETE", &format!("{API}/me/events/{}", segment(id)), None)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_events() {
        let e = event(&json!({
            "id": "AAMk/a+b=", "subject": "주간 회의", "bodyPreview": "안건",
            "start": {"dateTime": "2026-12-16T01:00:00.0000000", "timeZone": "UTC"},
            "end": {"dateTime": "2026-12-16T02:00:00.0000000", "timeZone": "UTC"},
            "isAllDay": false, "isCancelled": false,
            "lastModifiedDateTime": "2026-12-15T01:00:00Z",
            "location": {"displayName": "3층"},
            "organizer": {"emailAddress": {"address": "Me@Acme.com"}},
            "attendees": [{"type": "required", "emailAddress": {"address": "Bob@Acme.com"}}, {"type": "resource", "emailAddress": {"address": "room@acme.com"}}]
        }))
        .unwrap();
        assert_eq!(e.start.to_rfc3339(), "2026-12-16T01:00:00+00:00");
        assert_eq!(e.attendees, vec!["bob@acme.com"]);
        assert_eq!(e.organizer.as_deref(), Some("me@acme.com"));
        assert_eq!(e.status, None);
        let d = event(&json!({"id": "d", "isAllDay": true, "start": {"dateTime": "2026-12-24T00:00:00.0000000", "timeZone": "UTC"}})).unwrap();
        assert!(d.all_day);
        assert_eq!(
            d.start,
            day_range(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()).0
        );
        assert_eq!(segment("AAMk/a+b="), "AAMk%2Fa%2Bb%3D");
    }

    #[test]
    fn bodies() {
        let b = body(&Fields {
            title: Some("점심".into()),
            start: Some(When::At("2026-12-16T03:00:00Z".parse().unwrap())),
            attendees: Some(vec!["Kim@Acme.com".into()]),
            ..Default::default()
        });
        assert_eq!(
            b["start"],
            json!({"dateTime": "2026-12-16T12:00:00", "timeZone": "Asia/Seoul"})
        );
        assert_eq!(b["end"]["dateTime"], "2026-12-16T13:00:00");
        assert_eq!(b["isAllDay"], false);
        assert_eq!(b["attendees"][0]["emailAddress"]["address"], "kim@acme.com");
    }
}
