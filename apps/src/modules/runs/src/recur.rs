//! 반복 주기: 요일·시각(UTC 로 저장), N분마다, cron 5칸(앱 시간대). 예약 Run 과 예약 프롬프트 작업이 같이 쓴다.

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::time::TZ;
use tting_task_manager_base::{AppError, AppResult};

/// 정해진 시각에서 이만큼 지나도록 못 돌았으면 그 회차는 건너뛴다
pub const WINDOW_MINUTES: i64 = 5;
const MIN_EVERY_MINUTES: i32 = 5;
const MAX_EVERY_MINUTES: i32 = 7 * 24 * 60;
/// cron 다음 시각을 이 날수 안에서만 찾는다 (2월 30일처럼 영영 안 오는 식을 끊는다)
const CRON_HORIZON_DAYS: i64 = 4 * 366;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Recur {
    /// UTC 요일(0=일)·분 — 화면이 내 시간대로 바꿔 보여 준다
    Weekly {
        weekdays: Vec<i32>,
        at_minute: i32,
    },
    Every {
        minutes: i32,
    },
    /// `분 시 일 월 요일`, 앱 시간대
    Cron {
        expr: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Wait,
    Fire,
    Skip,
}

impl Recur {
    pub fn validate(&self) -> AppResult<()> {
        match self {
            Recur::Weekly {
                weekdays,
                at_minute,
            } => {
                if weekdays.is_empty() || weekdays.iter().any(|d| !(0..7).contains(d)) {
                    return Err(AppError::invalid(
                        "pick at least one weekday 0 (Sun)–6 (Sat)",
                    ));
                }
                if !(0..1440).contains(at_minute) {
                    return Err(AppError::invalid("time must be 0–1439 minutes"));
                }
                Ok(())
            }
            Recur::Every { minutes } => {
                if !(MIN_EVERY_MINUTES..=MAX_EVERY_MINUTES).contains(minutes) {
                    return Err(AppError::invalid(format!(
                        "repeat interval must be {MIN_EVERY_MINUTES}–{MAX_EVERY_MINUTES} minutes"
                    )));
                }
                Ok(())
            }
            Recur::Cron { expr } => Cron::parse(expr).map(|_| ()),
        }
    }

    /// `last` = 마지막으로 돌았거나 건너뛴 때, 없으면 만든 때.
    pub fn decide(&self, last: DateTime<Utc>, now: DateTime<Utc>) -> Action {
        let Some(due) = self.next_after(last) else {
            return Action::Wait;
        };
        if due > now {
            Action::Wait
        } else if now - due < Duration::minutes(WINDOW_MINUTES) {
            Action::Fire
        } else {
            Action::Skip
        }
    }

    /// `after` 다음(같은 분 제외)에 오는 첫 회차
    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Recur::Every { minutes } => Some(after + Duration::minutes(i64::from(*minutes))),
            Recur::Weekly {
                weekdays,
                at_minute,
            } => {
                let start = floor_minute(after) + Duration::minutes(1);
                (0..8).find_map(|d| {
                    let day = start.date_naive() + Duration::days(d);
                    let at = Utc.from_utc_datetime(&day.and_hms_opt(0, 0, 0)?)
                        + Duration::minutes(i64::from(*at_minute));
                    let wd = day.weekday().num_days_from_sunday() as i32;
                    (weekdays.contains(&wd) && at >= start).then_some(at)
                })
            }
            Recur::Cron { expr } => Cron::parse(expr).ok()?.next_after(after),
        }
    }
}

fn floor_minute(t: DateTime<Utc>) -> DateTime<Utc> {
    t.with_second(0)
        .and_then(|t| t.with_nanosecond(0))
        .unwrap_or(t)
}

/// 칸마다 허용하는 값의 비트 묶음
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u32,
    days: u32,
    months: u16,
    weekdays: u8,
    any_day: bool,
    any_weekday: bool,
}

impl Cron {
    pub fn parse(expr: &str) -> AppResult<Cron> {
        let parts: Vec<&str> = expr.split_whitespace().collect();
        let [m, h, dom, mon, dow] = parts[..] else {
            return Err(AppError::invalid(
                "cron needs five fields: `minute hour day month weekday`",
            ));
        };
        let field = |s: &str, lo: u32, hi: u32, name: &str| {
            bits(s, lo, hi)
                .ok_or_else(|| AppError::invalid(format!("could not read cron {name} field: {s}")))
        };
        // 요일 7 은 일요일(0)과 같다
        let dow_bits = field(dow, 0, 7, "weekday")?;
        Ok(Cron {
            minutes: field(m, 0, 59, "minute")?,
            hours: field(h, 0, 23, "hour")? as u32,
            days: field(dom, 1, 31, "day")? as u32,
            months: field(mon, 1, 12, "month")? as u16,
            weekdays: ((dow_bits | (dow_bits >> 7)) & 0x7f) as u8,
            any_day: dom == "*",
            any_weekday: dow == "*",
        })
    }

    fn day_matches(&self, d: NaiveDate) -> bool {
        if self.months & (1 << d.month()) == 0 {
            return false;
        }
        let dom = self.days & (1 << d.day()) != 0;
        let dow = self.weekdays & (1 << d.weekday().num_days_from_sunday()) != 0;
        // 둘 다 좁혔으면 둘 중 하나만 맞아도 된다 (cron 관례)
        match (self.any_day, self.any_weekday) {
            (true, true) => true,
            (false, true) => dom,
            (true, false) => dow,
            (false, false) => dom || dow,
        }
    }

    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let start = floor_minute(after).with_timezone(&TZ).naive_local() + Duration::minutes(1);
        for d in 0..CRON_HORIZON_DAYS {
            let day = start.date() + Duration::days(d);
            if !self.day_matches(day) {
                continue;
            }
            let from = if d == 0 {
                start.hour() * 60 + start.minute()
            } else {
                0
            };
            for minute_of_day in from..1440 {
                let (h, m) = (minute_of_day / 60, minute_of_day % 60);
                if self.hours & (1 << h) == 0 || self.minutes & (1 << m) == 0 {
                    continue;
                }
                let local = day.and_hms_opt(h, m, 0)?;
                // 일광 절약으로 겹치는 시각은 앞의 것, 건너뛴 시각은 없다
                if let Some(t) = TZ.from_local_datetime(&local).earliest() {
                    return Some(t.with_timezone(&Utc));
                }
            }
        }
        None
    }
}

/// `*`, `*/n`, `a`, `a-b`, `a-b/n`, 쉼표 목록 → 비트
fn bits(s: &str, lo: u32, hi: u32) -> Option<u64> {
    let mut out = 0u64;
    for part in s.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, st)) => (r, st.parse::<u32>().ok().filter(|n| *n > 0)?),
            None => (part, 1),
        };
        let (a, b) = if range == "*" {
            (lo, hi)
        } else if let Some((a, b)) = range.split_once('-') {
            (a.parse().ok()?, b.parse().ok()?)
        } else {
            let a: u32 = range.parse().ok()?;
            // `5/15` 는 5 부터 끝까지 15 간격
            (a, if part.contains('/') { hi } else { a })
        };
        if a < lo || b > hi || a > b {
            return None;
        }
        let mut v = a;
        while v <= b {
            out |= 1 << v;
            v += step;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kst(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        TZ.with_ymd_and_hms(y, mo, d, h, mi, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn cron_weekday_mornings_in_seoul() {
        let r = Recur::Cron {
            expr: "30 9 * * 1-5".into(),
        };
        // 2026-12-12 은 토요일 → 다음은 월요일 14일 09:30
        assert_eq!(
            r.next_after(kst(2026, 12, 12, 10, 0)),
            Some(kst(2026, 12, 14, 9, 30))
        );
        assert_eq!(
            r.next_after(kst(2026, 12, 14, 9, 29)),
            Some(kst(2026, 12, 14, 9, 30))
        );
        // 같은 분은 다음 회차로 넘긴다
        assert_eq!(
            r.next_after(kst(2026, 12, 14, 9, 30)),
            Some(kst(2026, 12, 15, 9, 30))
        );
    }

    #[test]
    fn cron_steps_lists_and_day_or_weekday() {
        let every15 = Cron::parse("*/15 * * * *").unwrap();
        assert_eq!(
            every15.next_after(kst(2026, 1, 1, 0, 1)),
            Some(kst(2026, 1, 1, 0, 15))
        );
        let first_or_monday = Cron::parse("0 8 1 * 1").unwrap();
        // 2026-03-01 은 일요일(1일) → 맞음, 그다음은 2일 월요일
        assert_eq!(
            first_or_monday.next_after(kst(2026, 2, 28, 9, 0)),
            Some(kst(2026, 3, 1, 8, 0))
        );
        assert_eq!(
            first_or_monday.next_after(kst(2026, 3, 1, 8, 0)),
            Some(kst(2026, 3, 2, 8, 0))
        );
        let sunday7 = Cron::parse("0 0 * * 7").unwrap();
        assert_eq!(
            sunday7.next_after(kst(2026, 3, 2, 0, 0)),
            Some(kst(2026, 3, 8, 0, 0))
        );
        assert!(
            Cron::parse("0 0 30 2 *")
                .unwrap()
                .next_after(kst(2026, 1, 1, 0, 0))
                .is_none()
        );
        for bad in [
            "* * * *",
            "60 * * * *",
            "* 24 * * *",
            "*/0 * * * *",
            "5-1 * * * *",
            "a * * * *",
        ] {
            assert!(Cron::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn every_and_weekly_and_window() {
        let every = Recur::Every { minutes: 60 };
        let t0 = kst(2026, 5, 5, 10, 0);
        assert_eq!(every.decide(t0, t0 + Duration::minutes(59)), Action::Wait);
        assert_eq!(every.decide(t0, t0 + Duration::minutes(60)), Action::Fire);
        assert_eq!(every.decide(t0, t0 + Duration::minutes(70)), Action::Skip);
        assert!(Recur::Every { minutes: 1 }.validate().is_err());

        // 화요일(UTC) 01:00
        let weekly = Recur::Weekly {
            weekdays: vec![2],
            at_minute: 60,
        };
        let mon = Utc.with_ymd_and_hms(2026, 5, 4, 12, 0, 0).unwrap();
        let due = Utc.with_ymd_and_hms(2026, 5, 5, 1, 0, 0).unwrap();
        assert_eq!(weekly.next_after(mon), Some(due));
        assert_eq!(weekly.next_after(due), Some(due + Duration::days(7)));
        assert_eq!(weekly.decide(mon, due + Duration::minutes(2)), Action::Fire);
        assert_eq!(weekly.decide(mon, due - Duration::minutes(1)), Action::Wait);
        assert!(
            Recur::Weekly {
                weekdays: vec![],
                at_minute: 0
            }
            .validate()
            .is_err()
        );
    }
}
