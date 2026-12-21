//! CLI 하나와 주고받은 줄. 번호는 1부터 빈틈없이 오르고, 앱 서버가 처리했다고 알린 것부터 지운다.

use std::collections::VecDeque;

use serde_json::Value;

use crate::proto::{Entry, EntryKind};

#[derive(Debug, Default)]
pub(crate) struct Journal {
    entries: VecDeque<Entry>,
    bytes: usize,
    last: u64,
    acked: u64,
    /// `acked` 까지 처리한 때의 앱 서버 상태.
    state: Value,
}

fn size(k: &EntryKind) -> usize {
    match k {
        EntryKind::Out { line } => line.len(),
        EntryKind::In { .. } | EntryKind::Exit(_) => 0,
    }
}

impl Journal {
    pub(crate) fn new(state: Value) -> Self {
        Self {
            state,
            ..Self::default()
        }
    }

    pub(crate) fn push(&mut self, kind: EntryKind) -> u64 {
        self.last += 1;
        self.bytes += size(&kind);
        self.entries.push_back(Entry { n: self.last, kind });
        self.last
    }

    /// 이미 알린 것보다 앞이거나 아직 없는 번호는 받지 않는다: 늦게 온 옛 상태가 새 상태를 덮지 않는다.
    pub(crate) fn ack(&mut self, n: u64, state: Value) {
        if n < self.acked || n > self.last {
            return;
        }
        while self.entries.front().is_some_and(|e| e.n <= n) {
            if let Some(e) = self.entries.pop_front() {
                self.bytes -= size(&e.kind);
            }
        }
        self.acked = n;
        self.state = state;
    }

    /// `n` 다음 줄부터 최대 `max` 개.
    pub(crate) fn after(&self, n: u64, max: usize) -> impl Iterator<Item = &Entry> {
        let skip = n.saturating_sub(self.acked) as usize;
        self.entries.iter().skip(skip).take(max)
    }

    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
    pub(crate) fn last(&self) -> u64 {
        self.last
    }
    pub(crate) fn acked(&self) -> u64 {
        self.acked
    }
    pub(crate) fn state(&self) -> &Value {
        &self.state
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::*;

    #[derive(Debug, Clone)]
    enum Step {
        Out(String),
        In,
        /// 지금까지 받은 줄의 몇 %까지 처리했다
        Ack(u8),
        /// 앱 서버가 바뀐다: 맡긴 상태에서 다시 센다
        Restart,
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let step = prop_oneof![
            4 => "[a-z]{0,12}".prop_map(Step::Out),
            1 => Just(Step::In),
            2 => (0u8..=100).prop_map(Step::Ack),
            1 => Just(Step::Restart),
        ];
        proptest::collection::vec(step, 0..60)
    }

    proptest! {
        /// 어디서 확인하고 어디서 다시 붙어도, 처리한 줄을 이으면 나온 줄 그대로다.
        #[test]
        fn nothing_is_lost_or_doubled_over_restarts(steps in steps()) {
            let mut j = Journal::new(json!(0));
            let mut sent = Vec::new();
            // 상태는 처리한 줄 수. 앱 서버의 메모리를 줄여 놓은 것이다
            let mut seen: Vec<Entry> = Vec::new();
            for s in steps {
                match s {
                    Step::Out(line) => { sent.push(EntryKind::Out { line: line.clone() }); j.push(EntryKind::Out { line }); }
                    Step::In => { sent.push(EntryKind::In { tag: Value::Null }); j.push(EntryKind::In { tag: Value::Null }); }
                    Step::Ack(p) => {
                        let from = seen.len() as u64;
                        seen.extend(j.after(from, usize::MAX).cloned());
                        let n = (seen.len() * p as usize / 100) as u64;
                        if n >= j.acked() { j.ack(n, json!(n)); }
                    }
                    Step::Restart => seen.truncate(j.state().as_u64().unwrap() as usize),
                }
                let kept: usize = j.after(0, usize::MAX).map(|e| size(&e.kind)).sum();
                prop_assert_eq!(j.bytes(), kept);
                prop_assert_eq!(j.last(), sent.len() as u64);
            }
            let from = seen.len() as u64;
            seen.extend(j.after(from, usize::MAX).cloned());
            prop_assert!(seen.iter().zip(1..).all(|(e, n)| e.n == n));
            let kinds: Vec<EntryKind> = seen.into_iter().map(|e| e.kind).collect();
            prop_assert_eq!(kinds, sent);
        }

        /// 같은 확인을 두 번 받거나 늦은 확인을 받아도 달라지지 않는다.
        #[test]
        fn an_ack_is_idempotent_and_never_goes_back(n in 1u64..20, a in 0u64..25, b in 0u64..25) {
            let mut j = Journal::new(Value::Null);
            for i in 0..n { j.push(EntryKind::Out { line: i.to_string() }); }
            j.ack(a, json!(a));
            let snap = (j.acked(), j.state().clone(), j.bytes(), j.entries.is_empty());
            j.ack(a, json!(a));
            prop_assert_eq!(&snap, &(j.acked(), j.state().clone(), j.bytes(), j.entries.is_empty()));
            j.ack(b, json!(b));
            prop_assert!(j.acked() >= snap.0);
            prop_assert_eq!(j.entries.is_empty(), j.acked() == n);
        }
    }
}
