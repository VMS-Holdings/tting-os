//! iCalendar(RFC 5545) `VEVENT` 읽기 · 만들기 · 고치기. 고칠 때는 바꾼 속성만 갈아 끼워 반복 규칙 · 알림 같은 나머지를 지킨다.

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};

const LINE_MAX: usize = 75;
const PRODID: &str = "-//tting//tting-task-manager//EN";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub uid: String,
    pub recurrence_id: Option<String>,
    /// 이 회차가 원래 시작하던 시각. 반복 일정만 있다.
    #[serde(skip)]
    pub occurrence: Option<DateTime<Utc>>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
    pub all_day: bool,
    pub status: Option<String>,
    pub updated: Option<DateTime<Utc>>,
    /// 소문자 이메일
    pub attendees: Vec<String>,
    pub organizer: Option<String>,
}

impl Event {
    /// 반복 일정의 회차는 UID 가 같아 회차 시각을 붙인다.
    pub fn source_id(&self) -> String {
        match &self.recurrence_id {
            Some(r) => format!("{}/{r}", self.uid),
            None => self.uid.clone(),
        }
    }

    /// 어느 길로 받든 같은 일정이면 같은 값(iCal UID 와 회차의 UTC 시각).
    pub fn key(&self) -> String {
        match self.occurrence {
            Some(t) => format!("{}/{}", self.uid, stamp(t)),
            None => self.uid.clone(),
        }
    }
}

/// 일정 시각: 시각 또는 하루 종일 날짜.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum When {
    At(DateTime<Utc>),
    Day(NaiveDate),
}

/// 만들기 · 고치기 값. 고치기에서 `None` 은 그대로 둔다.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Fields {
    pub title: Option<String>,
    pub start: Option<When>,
    pub end: Option<When>,
    pub location: Option<String>,
    pub description: Option<String>,
    pub attendees: Option<Vec<String>>,
}

/// 속성 하나: (이름, 매개변수, 값).
pub(crate) type Prop = (String, Vec<(String, String)>, String);

/// 접힌 줄 펴기 (줄 머리 공백 · 탭은 앞 줄에 이어짐).
pub(crate) fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match (line.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// `NAME;P=V;...:VALUE` → (이름, 매개변수, 값). 따옴표 안 `:` 은 건너뛴다.
pub(crate) fn split_prop(line: &str) -> Option<Prop> {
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

pub(crate) fn param<'a>(params: &'a [(String, String)], k: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(pk, _)| pk == k)
        .map(|(_, v)| v.as_str())
}

fn unescape(v: &str) -> String {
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

fn escape(v: &str) -> String {
    v.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
}

/// DTSTART · DTEND 값 → (UTC 시각, 하루 종일).
pub(crate) fn parse_time(
    value: &str,
    params: &[(String, String)],
) -> Option<(DateTime<Utc>, bool)> {
    let v = value.trim();
    if param(params, "VALUE") == Some("DATE") || v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((tting_task_manager_base::time::day_range(d).0, true));
    }
    if let Some(z) = v.strip_suffix('Z') {
        let t = NaiveDateTime::parse_from_str(z, "%Y%m%dT%H%M%S").ok()?;
        return Some((Utc.from_utc_datetime(&t), false));
    }
    let t = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    tting_task_manager_base::time::zoned_to_utc(t, param(params, "TZID")).map(|t| (t, false))
}

fn mail(v: &str) -> Option<String> {
    let v = v.trim();
    let addr = v
        .strip_prefix("mailto:")
        .or_else(|| v.strip_prefix("MAILTO:"))
        .unwrap_or(v);
    addr.contains('@').then(|| addr.to_ascii_lowercase())
}

/// 일정 원문 하나(`VCALENDAR`)의 `VEVENT` 전부. 시작 시각이 없는 것은 버린다.
pub fn parse(text: &str) -> Vec<Event> {
    components(&unfold(text))
        .iter()
        .filter_map(|p| event(p))
        .collect()
}

/// `VEVENT` 마다 속성. 알림 같은 안쪽 구성요소는 뺀다.
pub(crate) fn components(lines: &[String]) -> Vec<Vec<Prop>> {
    let mut out = Vec::new();
    let mut cur: Option<Vec<Prop>> = None;
    let mut depth = 0usize;
    for line in lines {
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN:VEVENT" {
            cur = Some(Vec::new());
            depth = 0;
            continue;
        }
        let Some(props) = cur.as_mut() else { continue };
        if upper.starts_with("BEGIN:") {
            depth += 1;
            continue;
        }
        if upper.starts_with("END:") {
            if depth > 0 {
                depth -= 1;
                continue;
            }
            if upper == "END:VEVENT"
                && let Some(e) = cur.take()
            {
                out.push(e);
            }
            continue;
        }
        if depth == 0
            && let Some(p) = split_prop(line)
        {
            props.push(p);
        }
    }
    out
}

pub(crate) fn event(props: &[Prop]) -> Option<Event> {
    let get = |n: &str| props.iter().find(|(k, _, _)| k == n);
    let text = |n: &str| {
        get(n)
            .map(|(_, _, v)| unescape(v))
            .filter(|s| !s.trim().is_empty())
    };
    let (start, all_day) = get("DTSTART").and_then(|(_, p, v)| parse_time(v, p))?;
    let end = get("DTEND")
        .and_then(|(_, p, v)| parse_time(v, p))
        .map(|t| t.0)
        .or_else(|| get("DURATION").and_then(|(_, _, v)| Some(start + duration(v)?)));
    let updated = get("LAST-MODIFIED")
        .or_else(|| get("DTSTAMP"))
        .and_then(|(_, p, v)| parse_time(v, p))
        .map(|t| t.0);
    let mut attendees: Vec<String> = props
        .iter()
        .filter(|(k, _, _)| k == "ATTENDEE")
        .filter_map(|(_, _, v)| mail(v))
        .collect();
    attendees.sort();
    attendees.dedup();
    Some(Event {
        uid: text("UID")?,
        recurrence_id: get("RECURRENCE-ID").map(|(_, _, v)| v.trim().to_string()),
        occurrence: get("RECURRENCE-ID")
            .and_then(|(_, p, v)| parse_time(v, p))
            .map(|t| t.0),
        summary: text("SUMMARY"),
        description: text("DESCRIPTION"),
        location: text("LOCATION"),
        start,
        end,
        all_day,
        status: text("STATUS"),
        updated,
        attendees,
        organizer: get("ORGANIZER").and_then(|(_, _, v)| mail(v)),
    })
}

/// `PT1H30M` · `P1D` · `P2W`.
fn duration(v: &str) -> Option<chrono::Duration> {
    let v = v.trim().trim_start_matches('+').strip_prefix('P')?;
    let mut total = 0i64;
    let mut n = 0i64;
    for c in v.chars() {
        let unit = match c {
            'T' => continue,
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(i64::from(c.to_digit(10)?))?;
                continue;
            }
            'W' => 604_800,
            'D' => 86_400,
            'H' => 3_600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    chrono::Duration::try_seconds(total)
}

pub(crate) fn stamp(t: DateTime<Utc>) -> String {
    t.format("%Y%m%dT%H%M%SZ").to_string()
}

fn when_line(name: &str, w: When) -> String {
    match w {
        When::At(t) => format!("{name}:{}", stamp(t)),
        When::Day(d) => format!("{name};VALUE=DATE:{}", d.format("%Y%m%d")),
    }
}

/// 75 옥텟마다 접는다(글자 중간에서 자르지 않는다).
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > LINE_MAX {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += n;
    }
    out
}

pub(crate) fn check(f: &Fields, need_start: bool) -> AppResult<()> {
    let bad = |m: &str| {
        AppError::invalid(m.to_string())
            .with_key("server.error.calendar_event_invalid", Default::default())
    };
    if need_start && f.start.is_none() {
        return Err(bad("start is required"));
    }
    if need_start && f.title.as_deref().is_none_or(|t| t.trim().is_empty()) {
        return Err(bad("title is required"));
    }
    match (f.start, f.end) {
        (Some(When::At(a)), Some(When::At(b))) if b < a => Err(bad("end is before start")),
        (Some(When::Day(a)), Some(When::Day(b))) if b < a => Err(bad("end is before start")),
        (Some(When::At(_)), Some(When::Day(_))) | (Some(When::Day(_)), Some(When::At(_))) => {
            Err(bad("start and end must both be times or both be dates"))
        }
        _ => Ok(()),
    }
}

/// 하루 종일 일정의 DTEND 는 다음 날(배타)이다.
pub(crate) fn end_for(start: When, end: Option<When>) -> When {
    match (start, end) {
        (When::Day(s), None) => When::Day(s.succ_opt().unwrap_or(s)),
        (When::Day(_), Some(When::Day(e))) => When::Day(e.succ_opt().unwrap_or(e)),
        (When::At(s), None) => When::At(s + chrono::Duration::hours(1)),
        (_, Some(e)) => e,
    }
}

fn field_lines(f: &Fields) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(t) = &f.title {
        out.push(format!("SUMMARY:{}", escape(t.trim())));
    }
    if let Some(s) = f.start {
        out.push(when_line("DTSTART", s));
        out.push(when_line("DTEND", end_for(s, f.end)));
    } else if let Some(e) = f.end {
        out.push(when_line("DTEND", e));
    }
    if let Some(l) = f.location.as_deref().filter(|l| !l.trim().is_empty()) {
        out.push(format!("LOCATION:{}", escape(l.trim())));
    }
    if let Some(d) = f.description.as_deref().filter(|d| !d.trim().is_empty()) {
        out.push(format!("DESCRIPTION:{}", escape(d.trim())));
    }
    for a in f.attendees.iter().flatten() {
        if let Some(m) = mail(a) {
            out.push(format!("ATTENDEE;RSVP=TRUE:mailto:{m}"));
        }
    }
    out
}

/// 새 일정 원문.
pub fn build(uid: &str, f: &Fields, now: DateTime<Utc>) -> AppResult<String> {
    check(f, true)?;
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        format!("PRODID:{PRODID}"),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{}", stamp(now)),
    ];
    lines.extend(field_lines(f));
    lines.extend(["END:VEVENT".to_string(), "END:VCALENDAR".into()]);
    Ok(lines
        .iter()
        .map(|l| fold(l))
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\r\n")
}

/// 바꾼 속성만 갈아 끼운다. 반복 회차(`RECURRENCE-ID` 있는 VEVENT)는 건드리지 않는다.
pub fn patch(text: &str, f: &Fields, now: DateTime<Utc>) -> AppResult<String> {
    check(f, false)?;
    let mut replaced: Vec<&str> = Vec::new();
    if f.title.is_some() {
        replaced.push("SUMMARY");
    }
    if f.start.is_some() {
        replaced.extend(["DTSTART", "DTEND", "DURATION"]);
    } else if f.end.is_some() {
        replaced.extend(["DTEND", "DURATION"]);
    }
    if f.location.is_some() {
        replaced.push("LOCATION");
    }
    if f.description.is_some() {
        replaced.push("DESCRIPTION");
    }
    if f.attendees.is_some() {
        replaced.push("ATTENDEE");
    }
    let lines = unfold(text);
    let mut out: Vec<String> = Vec::new();
    let (mut in_event, mut depth, mut master, mut done, mut sequence) =
        (false, 0usize, false, false, 0u32);
    let mut pending: Vec<String> = Vec::new();
    for line in lines.iter().filter(|l| !l.is_empty()) {
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN:VEVENT" && !done {
            in_event = true;
            depth = 0;
            pending = vec![line.clone()];
            continue;
        }
        if !in_event {
            out.push(line.clone());
            continue;
        }
        if upper.starts_with("BEGIN:") {
            depth += 1;
        } else if upper.starts_with("END:") && depth > 0 {
            depth -= 1;
        } else if upper == "END:VEVENT" {
            in_event = false;
            if master {
                pending.retain(|l| {
                    let name = split_prop(l).map(|p| p.0).unwrap_or_default();
                    !matches!(name.as_str(), "SEQUENCE" | "DTSTAMP" | "LAST-MODIFIED")
                });
                pending.push(format!("SEQUENCE:{}", sequence + 1));
                pending.push(format!("DTSTAMP:{}", stamp(now)));
                pending.push(format!("LAST-MODIFIED:{}", stamp(now)));
                pending.extend(field_lines(f));
                done = true;
            }
            pending.push(line.clone());
            out.append(&mut pending);
            master = false;
            continue;
        }
        if depth == 0
            && let Some((name, _, value)) = split_prop(line)
        {
            if name == "RECURRENCE-ID" {
                master = false;
                pending.push(line.clone());
                continue;
            }
            if name == "UID" {
                master = !pending
                    .iter()
                    .any(|l| l.to_ascii_uppercase().starts_with("RECURRENCE-ID"));
            }
            if name == "SEQUENCE" {
                sequence = value.trim().parse().unwrap_or(0);
            }
            if replaced.contains(&name.as_str()) {
                continue;
            }
        }
        pending.push(line.clone());
    }
    if !done {
        return Err(
            AppError::not_found("no event to change in this calendar object")
                .with_key("server.error.calendar_event_not_found", Default::default()),
        );
    }
    Ok(out.iter().map(|l| fold(l)).collect::<Vec<_>>().join("\r\n") + "\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAVER: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:Asia/Seoul\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\nTZOFFSETFROM:+0900\r\nTZOFFSETTO:+0900\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:abc-1\r\nDTSTAMP:20261201T000000Z\r\nDTSTART;TZID=Asia/Seoul:20261216T100000\r\nDTEND;TZID=Asia/Seoul:20261216T110000\r\nSUMMARY:주간 회의\\, 1차\r\nLOCATION:3층\r\nORGANIZER;CN=Kim:mailto:Kim@Example.com\r\nATTENDEE;CN=\"Lee, J\";PARTSTAT=ACCEPTED:mailto:lee@example.com\r\nATTENDEE:mailto:kim@example.com\r\nRRULE:FREQ=WEEKLY\r\nSEQUENCE:2\r\nBEGIN:VALARM\r\nTRIGGER:-PT10M\r\nACTION:DISPLAY\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    #[test]
    fn parses_naver_event() {
        let es = parse(NAVER);
        assert_eq!(es.len(), 1);
        let e = &es[0];
        assert_eq!(e.uid, "abc-1");
        assert_eq!(e.summary.as_deref(), Some("주간 회의, 1차"));
        assert_eq!(e.start, at("2026-12-16T01:00:00Z"));
        assert_eq!(e.end, Some(at("2026-12-16T02:00:00Z")));
        assert!(!e.all_day);
        assert_eq!(e.attendees, vec!["kim@example.com", "lee@example.com"]);
        assert_eq!(e.organizer.as_deref(), Some("kim@example.com"));
        assert_eq!(e.source_id(), "abc-1");
    }

    #[test]
    fn all_day_and_folded() {
        let t = "BEGIN:VEVENT\nUID:d1\nDTSTART;VALUE=DATE:20261225\nSUMMARY:크리스\n 마스\nEND:VEVENT\nBEGIN:VEVENT\nUID:x\nEND:VEVENT\n";
        let es = parse(t);
        assert_eq!(es.len(), 1, "시작 없는 일정은 버린다");
        assert!(es[0].all_day);
        assert_eq!(es[0].summary.as_deref(), Some("크리스마스"));
        assert_eq!(es[0].start, at("2026-12-24T15:00:00Z"));
    }

    #[test]
    fn builds_and_reads_back() {
        let f = Fields {
            title: Some("점심; 약속".into()),
            start: Some(When::At(at("2026-12-17T03:00:00Z"))),
            end: None,
            location: Some("강남".into()),
            description: Some("두 줄\n설명".into()),
            attendees: Some(vec!["Kim@Example.com".into(), "nope".into()]),
        };
        let text = build("u-1", &f, at("2026-12-15T00:00:00Z")).unwrap();
        assert!(
            text.contains("\r\nDTEND:20261217T040000Z\r\n"),
            "끝이 없으면 한 시간"
        );
        let e = &parse(&text)[0];
        assert_eq!(e.summary.as_deref(), Some("점심; 약속"));
        assert_eq!(e.description.as_deref(), Some("두 줄\n설명"));
        assert_eq!(e.attendees, vec!["kim@example.com"]);
        let day = Fields {
            title: Some("휴가".into()),
            start: Some(When::Day(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap())),
            end: Some(When::Day(NaiveDate::from_ymd_opt(2026, 12, 26).unwrap())),
            ..Default::default()
        };
        let text = build("u-2", &day, at("2026-12-15T00:00:00Z")).unwrap();
        assert!(text.contains("DTEND;VALUE=DATE:20261227"), "끝 날짜는 배타");
        assert!(build("u", &Fields::default(), Utc::now()).is_err());
        let back = Fields {
            title: Some("x".into()),
            start: Some(When::At(at("2026-12-17T03:00:00Z"))),
            end: Some(When::At(at("2026-12-17T02:00:00Z"))),
            ..Default::default()
        };
        assert!(build("u", &back, Utc::now()).is_err());
    }

    #[test]
    fn long_lines_fold() {
        let f = Fields {
            title: Some("가".repeat(60)),
            start: Some(When::At(at("2026-12-17T03:00:00Z"))),
            ..Default::default()
        };
        let text = build("u", &f, Utc::now()).unwrap();
        assert!(text.split("\r\n").all(|l| l.len() <= LINE_MAX));
        assert_eq!(parse(&text)[0].summary, f.title);
    }

    #[test]
    fn patch_keeps_rest() {
        let f = Fields {
            title: Some("바뀐 회의".into()),
            start: Some(When::At(at("2026-12-16T05:00:00Z"))),
            ..Default::default()
        };
        let out = patch(NAVER, &f, at("2026-12-15T00:00:00Z")).unwrap();
        assert!(out.contains("RRULE:FREQ=WEEKLY"));
        assert!(out.contains("BEGIN:VALARM"));
        assert!(out.contains("SEQUENCE:3"));
        assert!(out.contains("BEGIN:VTIMEZONE"));
        let e = &parse(&out)[0];
        assert_eq!(e.summary.as_deref(), Some("바뀐 회의"));
        assert_eq!(e.start, at("2026-12-16T05:00:00Z"));
        assert_eq!(e.end, Some(at("2026-12-16T06:00:00Z")));
        assert_eq!(e.location.as_deref(), Some("3층"), "안 바꾼 것은 그대로");
        assert_eq!(e.attendees.len(), 2);
        let none = patch("BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n", &f, Utc::now()).unwrap_err();
        assert_eq!(none.key(), Some("server.error.calendar_event_not_found"));
    }
}
