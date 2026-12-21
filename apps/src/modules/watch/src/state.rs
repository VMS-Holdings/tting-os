//! Watch 상태 머신 · 일정 · 5분 창.

use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use tting_task_manager_base::time::TZ;

pub const STATES: [&str; 4] = ["wait", "pause", "done", "delete"];

/// 할 일 닫힘·재오픈·자동 켬은 `sync_watch_states` · `ensure_auto_watches` 의 SQL 이 같은 규칙으로 처리한다.
/// 이 표는 그 규칙을 시험으로 고정하려고 그 사건들도 담는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Event {
    Pause,
    Resume,
    /// 할 일 done · canceled · invalid
    TaskClosed,
    /// 할 일 재오픈
    TaskReopened,
    Delete,
    /// 사람이 켬 (AddWatch · Watch 켜기 · Gather now)
    HumanOn,
    /// 링크 든 할 일 생성 시 자동 켬
    AutoOn,
}

/// 다음 상태. `None` 이면 허용되지 않는 전이.
pub fn next(cur: &str, ev: Event) -> Option<&'static str> {
    use Event::*;
    match (cur, ev) {
        ("wait", Pause) => Some("pause"),
        ("wait", TaskClosed) => Some("done"),
        ("wait", Delete) => Some("delete"),
        ("wait", Resume | HumanOn | AutoOn | TaskReopened) => Some("wait"),

        ("pause", Resume | HumanOn) => Some("wait"),
        ("pause", TaskClosed) => Some("done"),
        ("pause", Delete) => Some("delete"),
        ("pause", Pause | AutoOn | TaskReopened) => Some("pause"),

        ("done", TaskReopened) => Some("wait"),
        ("done", Delete) => Some("delete"),
        ("done", TaskClosed | AutoOn) => Some("done"),
        ("done", _) => None,

        // 자동 켜짐은 DELETE 를 되살리지 않는다.
        ("delete", HumanOn) => Some("wait"),
        ("delete", AutoOn | Delete | TaskClosed | TaskReopened) => Some("delete"),
        ("delete", _) => None,
        _ => None,
    }
}

/// 회차 판정.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Run,
    /// 5분 넘게 지난 슬롯 — 따라 돌지 않고 `last_skipped` 만.
    Skip,
    Wait,
}

pub const DUE_WINDOW_MIN: i64 = 5;

pub fn due(next_due: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Due {
    match next_due {
        None => Due::Run,
        Some(t) if t > now => Due::Wait,
        Some(t) if now - t <= Duration::minutes(DUE_WINDOW_MIN) => Due::Run,
        Some(_) => Due::Skip,
    }
}

/// `hourly` · `every:<분>` · `daily@HH:MM`(앱 시간대). 모르는 값은 hourly.
pub fn next_after(schedule: &str, now: DateTime<Utc>) -> DateTime<Utc> {
    if let Some(m) = schedule
        .strip_prefix("every:")
        .and_then(|m| m.parse::<i64>().ok())
    {
        return now + Duration::minutes(m.clamp(5, 7 * 24 * 60));
    }
    if let Some(hm) = schedule.strip_prefix("daily@")
        && let Ok(t) = NaiveTime::parse_from_str(hm, "%H:%M")
    {
        let local = now.with_timezone(&TZ);
        let mut day = local.date_naive();
        loop {
            if let Some(c) = TZ.from_local_datetime(&day.and_time(t)).single() {
                let c = c.with_timezone(&Utc);
                if c > now {
                    return c;
                }
            }
            day = day.succ_opt().expect("date");
        }
    }
    now + Duration::hours(1)
}

#[cfg(test)]
fn valid_schedule(s: &str) -> bool {
    s == "hourly"
        || s.strip_prefix("every:")
            .and_then(|m| m.parse::<i64>().ok())
            .is_some_and(|m| m >= 5)
        || s.strip_prefix("daily@")
            .is_some_and(|hm| NaiveTime::parse_from_str(hm, "%H:%M").is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn ev() -> impl Strategy<Value = Event> {
        prop_oneof![
            Just(Event::Pause),
            Just(Event::Resume),
            Just(Event::TaskClosed),
            Just(Event::TaskReopened),
            Just(Event::Delete),
            Just(Event::HumanOn),
            Just(Event::AutoOn),
        ]
    }

    #[test]
    fn diagram() {
        assert_eq!(next("wait", Event::Pause), Some("pause"));
        assert_eq!(next("pause", Event::Resume), Some("wait"));
        assert_eq!(next("pause", Event::TaskClosed), Some("done"));
        assert_eq!(next("done", Event::TaskReopened), Some("wait"));
        assert_eq!(next("done", Event::Pause), None);
        assert_eq!(next("delete", Event::AutoOn), Some("delete"));
        assert_eq!(next("delete", Event::HumanOn), Some("wait"));
        assert_eq!(next("delete", Event::Resume), None);
    }

    proptest! {
        // 어떤 순서든 상태는 넷 중 하나이고, 사람이 켜지 않으면 delete 를 벗어나지 않는다.
        #[test]
        fn delete_is_sticky(evs in prop::collection::vec(ev(), 0..40)) {
            let mut s = "delete";
            for e in evs {
                if e == Event::HumanOn { break; }
                if let Some(n) = next(s, e) { s = n; }
                prop_assert_eq!(s, "delete");
            }
        }

        #[test]
        fn closed_task_never_waits(start in 0usize..4, evs in prop::collection::vec(ev(), 0..40)) {
            let mut s = STATES[start];
            for e in evs {
                if let Some(n) = next(s, e) { s = n; }
                prop_assert!(STATES.contains(&s));
                if e == Event::TaskClosed { prop_assert!(s == "done" || s == "delete"); }
                if e == Event::Delete { prop_assert_eq!(s, "delete"); }
            }
        }

        #[test]
        fn due_window(off in -600i64..600) {
            let now = Utc::now();
            let d = due(Some(now - Duration::minutes(off)), now);
            let want = if off < 0 { Due::Wait } else if off <= DUE_WINDOW_MIN { Due::Run } else { Due::Skip };
            prop_assert_eq!(d, want);
        }

        #[test]
        fn next_is_future(m in 0u32..1440, sched in prop_oneof![Just("hourly".to_string()), (5i64..3000).prop_map(|m| format!("every:{m}")), (0u32..24, 0u32..60).prop_map(|(h, mi)| format!("daily@{h:02}:{mi:02}"))]) {
            let now = Utc::now() + Duration::minutes(m as i64);
            let n = next_after(&sched, now);
            prop_assert!(n > now);
            prop_assert!(n - now <= Duration::days(7));
            prop_assert!(valid_schedule(&sched));
        }
    }
}
