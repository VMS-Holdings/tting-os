//! 카카오톡 화면의 시각. 앱 언어(한국어 · 영어 · 일본어)와 OS 지역 설정마다 모양이 다르다.

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct When {
    pub at: DateTime<Utc>,
    /// 분까지 안다. 아니면 날짜만 안다
    pub minute: bool,
}

const PM: [&str; 3] = ["pm", "오후", "午後"];
const AM: [&str; 3] = ["am", "오전", "午前"];
const YESTERDAY: [&str; 3] = ["yesterday", "어제", "昨日"];
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn numbers(s: &str) -> Vec<u32> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// `1:03 PM` · `오후 1:03` · `午後1:03` · `13:03`.
pub fn clock(s: &str) -> Option<NaiveTime> {
    if !s.contains(':') {
        return None;
    }
    let low = s.to_lowercase();
    let [h, m] = numbers(&low)[..] else {
        return None;
    };
    let has = |w: &[&str]| w.iter().any(|w| low.contains(w));
    let h = match (has(&AM), has(&PM)) {
        (true, _) if h == 12 => 0,
        (_, true) if h < 12 => h + 12,
        _ => h,
    };
    NaiveTime::from_hms_opt(h, m, 0)
}

fn full_year(y: u32) -> i32 {
    (if y < 100 { 2000 + y } else { y }) as i32
}

/// `12/12/26` · `26. 12. 12.` · `2026/12/12` · `Dec 12` · `12월 12일`. 해가 없으면 지난 가장 가까운 날이다.
pub fn date(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let low = s.trim().to_lowercase();
    let n = numbers(&low);
    let ymd = |y: u32, m: u32, d: u32| NaiveDate::from_ymd_opt(full_year(y), m, d);
    let latest = |m: u32, d: u32| {
        let this = NaiveDate::from_ymd_opt(today.year(), m, d);
        this.filter(|t| *t <= today)
            .or_else(|| NaiveDate::from_ymd_opt(today.year() - 1, m, d))
    };
    match n[..] {
        [a, b, c] if a > 31 || low.contains('.') || low.contains(['년', '年']) => ymd(a, b, c),
        [a, b, c] => ymd(c, a, b)
            .filter(|t| *t <= today)
            .or_else(|| ymd(c, b, a)),
        [m, d] if low.contains(['월', '月', '/', '.']) => latest(m, d),
        [d] | [d, _] => {
            let m = MONTHS.iter().position(|m| low.contains(m))? as u32 + 1;
            match n[..] {
                [_, y] => ymd(y, m, d),
                _ => latest(m, d),
            }
        }
        _ => None,
    }
}

fn utc(t: NaiveDateTime) -> Option<DateTime<Utc>> {
    let t = Local.from_local_datetime(&t).earliest()?;
    Some(t.with_timezone(&Utc))
}

/// 말풍선의 시각과 그 도움말의 날짜.
pub fn exact(day: &str, time: &str, now: DateTime<Local>) -> Option<DateTime<Utc>> {
    utc(date(day, now.date_naive())?.and_time(clock(time)?))
}

/// 방 목록의 시각. 오늘이면 시각, 어제면 「어제」, 그 앞이면 날짜다.
pub fn listed(s: &str, now: DateTime<Local>) -> Option<When> {
    let today = now.date_naive();
    if let Some(t) = clock(s) {
        return Some(When {
            at: utc(today.and_time(t))?,
            minute: true,
        });
    }
    let low = s.trim().to_lowercase();
    let day = match YESTERDAY.contains(&low.as_str()) {
        true => today.checked_sub_days(Days::new(1))?,
        false => date(s, today)?,
    };
    Some(When {
        at: utc(day.and_time(NaiveTime::from_hms_opt(12, 0, 0)?))?,
        minute: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 21, 13, 5, 0).unwrap()
    }

    #[test]
    fn clocks_in_three_languages() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0);
        for (s, want) in [
            ("1:03\u{202f}PM", t(13, 3)),
            ("12:05 AM", t(0, 5)),
            ("12:05 PM", t(12, 5)),
            ("오후 1:03", t(13, 3)),
            ("오전 12:05", t(0, 5)),
            ("午後1:03", t(13, 3)),
            ("23:59", t(23, 59)),
            ("Yesterday", None),
            ("25:00", None),
        ] {
            assert_eq!(clock(s), want, "{s}");
        }
    }

    #[test]
    fn dates_follow_the_region() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        for (s, want) in [
            ("12/12/26", d(2026, 12, 12)),
            ("10/8/25", d(2025, 10, 8)),
            ("20/12/2026", d(2026, 12, 20)),
            ("26. 12. 12.", d(2026, 12, 12)),
            ("2025. 8. 4.", d(2025, 8, 4)),
            ("2026/12/12", d(2026, 12, 12)),
            ("Dec 12", d(2026, 12, 12)),
            ("Dec 31", d(2025, 12, 31)),
            ("12월 12일", d(2026, 12, 12)),
            ("12月31日", d(2025, 12, 31)),
            ("hello", None),
            ("7", None),
        ] {
            assert_eq!(date(s, now().date_naive()), want, "{s}");
        }
    }

    #[test]
    fn list_times_know_how_precise_they_are() {
        let at = |s| listed(s, now()).unwrap();
        assert!(at("1:03 PM").minute);
        assert_eq!(
            at("1:03 PM").at,
            exact("12/21/26", "1:03 PM", now()).unwrap()
        );
        let y = at("어제");
        assert!(!y.minute);
        assert_eq!(y.at.with_timezone(&Local).date_naive().day(), 20);
        assert_eq!(listed("300+", now()), None);
    }
}
