//! 날짜 · 시각 계산은 모두 여기서 한다. 앱의 날짜(Vault `dt=` 파티션 · 할 일 due · 대화 date)는 [`TZ`] 기준이다.

use chrono::{DateTime, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::{AppError, AppResult};

/// 앱 날짜의 시간대. 무엇으로 할지는 아직 정하지 않았다 — 바꿀 때는 이 값 하나만 바꾼다.
pub const TZ: Tz = chrono_tz::Asia::Seoul;
/// SQL `AT TIME ZONE` 에 넘길 [`TZ`] 이름.
pub const TZ_NAME: &str = "Asia/Seoul";

pub fn today_kst() -> NaiveDate {
    kst_date(Utc::now())
}

pub fn kst_date(t: DateTime<Utc>) -> NaiveDate {
    local(t).date_naive()
}

pub fn local(t: DateTime<Utc>) -> DateTime<Tz> {
    t.with_timezone(&TZ)
}

pub fn kst_display(t: DateTime<Utc>) -> String {
    local(t).format("%Y-%m-%d %H:%M").to_string()
}

/// 그 날짜 하루 `[시작, 끝)` 을 UTC 로.
pub fn day_range(day: NaiveDate) -> (DateTime<Utc>, DateTime<Utc>) {
    let start = |d: NaiveDate| {
        TZ.from_local_datetime(&d.and_time(NaiveTime::MIN))
            .earliest()
            .map_or_else(|| d.and_time(NaiveTime::MIN).and_utc(), |t| t.to_utc())
    };
    let next = day.succ_opt().unwrap_or(day);
    (start(day), start(next))
}

pub fn parse_day(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::invalid(format!("date must be YYYY-MM-DD: {s}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_range_is_local_midnight() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let (a, b) = day_range(d);
        assert_eq!(a.to_rfc3339(), "2026-12-13T15:00:00+00:00");
        assert_eq!((b - a).num_hours(), 24);
        assert_eq!(kst_date(a), d);
    }

    #[test]
    fn parses_days() {
        assert_eq!(
            parse_day(" 2026-01-02 ").unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap()
        );
        assert!(parse_day("2026/01/02").is_err());
    }
}
