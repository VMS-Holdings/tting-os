//! Google 캘린더 MCP(`calendarmcp.googleapis.com/mcp/v1`) 도구로 읽고 쓴다.
//! 도구는 시각을 오프셋 없는 현지 시각 + `timeZone` 으로 받는다(도구 설명의 규칙).

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::time::{TZ, TZ_NAME, zoned_to_utc};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{Http, Session};

use crate::dav::Calendar;
use crate::ics::{self, Event, Fields, When};

pub const SOURCE: &str = "gcal";
const PAGE: u32 = 250;
const PAGES_MAX: usize = 20;

pub struct Google<'a> {
    s: Session<'a>,
}

fn local(t: DateTime<Utc>) -> String {
    t.with_timezone(&TZ).format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn day(d: NaiveDate) -> String {
    format!("{d}T00:00:00")
}

fn text(v: &Value, k: &str) -> Option<String> {
    v.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn email(v: &Value) -> Option<String> {
    text(v, "email")
        .filter(|e| e.contains('@'))
        .map(|e| e.to_ascii_lowercase())
}

fn when(v: &Value) -> Option<(DateTime<Utc>, bool)> {
    if let Some(d) = text(v, "date") {
        let d = NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()?;
        return Some((tting_task_manager_base::time::day_range(d).0, true));
    }
    let t = text(v, "dateTime")?;
    if let Ok(t) = DateTime::parse_from_rfc3339(&t) {
        return Some((t.to_utc(), false));
    }
    let n = NaiveDateTime::parse_from_str(&t, "%Y-%m-%dT%H:%M:%S").ok()?;
    zoned_to_utc(n, text(v, "timeZone").as_deref()).map(|t| (t, false))
}

/// Google 일정 → [`Event`]. 반복 일정은 회차마다 ID 가 달라 `uid` 하나로 충분하다.
pub fn event(v: &Value) -> Option<Event> {
    let (start, all_day) = when(v.get("start")?)?;
    Some(Event {
        uid: text(v, "id")?,
        recurrence_id: None,
        occurrence: None,
        summary: text(v, "summary"),
        description: text(v, "description"),
        location: text(v, "location"),
        start,
        end: v.get("end").and_then(when).map(|(t, _)| t),
        all_day,
        status: text(v, "status").map(|s| s.to_ascii_uppercase()),
        updated: text(v, "updated")
            .and_then(|u| DateTime::parse_from_rfc3339(&u).ok())
            .map(|t| t.to_utc()),
        attendees: v
            .get("attendees")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|a| a.get("resource").and_then(Value::as_bool) != Some(true))
            .filter_map(email)
            .collect(),
        organizer: v.get("organizer").and_then(email),
    })
}

fn not_found(id: &str) -> AppError {
    AppError::not_found(format!("event {id}"))
        .with_key("server.error.calendar_event_not_found", Default::default())
}

/// 만들기 · 고치기 인자: 제목 · 시각 · 장소 · 설명.
fn field_args(f: &Fields, args: &mut Value) {
    if let Some(t) = &f.title {
        args["summary"] = json!(t.trim());
    }
    if let Some(s) = f.start {
        let (a, b, all_day) = match (s, ics::end_for(s, f.end)) {
            (When::Day(a), When::Day(b)) => (day(a), day(b), true),
            (When::At(a), When::At(b)) => (local(a), local(b), false),
            (When::At(a), When::Day(b)) => (local(a), day(b), false),
            (When::Day(a), When::At(b)) => (day(a), local(b), false),
        };
        args["startTime"] = json!(a);
        args["endTime"] = json!(b);
        args["allDay"] = json!(all_day);
        args["timeZone"] = json!(TZ_NAME);
    } else if let Some(e) = f.end {
        args["endTime"] = json!(match e {
            When::At(t) => local(t),
            When::Day(d) => day(d),
        });
        args["timeZone"] = json!(TZ_NAME);
    }
    if let Some(l) = &f.location {
        args["location"] = json!(l);
    }
    if let Some(d) = &f.description {
        args["description"] = json!(d);
    }
}

fn people(emails: &[String]) -> Value {
    json!(
        emails
            .iter()
            .map(|e| json!({"email": e.trim().to_ascii_lowercase()}))
            .collect::<Vec<_>>()
    )
}

impl<'a> Google<'a> {
    pub async fn open(http: &'a dyn Http, mcp_url: &str, token: &str) -> AppResult<Self> {
        Ok(Self {
            s: Session::open(http, mcp_url, token).await?,
        })
    }

    pub async fn calendars(&mut self) -> AppResult<Vec<Calendar>> {
        let v = self
            .s
            .call("list_calendars", json!({"pageSize": PAGE}))
            .await?;
        Ok(v.get("calendars")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some(Calendar {
                    href: text(c, "id")?,
                    name: text(c, "summary"),
                })
            })
            .collect())
    }

    pub async fn events(
        &mut self,
        calendar: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> AppResult<Vec<Event>> {
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        for _ in 0..PAGES_MAX {
            let mut args = json!({
                "calendarId": calendar,
                "startTime": local(from),
                "endTime": local(to),
                "timeZone": TZ_NAME,
                "pageSize": PAGE,
                "orderBy": "startTime",
            });
            if let Some(p) = &page {
                args["pageToken"] = json!(p);
            }
            let v = self.s.call("list_events", args).await?;
            out.extend(
                v.get("events")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(event),
            );
            page = text(&v, "nextPageToken");
            if page.is_none() {
                break;
            }
        }
        Ok(out)
    }

    pub async fn get(&mut self, calendar: &str, id: &str) -> AppResult<Event> {
        let v = self
            .s
            .call("get_event", json!({"calendarId": calendar, "eventId": id}))
            .await?;
        event(&v).ok_or_else(|| not_found(id))
    }

    pub async fn create(&mut self, calendar: &str, f: &Fields) -> AppResult<Event> {
        ics::check(f, true)?;
        let mut args = json!({"calendarId": calendar});
        field_args(f, &mut args);
        if let Some(a) = &f.attendees {
            args["attendees"] = people(a);
        }
        let v = self.s.call("create_event", args).await?;
        event(&v).ok_or_else(|| AppError::internal("created event did not parse"))
    }

    pub async fn update(&mut self, calendar: &str, id: &str, f: &Fields) -> AppResult<Event> {
        ics::check(f, false)?;
        let mut args = json!({"calendarId": calendar, "eventId": id});
        field_args(f, &mut args);
        if let Some(want) = &f.attendees {
            let want: Vec<String> = want.iter().map(|e| e.trim().to_ascii_lowercase()).collect();
            let have = self.get(calendar, id).await?.attendees;
            let added: Vec<String> = want.iter().filter(|e| !have.contains(e)).cloned().collect();
            let removed: Vec<&String> = have.iter().filter(|e| !want.contains(e)).collect();
            if !added.is_empty() {
                args["addedAttendees"] = people(&added);
            }
            if !removed.is_empty() {
                args["removedAttendeeEmails"] = json!(removed);
            }
        }
        let v = self.s.call("update_event", args).await?;
        event(&v).ok_or_else(|| AppError::internal("updated event did not parse"))
    }

    pub async fn delete(&mut self, calendar: &str, id: &str) -> AppResult<()> {
        self.s
            .call(
                "delete_event",
                json!({"calendarId": calendar, "eventId": id}),
            )
            .await?;
        Ok(())
    }
}

/// 쓰기 RPC 의 `href`: `<캘린더 ID>/<일정 ID>`. 일정 ID 에는 `/` 가 없다.
pub fn href(calendar: &str, id: &str) -> String {
    format!("{calendar}/{id}")
}

/// 일정 ID 에서 iCal UID 와 회차를 얻는다. Google 에서 만든 일정만 맞고, MCP 는 UID 를 따로 주지 않는다.
/// <https://developers.google.com/workspace/calendar/api/concepts/events-calendars>
pub fn ical_key(id: &str) -> String {
    let (base, at) = id.rsplit_once('_').unwrap_or((id, ""));
    let day = chrono::NaiveDate::parse_from_str(at, "%Y%m%d").ok();
    let at = match day {
        Some(d) => ics::stamp(tting_task_manager_base::time::day_range(d).0),
        None => at.to_string(),
    };
    let dated = at.len() == 16 && at.ends_with('Z');
    match dated {
        true => format!("{base}@google.com/{at}"),
        false => format!("{id}@google.com"),
    }
}

pub fn split_href(href: &str) -> AppResult<(&str, &str)> {
    href.rsplit_once('/')
        .filter(|(c, e)| !c.is_empty() && !e.is_empty())
        .ok_or_else(|| not_found(href))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_events() {
        let e = event(&json!({
            "id": "ev1_20261216T010000Z",
            "summary": "주간 회의",
            "status": "confirmed",
            "start": {"dateTime": "2026-12-16T10:00:00+09:00"},
            "end": {"dateTime": "2026-12-16T11:00:00", "timeZone": "Asia/Seoul"},
            "updated": "2026-12-15T01:00:00.000Z",
            "organizer": {"email": "Me@Acme.com"},
            "attendees": [{"email": "Bob@Acme.com"}, {"email": "room@resource.calendar.google.com", "resource": true}]
        }))
        .unwrap();
        assert_eq!(e.start.to_rfc3339(), "2026-12-16T01:00:00+00:00");
        assert_eq!(e.end.unwrap().to_rfc3339(), "2026-12-16T02:00:00+00:00");
        assert_eq!(e.attendees, vec!["bob@acme.com"]);
        assert_eq!(e.organizer.as_deref(), Some("me@acme.com"));
        assert_eq!(e.status.as_deref(), Some("CONFIRMED"));
        let all_day = event(
            &json!({"id": "d", "start": {"date": "2026-12-24"}, "end": {"date": "2026-12-25"}}),
        )
        .unwrap();
        assert!(all_day.all_day);
        assert!(event(&json!({"id": "x"})).is_none());
    }

    #[test]
    fn args_use_local_time() {
        let f = Fields {
            title: Some(" 점심 ".into()),
            start: Some(When::At("2026-12-16T03:00:00Z".parse().unwrap())),
            ..Default::default()
        };
        let mut a = json!({});
        field_args(&f, &mut a);
        assert_eq!(a["summary"], "점심");
        assert_eq!(a["startTime"], "2026-12-16T12:00:00");
        assert_eq!(a["endTime"], "2026-12-16T13:00:00");
        assert_eq!(a["timeZone"], "Asia/Seoul");
        let d = Fields {
            start: Some(When::Day(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap())),
            ..Default::default()
        };
        let mut a = json!({});
        field_args(&d, &mut a);
        assert_eq!(
            (a["startTime"].as_str(), a["endTime"].as_str()),
            (Some("2026-12-24T00:00:00"), Some("2026-12-25T00:00:00"))
        );
        assert_eq!(a["allDay"], true);
        assert_eq!(
            split_href("me@acme.com/ev1").unwrap(),
            ("me@acme.com", "ev1")
        );
        assert!(split_href("ev1").is_err());
    }
}
