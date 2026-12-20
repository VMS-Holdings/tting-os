//! 구독한 캘린더 주소의 일정(ICS). 반복 일정은 서버가 펴 주지 않아 여기서 편다.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use rrule::{RRule, RRuleSet, Unvalidated};
use tting_task_manager_base::time::{TZ, day_range, kst_date, zone};

use crate::ics::{Event, Prop, components, event, param, parse_time, split_prop, stamp, unfold};

pub const SOURCE: &str = tting_task_manager_accounts::providers::ICS;
/// 일정 하나에서 펴는 회차 수.
const OCCURRENCES_MAX: u16 = 1000;
const EVENTS_MAX: usize = 20_000;

/// 원문의 시간대 이름을 아는 것으로 바꾸는 표. `X-WR-TIMEZONE` 은 시간대 없는 시각에 쓴다.
struct Zones {
    default: Tz,
    named: HashMap<String, Tz>,
}

fn offset_zone(v: &str) -> Option<Tz> {
    let (sign, rest) = v.trim().split_at_checked(1)?;
    let hours: i32 = rest.get(..2)?.parse().ok()?;
    // `Etc/GMT` 는 부호가 반대다.
    let flipped = if sign == "-" { '+' } else { '-' };
    format!("Etc/GMT{flipped}{hours}").parse().ok()
}

impl Zones {
    fn read(lines: &[String]) -> Self {
        let mut default = None;
        let mut named = HashMap::new();
        let mut id: Option<String> = None;
        for line in lines {
            let Some((k, _, v)) = split_prop(line) else {
                continue;
            };
            match (k.as_str(), &id) {
                ("X-WR-TIMEZONE", _) => default = zone(&v),
                ("END", _) if v == "VTIMEZONE" => id = None,
                ("TZID", _) => {
                    named.extend(zone(&v).map(|z| (v.clone(), z)));
                    id = Some(v);
                }
                ("X-LIC-LOCATION", Some(n)) => {
                    named.extend(zone(&v).map(|z| (n.clone(), z)));
                }
                ("TZOFFSETTO", Some(n)) if !named.contains_key(n) => {
                    named.extend(offset_zone(&v).map(|z| (n.clone(), z)));
                }
                _ => {}
            }
        }
        Self {
            default: default.unwrap_or(TZ),
            named,
        }
    }

    fn of(&self, params: &[(String, String)]) -> Tz {
        let id = param(params, "TZID");
        id.and_then(|n| self.named.get(n).copied().or_else(|| zone(n)))
            .unwrap_or(self.default)
    }

    /// 시각 속성의 시간대를 IANA 이름으로 고친다.
    fn fix(&self, props: &mut [Prop]) {
        for (k, params, v) in props {
            let timed = ["DTSTART", "DTEND", "RECURRENCE-ID", "EXDATE", "RDATE"];
            if !timed.contains(&k.as_str())
                || v.ends_with('Z')
                || param(params, "VALUE") == Some("DATE")
            {
                continue;
            }
            let tz = self.of(params).name().to_string();
            params.retain(|(p, _)| p != "TZID");
            params.push(("TZID".into(), tz));
        }
    }
}

fn find<'a>(props: &'a [Prop], name: &str) -> Option<&'a Prop> {
    props.iter().find(|(k, _, _)| k == name)
}

/// `EXDATE` · `RDATE` 처럼 쉼표로 여럿인 시각. 기간(`시작/끝`)은 시작만 본다.
fn times(props: &[Prop], name: &str) -> Vec<DateTime<Utc>> {
    let named = props.iter().filter(|(k, _, _)| k == name);
    named
        .flat_map(|(_, p, v)| {
            v.split(',')
                .filter_map(move |t| parse_time(t.split('/').next()?, p))
        })
        .map(|t| t.0)
        .collect()
}

/// `UNTIL` 을 UTC 시각으로 맞춘다. 날짜만 있으면 그날 끝까지다.
fn rule_text(rule: &str, tz: Tz) -> Option<String> {
    let mut out = Vec::new();
    for part in rule.trim().split(';').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=')?;
        let k = k.to_ascii_uppercase();
        if k == "FREQ" && !["DAILY", "WEEKLY", "MONTHLY", "YEARLY"].contains(&v) {
            return None;
        }
        if k != "UNTIL" || v.ends_with('Z') {
            out.push(format!("{k}={v}"));
            continue;
        }
        let local = match v.len() {
            8 => format!("{v}T235959"),
            _ => v.to_string(),
        };
        let local = NaiveDateTime::parse_from_str(&local, "%Y%m%dT%H%M%S").ok()?;
        let until = tz.from_local_datetime(&local).latest()?.to_utc();
        out.push(format!("UNTIL={}", stamp(until)));
    }
    Some(out.join(";"))
}

/// 반복 규칙이 만드는 시작 시각. 일정이 생긴 시간대의 시계로 세어 서머타임을 따른다.
fn starts(
    e: &Event,
    props: &[Prop],
    tz: Tz,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Option<Vec<DateTime<Utc>>> {
    let tz = if e.all_day { TZ } else { tz };
    let wide = |t: DateTime<Utc>| t.with_timezone(&rrule::Tz::Tz(tz));
    let start = wide(e.start);
    let mut set = RRuleSet::new(start);
    for (_, _, v) in props.iter().filter(|(k, _, _)| k == "RRULE") {
        let rule: RRule<Unvalidated> = rule_text(v, tz)?.parse().ok()?;
        set = set.rrule(rule.validate(start).ok()?);
    }
    let found = set.after(wide(from)).before(wide(to)).all(OCCURRENCES_MAX);
    let mut out: Vec<DateTime<Utc>> = found.dates.iter().map(|d| d.to_utc()).collect();
    out.extend(times(props, "RDATE"));
    out.push(e.start);
    let gone: HashSet<DateTime<Utc>> = times(props, "EXDATE").into_iter().collect();
    out.retain(|t| !gone.contains(t) && *t >= from && *t < to);
    out.sort();
    out.dedup();
    Some(out)
}

fn at(e: &Event, t: DateTime<Utc>) -> Event {
    let length = e.end.map(|x| x - e.start);
    let id = match e.all_day {
        true => kst_date(t).format("%Y%m%d").to_string(),
        false => stamp(t),
    };
    Event {
        recurrence_id: Some(id),
        occurrence: Some(t),
        start: t,
        end: length.map(|l| {
            if e.all_day {
                day_range(kst_date(t + l)).0
            } else {
                t + l
            }
        }),
        ..e.clone()
    }
}

/// `[from, to)` 에 걸친 일정. 취소된 회차는 `CANCELLED` 상태로 남긴다.
pub fn expand(text: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Event> {
    let lines = unfold(text);
    let zones = Zones::read(&lines);
    let mut single = Vec::new();
    let mut repeats = Vec::new();
    let mut moved: HashSet<(String, DateTime<Utc>)> = HashSet::new();
    for mut props in components(&lines) {
        let tz =
            find(&props, "DTSTART").map_or(zones.default, |(_, p, v)| match v.ends_with('Z') {
                true => Tz::UTC,
                false => zones.of(p),
            });
        zones.fix(&mut props);
        let Some(mut e) = event(&props) else { continue };
        if let Some(t) = e.occurrence {
            moved.insert((e.uid.clone(), t));
            // CalDAV 서버가 편 회차와 같은 모양으로 맞춘다.
            e.recurrence_id = at(&e, t).recurrence_id;
            single.push(e);
        } else if find(&props, "RRULE").is_some() || find(&props, "RDATE").is_some() {
            repeats.push((e, props, tz));
        } else {
            single.push(e);
        }
    }
    let length = |e: &Event| {
        e.end
            .map_or(Duration::zero(), |x| (x - e.start).max(Duration::zero()))
    };
    let shown = |e: &Event| e.start < to && (e.start >= from || e.start + length(e) > from);
    let mut out: Vec<Event> = single.into_iter().filter(shown).collect();
    for (e, props, tz) in &repeats {
        // 읽지 못하는 규칙이면 처음 회차만이라도 보인다.
        let list = starts(e, props, *tz, from - length(e), to).unwrap_or_else(|| vec![e.start]);
        let new = list
            .into_iter()
            .filter(|t| !moved.contains(&(e.uid.clone(), *t)))
            .map(|t| at(e, t))
            .filter(shown);
        out.extend(new.take(EVENTS_MAX.saturating_sub(out.len())));
    }
    out.truncate(EVENTS_MAX);
    out.sort_by_key(|e| e.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn run(events: &str) -> Vec<(String, String)> {
        let text = format!(
            "BEGIN:VCALENDAR\r\nX-WR-TIMEZONE:Asia/Seoul\r\nBEGIN:VTIMEZONE\r\nTZID:Customized Time Zone\r\nBEGIN:STANDARD\r\nDTSTART:16010101T000000\r\nTZOFFSETFROM:+0900\r\nTZOFFSETTO:+0900\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n{events}END:VCALENDAR\r\n"
        );
        expand(&text, t("2026-03-01T00:00:00Z"), t("2026-04-01T00:00:00Z"))
            .iter()
            .map(|e| {
                (
                    e.start.to_rfc3339().replace(":00+00:00", "Z"),
                    e.summary.clone().unwrap_or_default(),
                )
            })
            .collect()
    }

    fn ev(body: &str) -> String {
        format!("BEGIN:VEVENT\r\n{body}\r\nEND:VEVENT\r\n")
    }

    fn times_of(v: &[(String, String)]) -> Vec<&str> {
        v.iter().map(|(t, _)| t.as_str()).collect()
    }

    #[test]
    fn weekly_follows_daylight_saving_with_changes() {
        let master = ev(
            "UID:w1\r\nSUMMARY:주간\r\nDTSTART;TZID=America/New_York:20260105T090000\r\nDTEND;TZID=America/New_York:20260105T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\nEXDATE;TZID=America/New_York:20260316T090000",
        );
        let moved = ev(
            "UID:w1\r\nSUMMARY:옮긴 주간\r\nRECURRENCE-ID;TZID=America/New_York:20260323T090000\r\nDTSTART;TZID=America/New_York:20260324T110000\r\nDTEND;TZID=America/New_York:20260324T120000",
        );
        let cancelled = ev(
            "UID:w1\r\nSTATUS:CANCELLED\r\nRECURRENCE-ID:20260330T130000Z\r\nDTSTART:20260330T130000Z",
        );
        let got = run(&format!("{master}{moved}{cancelled}"));
        assert_eq!(
            times_of(&got),
            [
                "2026-03-02T14:00Z",
                "2026-03-09T13:00Z",
                "2026-03-24T15:00Z",
                "2026-03-30T13:00Z"
            ],
            "서머타임이 시작되면 UTC 로 한 시간 당겨지고, 뺀 회차는 없고, 옮긴 회차는 새 시각이다"
        );
        assert_eq!(got[2].1, "옮긴 주간");
        assert_eq!(got[3].1, "");
    }

    #[test]
    fn zones_floating_and_until() {
        let got = run(&ev(
            "UID:a\r\nSUMMARY:a\r\nDTSTART:20260310T090000\r\nDURATION:PT30M",
        ));
        assert_eq!(
            times_of(&got),
            ["2026-03-10T00:00Z"],
            "시간대 없는 시각은 캘린더 시간대"
        );
        for tz in [
            "Korea Standard Time",
            "Customized Time Zone",
            "/freeassociation/Asia/Seoul",
        ] {
            let got = run(&ev(&format!(
                "UID:a\r\nDTSTART;TZID={tz}:20260310T090000\r\nRRULE:FREQ=DAILY;UNTIL=20260312"
            )));
            assert_eq!(
                times_of(&got),
                [
                    "2026-03-10T00:00Z",
                    "2026-03-11T00:00Z",
                    "2026-03-12T00:00Z"
                ],
                "{tz}"
            );
        }
        let got = run(&ev(
            "UID:a\r\nDTSTART:20260310T090000Z\r\nRRULE:FREQ=DAILY;COUNT=2\r\nRDATE:20260320T090000Z",
        ));
        assert_eq!(
            times_of(&got),
            [
                "2026-03-10T09:00Z",
                "2026-03-11T09:00Z",
                "2026-03-20T09:00Z"
            ]
        );
    }

    #[test]
    fn all_day_and_keys() {
        let text = format!(
            "BEGIN:VCALENDAR\r\n{}END:VCALENDAR\r\n",
            ev(
                "UID:d\r\nDTSTART;VALUE=DATE:20200304\r\nDTEND;VALUE=DATE:20200305\r\nRRULE:FREQ=YEARLY"
            )
        );
        let got = expand(&text, t("2026-03-01T00:00:00Z"), t("2026-04-01T00:00:00Z"));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].source_id(), "d/20260304");
        assert_eq!(got[0].key(), "d/20260303T150000Z");
        assert_eq!(got[0].end.unwrap(), t("2026-03-04T15:00:00Z"));
    }

    #[test]
    fn odd_rules_do_not_run_away() {
        let got = run(&ev(
            "UID:a\r\nDTSTART:20260301T000000Z\r\nRRULE:FREQ=SECONDLY",
        ));
        assert_eq!(got.len(), 1, "초마다 도는 규칙은 펴지 않는다");
        let got = run(&ev("UID:a\r\nDTSTART:20260301T000000Z\r\nRRULE:NOPE"));
        assert_eq!(got.len(), 1);
        let long = run(&ev(
            "UID:a\r\nDTSTART:20260227T000000Z\r\nDTEND:20260302T000000Z",
        ));
        assert_eq!(long.len(), 1, "창 앞에서 시작해 아직 안 끝난 일정");
    }
}
