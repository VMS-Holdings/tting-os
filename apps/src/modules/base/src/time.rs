//! 날짜 · 시각 계산은 모두 여기서 한다. 앱의 날짜(Vault `dt=` 파티션 · 할 일 due · 대화 date)는 [`TZ`] 기준이다.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use crate::{AppError, AppResult};

/// 앱 날짜의 시간대. 무엇으로 할지는 아직 정하지 않았다 — 바꿀 때는 이 값 하나만 바꾼다.
pub const TZ: Tz = chrono_tz::Asia::Seoul;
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

/// 도구 인자의 시각: `2026-12-21` · RFC 3339 · `3h` · `2d`.
pub fn since(s: Option<&str>) -> AppResult<Option<DateTime<Utc>>> {
    let Some(s) = s.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let bad = || AppError::invalid(format!("{s}: use YYYY-MM-DD, RFC 3339, 3h or 2d"));
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Ok(Some(t.to_utc()));
    }
    if let Ok(d) = s.parse::<NaiveDate>() {
        let t = d.and_time(NaiveTime::MIN).and_local_timezone(chrono::Local);
        return t.earliest().map(|t| Some(t.to_utc())).ok_or_else(bad);
    }
    let (n, unit) = s.split_at(s.len() - s.chars().next_back().map_or(0, char::len_utf8));
    let n: i64 = n.parse().map_err(|_| bad())?;
    let ago = match unit {
        "h" => chrono::Duration::try_hours(n),
        "d" => chrono::Duration::try_days(n),
        _ => None,
    };
    Ok(Some(Utc::now() - ago.filter(|_| n >= 0).ok_or_else(bad)?))
}

/// Outlook · Exchange 가 쓰는 Windows 시간대 이름.
/// <https://github.com/unicode-org/cldr/blob/main/common/supplemental/windowsZones.xml>
const WINDOWS_ZONES: [(&str, Tz); 32] = [
    ("Korea Standard Time", chrono_tz::Asia::Seoul),
    ("Tokyo Standard Time", chrono_tz::Asia::Tokyo),
    ("China Standard Time", chrono_tz::Asia::Shanghai),
    ("Taipei Standard Time", chrono_tz::Asia::Taipei),
    ("Singapore Standard Time", chrono_tz::Asia::Singapore),
    ("SE Asia Standard Time", chrono_tz::Asia::Bangkok),
    ("India Standard Time", chrono_tz::Asia::Kolkata),
    ("Arabian Standard Time", chrono_tz::Asia::Dubai),
    ("Arab Standard Time", chrono_tz::Asia::Riyadh),
    ("Israel Standard Time", chrono_tz::Asia::Jerusalem),
    ("Turkey Standard Time", chrono_tz::Europe::Istanbul),
    ("Russian Standard Time", chrono_tz::Europe::Moscow),
    ("FLE Standard Time", chrono_tz::Europe::Kiev),
    ("GTB Standard Time", chrono_tz::Europe::Bucharest),
    ("W. Europe Standard Time", chrono_tz::Europe::Berlin),
    ("Central Europe Standard Time", chrono_tz::Europe::Budapest),
    ("Central European Standard Time", chrono_tz::Europe::Warsaw),
    ("Romance Standard Time", chrono_tz::Europe::Paris),
    ("GMT Standard Time", chrono_tz::Europe::London),
    ("Greenwich Standard Time", chrono_tz::Atlantic::Reykjavik),
    (
        "E. South America Standard Time",
        chrono_tz::America::Sao_Paulo,
    ),
    ("Argentina Standard Time", chrono_tz::America::Buenos_Aires),
    ("Atlantic Standard Time", chrono_tz::America::Halifax),
    ("Eastern Standard Time", chrono_tz::America::New_York),
    ("Central Standard Time", chrono_tz::America::Chicago),
    ("Mountain Standard Time", chrono_tz::America::Denver),
    ("US Mountain Standard Time", chrono_tz::America::Phoenix),
    ("Pacific Standard Time", chrono_tz::America::Los_Angeles),
    ("Alaskan Standard Time", chrono_tz::America::Anchorage),
    ("Hawaiian Standard Time", chrono_tz::Pacific::Honolulu),
    ("AUS Eastern Standard Time", chrono_tz::Australia::Sydney),
    ("New Zealand Standard Time", chrono_tz::Pacific::Auckland),
];

/// IANA 이름(`/mozilla.org/…/Asia/Seoul` 처럼 앞에 붙은 것도) 이나 Windows 이름.
pub fn zone(name: &str) -> Option<Tz> {
    let name = name.trim();
    let tail = |n: usize| {
        let at = name.rmatch_indices('/').nth(n - 1)?.0;
        name[at + 1..].parse().ok()
    };
    let windows = || {
        let hit = WINDOWS_ZONES
            .iter()
            .find(|(w, _)| w.eq_ignore_ascii_case(name));
        hit.map(|(_, tz)| *tz)
    };
    let iana = name.parse().ok();
    iana.or_else(windows)
        .or_else(|| tail(3))
        .or_else(|| tail(2))
}

/// 시간대 이름([`zone`]) 의 그 지역 시각 → UTC. 이름이 없거나 모르면 [`TZ`].
pub fn zoned_to_utc(t: NaiveDateTime, tzid: Option<&str>) -> Option<DateTime<Utc>> {
    let tz = tzid.and_then(zone).unwrap_or(TZ);
    tz.from_local_datetime(&t).earliest().map(|x| x.to_utc())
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
    fn zone_names() {
        assert_eq!(zone("Asia/Seoul"), Some(TZ));
        assert_eq!(zone("Korea Standard Time"), Some(TZ));
        assert_eq!(zone("/mozilla.org/20050126_1/Asia/Seoul"), Some(TZ));
        assert_eq!(
            zone("/x/America/Argentina/Buenos_Aires"),
            Some(chrono_tz::America::Argentina::Buenos_Aires)
        );
        assert_eq!(zone("Customized Time Zone"), None);
    }

    #[test]
    fn zoned() {
        let t = NaiveDate::from_ymd_opt(2026, 12, 15)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        assert_eq!(
            zoned_to_utc(t, None).unwrap().to_rfc3339(),
            "2026-12-15T00:00:00+00:00"
        );
        assert_eq!(
            zoned_to_utc(t, Some("America/New_York"))
                .unwrap()
                .to_rfc3339(),
            "2026-12-15T14:00:00+00:00"
        );
        assert_eq!(zoned_to_utc(t, Some("Nowhere/X")), zoned_to_utc(t, None));
    }

    #[test]
    fn parses_days() {
        assert_eq!(
            parse_day(" 2026-01-02 ").unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap()
        );
        assert!(parse_day("2026/01/02").is_err());
    }

    #[test]
    fn since_forms() {
        assert_eq!(since(None).unwrap(), None);
        let near = |s: &str, h: i64| {
            let d = Utc::now() - since(Some(s)).unwrap().unwrap();
            (d.num_minutes() - h * 60).abs() <= 1
        };
        assert!(near("3h", 3) && near("2d", 48));
        assert!(since(Some("2026-12-21")).unwrap().is_some());
        for bad in ["어제", "3", "-1d", "d"] {
            assert!(since(Some(bad)).is_err(), "{bad}");
        }
    }
}
