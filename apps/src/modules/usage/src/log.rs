//! 보낼 이벤트를 모은다: 세션 · 화면을 본 것 · 화면에 머문 시간 · 누른 기능.

use std::collections::{HashMap, VecDeque};

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;

use crate::actions::Action;

type Time = DateTime<Utc>;

const PAGE_VIEW: &str = "page_view";
/// 화면에 머문 시간. 떠날 때 그 화면의 경로로 보낸다.
const SCREEN_TIME: &str = "screen_time";
/// 이만큼 쉬면 새 세션이다 (GA4 와 같다).
const SESSION_IDLE: TimeDelta = TimeDelta::minutes(30);
/// 오래 연 화면은 이만큼마다 끊어 보낸다. 컴퓨터가 잠들었다 깬 시간도 여기까지만 센다.
const TIME_CHUNK: TimeDelta = TimeDelta::minutes(5);
const TIME_MIN: TimeDelta = TimeDelta::seconds(1);
/// 보내지 못한 채 쌓아 두는 수. 넘치면 오래된 것부터 버린다.
const QUEUE_MAX: usize = 500;

const CODE_MAX: usize = 60;
const SEGMENT_MAX: usize = 40;
const SEGMENTS_MAX: usize = 3;

/// `task` · `notifications.approval.app` · `claude-opus-5-5-high`. 사람이 쓴 글은 이 모양이 될 수 없는 자리에서만 부른다.
pub(crate) fn code(s: &str) -> Option<String> {
    let s = s.to_ascii_lowercase();
    let ok = (1..=CODE_MAX).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c));
    ok.then_some(s)
}

/// `/tasks/board`. 소문자와 붙임표로 된 세 마디까지.
pub(crate) fn is_path(p: &str) -> bool {
    let Some(rest) = p.strip_prefix('/') else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    parts.len() <= SEGMENTS_MAX
        && parts.iter().all(|s| {
            (1..=SEGMENT_MAX).contains(&s.len())
                && s.starts_with(|c: char| c.is_ascii_lowercase())
                && s.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Event {
    pub name: &'static str,
    pub at: Time,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub engagement_ms: i64,
    /// 세션이 시작한 시각(초). 묶음마다 하나라 따로 보낸다.
    #[serde(skip)]
    pub session: i64,
}

struct Screen {
    path: String,
    counted: bool,
    /// 앞에 있는 동안만 있다. 아직 보내지 않은 머문 시간의 시작.
    since: Option<Time>,
}

struct Session {
    id: i64,
    last: Time,
}

#[derive(Default)]
pub(crate) struct Log {
    front: bool,
    screen: Option<Screen>,
    session: Option<Session>,
    /// 잇달아 해도 한 번만 셀 기능을 마지막으로 한 시각.
    seen: HashMap<&'static str, Time>,
    queue: VecDeque<Event>,
}

impl Log {
    pub fn view(&mut self, path: String, now: Time, shared: bool) {
        self.pause(now, shared);
        self.screen = Some(Screen {
            path,
            counted: false,
            since: None,
        });
        if shared {
            self.resume(now);
        }
    }

    pub fn front(&mut self, on: bool, now: Time, shared: bool) {
        if !on {
            self.pause(now, shared);
        }
        self.front = on;
        if shared {
            self.resume(now);
        }
    }

    /// 앞에 있는 화면을 보고 있는 것으로 센다. 이미 세고 있으면 그대로 둔다.
    pub fn resume(&mut self, now: Time) {
        if !self.front || self.screen.as_ref().is_none_or(|s| s.since.is_some()) {
            return;
        }
        let fresh = self.idle(now);
        let session = self.touch(now);
        let screen = self.screen.as_mut().expect("screen");
        screen.since = Some(now);
        if fresh || !screen.counted {
            screen.counted = true;
            let path = screen.path.clone();
            self.push(event(PAGE_VIEW, now, session).at_path(path, TimeDelta::zero()));
        }
    }

    fn pause(&mut self, now: Time, shared: bool) {
        let Some(screen) = self.screen.as_mut() else {
            return;
        };
        let Some(since) = screen.since.take().filter(|_| shared) else {
            return;
        };
        let spent = (now - since).min(TIME_CHUNK);
        let path = screen.path.clone();
        let session = self.touch(now);
        if spent >= TIME_MIN {
            self.push(event(SCREEN_TIME, now, session).at_path(path, spent));
        }
    }

    /// 한 화면에 오래 있으면 그때까지의 시간을 끊어 낸다.
    pub fn settle(&mut self, now: Time) {
        let since = self.screen.as_ref().and_then(|s| s.since);
        if since.is_some_and(|s| now - s >= TIME_CHUNK) {
            self.pause(now, true);
            self.resume(now);
        }
    }

    pub fn act(&mut self, a: Action, now: Time) {
        if let Some(gap) = a.once_in {
            let again = self.seen.insert(a.name, now);
            if again.is_some_and(|t| now - t < gap) {
                return;
            }
        }
        let session = self.touch(now);
        self.push(Event {
            kind: a.kind,
            model: a.model,
            ..event(a.name, now, session)
        });
    }

    /// 모은 것과 세션을 버린다. 지금 보는 화면은 다시 공개할 때 세려고 남긴다.
    pub fn clear(&mut self) {
        self.queue.clear();
        self.seen.clear();
        self.session = None;
        if let Some(s) = &mut self.screen {
            (s.counted, s.since) = (false, None);
        }
    }

    /// 같은 세션의 가장 오래된 이벤트들.
    pub fn batch(&self, max: usize) -> Vec<Event> {
        let Some(session) = self.queue.front().map(|e| e.session) else {
            return Vec::new();
        };
        let same = self.queue.iter().take_while(|e| e.session == session);
        same.take(max).cloned().collect()
    }

    /// 보낸 이벤트를 뺀다. 보내는 동안 넘쳐서 이미 빠진 것은 건너뛴다.
    pub fn sent(&mut self, batch: &[Event]) {
        for e in batch {
            if self.queue.front() == Some(e) {
                self.queue.pop_front();
            }
        }
    }

    fn idle(&self, now: Time) -> bool {
        self.session
            .as_ref()
            .is_none_or(|s| now - s.last >= SESSION_IDLE)
    }

    fn touch(&mut self, now: Time) -> i64 {
        if self.idle(now) {
            self.session = Some(Session {
                id: now.timestamp(),
                last: now,
            });
        }
        let s = self.session.as_mut().expect("session");
        s.last = now;
        s.id
    }

    fn push(&mut self, e: Event) {
        if self.queue.len() == QUEUE_MAX {
            self.queue.pop_front();
        }
        self.queue.push_back(e);
    }
}

fn event(name: &'static str, at: Time, session: i64) -> Event {
    Event {
        name,
        at,
        path: None,
        kind: None,
        model: None,
        engagement_ms: 0,
        session,
    }
}

impl Event {
    fn at_path(self, path: String, spent: TimeDelta) -> Self {
        Self {
            path: Some(path),
            engagement_ms: spent.num_milliseconds(),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> Time {
        DateTime::from_timestamp(1_800_000_000 + s, 0).unwrap()
    }

    fn drain(l: &mut Log) -> Vec<(&'static str, String, i64)> {
        std::mem::take(&mut l.queue)
            .into_iter()
            .map(|e| (e.name, e.path.unwrap_or_default(), e.engagement_ms / 1000))
            .collect()
    }

    fn view(p: &str) -> (&'static str, String, i64) {
        (PAGE_VIEW, p.into(), 0)
    }

    fn time(p: &str, s: i64) -> (&'static str, String, i64) {
        (SCREEN_TIME, p.into(), s)
    }

    #[test]
    fn a_screen_counts_only_while_the_window_is_in_front() {
        let mut l = Log::default();
        l.view("/today".into(), at(0), true);
        assert_eq!(drain(&mut l), [], "숨은 채 켜졌다");
        l.front(true, at(10), true);
        l.view("/tasks/board".into(), at(40), true);
        l.front(false, at(50), true);
        assert_eq!(
            drain(&mut l),
            [
                view("/today"),
                time("/today", 30),
                view("/tasks/board"),
                time("/tasks/board", 10)
            ]
        );
        l.front(true, at(60), true);
        l.view("/note".into(), at(65), true);
        assert_eq!(
            drain(&mut l),
            [time("/tasks/board", 5), view("/note")],
            "다시 앞에 온 같은 화면은 새로 세지 않는다"
        );
    }

    #[test]
    fn a_long_break_starts_a_new_session_with_the_same_screen() {
        let mut l = Log::default();
        l.front(true, at(0), true);
        l.view("/today".into(), at(0), true);
        l.front(false, at(10), true);
        l.front(true, at(10 + 1800), true);
        let sessions: Vec<i64> = l.queue.iter().map(|e| e.session).collect();
        assert_eq!(
            sessions,
            [at(0).timestamp(), at(0).timestamp(), at(1810).timestamp()]
        );
        assert_eq!(l.batch(25).len(), 2, "한 묶음은 한 세션이다");
        let first = l.batch(25);
        l.sent(&first);
        assert_eq!(l.batch(25)[0].name, PAGE_VIEW);
    }

    #[test]
    fn a_long_stay_is_cut_into_chunks_and_sleep_is_not_counted() {
        let mut l = Log::default();
        l.front(true, at(0), true);
        l.view("/chats".into(), at(0), true);
        drain(&mut l);
        l.settle(at(200));
        assert_eq!(drain(&mut l), []);
        l.settle(at(310));
        assert_eq!(drain(&mut l), [time("/chats", 300)]);
        l.front(false, at(310 + 8 * 3600), true);
        assert_eq!(drain(&mut l), [time("/chats", 300)]);
    }

    #[test]
    fn nothing_is_kept_until_shared_and_the_open_screen_counts_from_then() {
        let mut l = Log::default();
        l.front(true, at(0), false);
        l.view("/today".into(), at(0), false);
        l.view("/note".into(), at(5), false);
        assert!(l.queue.is_empty() && l.session.is_none());
        l.resume(at(9));
        assert_eq!(drain(&mut l), [view("/note")]);
        l.clear();
        l.resume(at(20));
        assert_eq!(drain(&mut l), [view("/note")]);
    }

    #[test]
    fn a_repeated_search_is_one_and_the_queue_has_a_limit() {
        let mut l = Log::default();
        let search = || Action::new("search").once_in(TimeDelta::seconds(60));
        l.act(search(), at(0));
        l.act(search(), at(30));
        l.act(search(), at(80));
        assert_eq!(
            l.queue.len(),
            1,
            "마지막으로 센 때가 아니라 마지막으로 친 때부터 잰다"
        );
        l.act(search(), at(140));
        assert_eq!(l.queue.len(), 2);
        for i in 0..QUEUE_MAX as i64 + 10 {
            l.act(Action::new("start_run"), at(100 + i));
        }
        assert_eq!(l.queue.len(), QUEUE_MAX);
    }

    #[test]
    fn codes_and_paths_have_no_room_for_text() {
        assert_eq!(
            code("Claude-Opus-5-5-high").as_deref(),
            Some("claude-opus-5-5-high")
        );
        for bad in [
            "",
            "two words",
            "a@b.c",
            "견적서",
            "/Users/jin",
            &"x".repeat(61),
        ] {
            assert_eq!(code(bad), None, "{bad}");
        }
        for ok in ["/today", "/settings/task-mcp"] {
            assert!(is_path(ok), "{ok}");
        }
        for bad in [
            "today",
            "/",
            "/rooms/T1001",
            "/a/b/c/d",
            "/rooms?task=x",
            "/메모",
        ] {
            assert!(!is_path(bad), "{bad}");
        }
    }
}
