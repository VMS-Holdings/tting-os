//! 속도제한 — 전체 분당 20건, 이슈당 분당 5건 (슬라이딩 창).

use std::collections::{HashMap, VecDeque};

const GLOBAL_PER_MIN: usize = 20;
const ISSUE_PER_MIN: usize = 5;
const WINDOW_MS: u64 = 60_000;

#[derive(Debug, Default)]
pub(crate) struct RateLimiter {
    global: VecDeque<u64>,
    per_issue: HashMap<String, VecDeque<u64>>,
    global_max: usize,
    issue_max: usize,
}

fn prune(q: &mut VecDeque<u64>, now: u64) {
    while q
        .front()
        .is_some_and(|t| now.saturating_sub(*t) >= WINDOW_MS)
    {
        q.pop_front();
    }
}

impl RateLimiter {
    pub(crate) fn new() -> Self {
        Self {
            global_max: GLOBAL_PER_MIN,
            issue_max: ISSUE_PER_MIN,
            ..Default::default()
        }
    }

    /// 보낼 수 있으면 자리를 잡고 true. `now_ms` 는 단조 증가 시각.
    pub(crate) fn try_acquire(&mut self, issue: Option<&str>, now_ms: u64) -> bool {
        prune(&mut self.global, now_ms);
        if self.global.len() >= self.global_max {
            return false;
        }
        if let Some(k) = issue {
            let q = self.per_issue.entry(k.to_string()).or_default();
            prune(q, now_ms);
            if q.len() >= self.issue_max {
                return false;
            }
            q.push_back(now_ms);
        }
        self.global.push_back(now_ms);
        self.per_issue.retain(|_, q| !q.is_empty());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn limits() {
        let mut r = RateLimiter::new();
        for _ in 0..5 {
            assert!(r.try_acquire(Some("A-1"), 0));
        }
        assert!(!r.try_acquire(Some("A-1"), 10));
        for _ in 0..15 {
            assert!(r.try_acquire(None, 20));
        }
        assert!(!r.try_acquire(Some("B-1"), 30));
        assert!(r.try_acquire(Some("A-1"), 60_000));
    }

    proptest! {
        // 어떤 요청 순서에서도 임의의 1분 창 안 성공 수는 상한을 넘지 않는다.
        #[test]
        fn never_exceeds(steps in prop::collection::vec((0u64..5_000, prop::option::of(0u8..3)), 1..300)) {
            let mut r = RateLimiter::new();
            let mut now = 0u64;
            let mut ok: Vec<(u64, Option<u8>)> = Vec::new();
            for (dt, issue) in steps {
                now += dt;
                let key = issue.map(|i| format!("I-{i}"));
                if r.try_acquire(key.as_deref(), now) {
                    ok.push((now, issue));
                }
            }
            for (t, _) in &ok {
                let in_win: Vec<_> = ok.iter().filter(|(u, _)| *u >= *t && *u < t + WINDOW_MS).collect();
                prop_assert!(in_win.len() <= GLOBAL_PER_MIN);
                for i in 0..3u8 {
                    prop_assert!(in_win.iter().filter(|(_, x)| *x == Some(i)).count() <= ISSUE_PER_MIN);
                }
            }
        }
    }
}
