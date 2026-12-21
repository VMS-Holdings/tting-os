//! 실제 Teams 앱. 읽기는 디스크에서, 보내기는 링크로 대화를 열어 글을 넣고 Return 을 눌러서 한다.
//! 디스크 읽기와 손쉬운 사용은 막히는 호출이라 따로 띄운 스레드에서 한다.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::ax::{self, Element, Key};
use tting_task_manager_platform::{teams_dir, teams_dir_override};
use url::form_urlencoded::byte_serialize;

use crate::cache::{self, Stamp};
use crate::{BUNDLE_ID, Sent, Snapshot, State, Status, Teams, html};

const POLL: Duration = Duration::from_millis(100);
const STATUS_FOR: Duration = Duration::from_secs(1);
/// 꺼져 있던 Teams 가 켜져 글 칸이 나올 때까지.
const OPEN_WAIT: Duration = Duration::from_secs(25);
/// 링크로 넣은 글이 글 칸에 나타날 때까지.
const TYPE_WAIT: Duration = Duration::from_secs(5);
/// 이만큼 그대로면 글이 다 들어간 것으로 본다.
const SETTLED: Duration = Duration::from_millis(600);
const KEY_WAIT: Duration = Duration::from_secs(2);
const SENT_WAIT: Duration = Duration::from_secs(12);
/// 손대지 않은 글 칸에는 링크의 글이 두 번 들어간다. 지우고 다시 넣으면 한 번 들어간다.
const TRIES: usize = 3;
/// 창에서 글 칸까지의 깊이.
const DEEP: usize = 60;

#[derive(Clone)]
pub struct Live(Arc<Inner>);

struct Inner {
    root: Option<PathBuf>,
    /// 시험용 폴더라 허락을 보지 않는다
    open: bool,
    last: Mutex<Option<(Stamp, Arc<Snapshot>)>>,
    seen: Mutex<Option<(Instant, Status)>>,
    /// 화면이 하나라 한 번에 하나만 보낸다
    sending: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn wait<T>(limit: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(POLL);
    }
}

fn changed(what: &str) -> AppError {
    AppError::unavailable(format!("Teams' window is not as expected: {what}"))
        .with_key("server.error.teams_screen", serde_json::Map::new())
}

fn draft() -> AppError {
    AppError::conflict("the chat has an unsent draft")
        .with_key("server.error.teams_draft", serde_json::Map::new())
}

/// 대화를 여는 링크. 같은 링크를 두 번 열면 Teams 가 무시해 `n` 을 달리한다.
fn link(room: &str, text: Option<&str>, n: usize) -> String {
    let safe = |s: &str| {
        byte_serialize(s.as_bytes())
            .collect::<String>()
            .replace('+', "%20")
    };
    // 대화 id 의 `:` · `@` 는 그대로 둔다. 글은 HTML 로 읽힌다
    let mut out = format!("msteams:/l/chat/{room}/conversations?n={n}");
    if let Some(t) = text {
        out.push_str("&message=");
        out.push_str(&safe(&html::escape(t)));
    }
    out
}

/// 글 칸과 견주게 다듬은 글.
fn flat(s: &str) -> String {
    let s = s.replace("\r\n", "\n").replace('\u{a0}', " ");
    let lines: Vec<&str> = s.lines().map(str::trim_end).collect();
    lines.join("\n").trim().to_string()
}

/// `value` 가 `text` 만 몇 번 이어 놓은 것인가. 다른 글이 섞였으면 `None`.
fn copies(value: &str, text: &str) -> Option<usize> {
    let (value, text) = (flat(value), flat(text));
    if text.is_empty() {
        return None;
    }
    let mut rest = value.as_str();
    let mut n = 0;
    while !rest.is_empty() {
        rest = rest.strip_prefix(text.as_str())?.trim_start();
        n += 1;
    }
    Some(n)
}

fn is_box(e: &Element) -> bool {
    e.text("AXRole").as_deref() == Some("AXTextArea")
}

fn search(e: &Element, deep: usize) -> Option<Element> {
    if is_box(e) {
        return Some(e.clone());
    }
    let kids = e.list("AXChildren");
    kids.iter()
        .filter(|_| deep > 0)
        .find_map(|k| search(k, deep - 1))
}

/// 열린 대화의 글 칸.
struct Composer {
    pid: i32,
    app: Element,
}

impl Composer {
    /// 대화 창이 뜰 때까지 기다린다.
    fn open() -> AppResult<Self> {
        let start = Instant::now();
        let pid = wait(OPEN_WAIT, || ax::pid_of(BUNDLE_ID)).ok_or_else(|| changed("not open"))?;
        let c = Self {
            pid,
            app: Element::app(pid),
        };
        // 웹 화면은 읽는 이가 있다고 알려야 요소를 내준다
        let _ = c.app.turn_on("AXManualAccessibility");
        let left = OPEN_WAIT.saturating_sub(start.elapsed());
        match wait(left, || c.field()) {
            Some(_) => Ok(c),
            None => Err(changed("no text box")),
        }
    }

    fn field(&self) -> Option<Element> {
        let focused = self.app.one("AXFocusedUIElement").filter(is_box);
        focused.or_else(|| {
            self.app
                .list("AXWindows")
                .iter()
                .find_map(|w| search(w, DEEP))
        })
    }

    /// 글 칸의 글. 비어 있으면 안내 문구가 값으로 온다.
    fn text(&self) -> Option<String> {
        let f = self.field()?;
        let v = f.text("AXValue").unwrap_or_default();
        let hint = ["AXPlaceholderValue", "AXDescription", "AXTitle"];
        let is_hint = hint
            .iter()
            .any(|h| f.text(h).is_some_and(|h| h.trim() == v.trim()));
        Some(if is_hint { String::new() } else { v })
    }

    /// 더 바뀌지 않을 때의 글. 끝내 비어 있으면 빈 글이다.
    fn settled(&self) -> String {
        let mut last = (Instant::now(), String::new());
        let got = wait(TYPE_WAIT, || {
            let now = self.text().unwrap_or_default();
            if now != last.1 {
                last = (Instant::now(), now);
            }
            (!last.1.is_empty() && last.0.elapsed() >= SETTLED).then(|| last.1.clone())
        });
        got.unwrap_or_default()
    }

    /// 글 칸에 커서를 둔다. 키가 다른 곳에 가지 않게 하는 확인이다.
    fn focus(&self) -> AppResult<()> {
        let here = || {
            self.app
                .one("AXFocusedUIElement")
                .filter(is_box)
                .map(|_| ())
        };
        if here().is_none()
            && let Some(f) = self.field()
        {
            let _ = f.turn_on("AXFocused");
        }
        wait(KEY_WAIT, here).ok_or_else(|| changed("the cursor is not in the text box"))
    }

    fn clear(&self) -> AppResult<()> {
        self.focus()?;
        ax::press(self.pid, Key::SelectAll);
        ax::press(self.pid, Key::Delete);
        let empty = || self.text().filter(String::is_empty).map(|_| ());
        wait(KEY_WAIT, empty).ok_or_else(|| changed("the text box could not be cleared"))
    }

    /// 글 칸에 `text` 만 한 번 들어가게 한다.
    fn fill(&self, room: &str, text: &str, seed: usize) -> AppResult<()> {
        for n in 1..=TRIES {
            ax::open_behind(&link(room, Some(text), seed + n))?;
            let got = self.settled();
            match copies(&got, text) {
                Some(1) => return Ok(()),
                Some(0) => {}
                Some(_) => self.clear()?,
                // 끝이 잘려 들어갔다
                None if flat(text).starts_with(&flat(&got)) => {
                    self.clear()?;
                    return Err(changed("the text did not fit"));
                }
                // 쓰다 만 글이 있었다. 사용자의 글이라 지우지 않는다
                None => return Err(draft()),
            }
        }
        Err(changed("the text did not go into the chat"))
    }
}

impl Live {
    pub fn here() -> Self {
        match teams_dir_override() {
            Some(d) => Self::new(Some(d), true),
            None => Self::new(teams_dir(), false),
        }
    }

    /// 다른 곳에 둔 Teams 자료.
    pub fn at(root: &Path) -> Self {
        Self::new(Some(root.to_path_buf()), true)
    }

    fn new(root: Option<PathBuf>, open: bool) -> Self {
        Self(Arc::new(Inner {
            root,
            open,
            last: Mutex::default(),
            seen: Mutex::default(),
            sending: Mutex::default(),
        }))
    }
}

impl Inner {
    /// 허락 없이 폴더를 열면 macOS 가 묻는 창을 띄우고 답할 때까지 멈춘다. 그래서 먼저 본다.
    fn root(&self) -> AppResult<&Path> {
        let Some(root) = &self.root else {
            return Err(State::Unsupported.check().unwrap_err());
        };
        if !self.open && !ax::full_disk() {
            State::NoPermission.check()?;
        }
        Ok(root)
    }

    fn state(&self) -> State {
        match self.root().and_then(cache::has_account) {
            Ok(false) => State::LoggedOut,
            Ok(true) if ax::SUPPORTED && ax::pid_of(BUNDLE_ID).is_none() => State::NotRunning,
            Ok(true) => State::Ready,
            Err(e) => match e.key() {
                Some(crate::UNSUPPORTED) => State::Unsupported,
                Some(crate::NO_PERMISSION) => State::NoPermission,
                Some(crate::NOT_INSTALLED) => State::NotInstalled,
                // 읽을 때 같은 오류가 까닭과 함께 나온다
                _ => State::Ready,
            },
        }
    }

    fn status(&self) -> Status {
        Status {
            state: self.state(),
            accessibility: ax::trusted(),
            sends: ax::SUPPORTED,
        }
    }

    fn read(&self) -> AppResult<Arc<Snapshot>> {
        let root = self.root()?;
        let stamp = cache::stamp(root)?;
        let mut last = lock(&self.last);
        if let Some((had, s)) = &*last
            && *had == stamp
        {
            return Ok(s.clone());
        }
        let now = Arc::new(cache::read(root)?);
        if now.accounts.is_empty() {
            State::LoggedOut.check()?;
        }
        *last = Some((stamp, now.clone()));
        Ok(now)
    }

    fn send(&self, room: &str, text: &str) -> AppResult<Sent> {
        let _one = lock(&self.sending);
        self.status().check_send()?;
        let had = self.read()?;
        let room = had.room(room)?;
        if room.draft {
            return Err(draft());
        }
        let front = ax::front();
        let r = self.type_and_send(&had, &room.id, text);
        if let Some(b) = front.filter(|b| b != BUNDLE_ID) {
            let _ = ax::launch(&b);
        }
        r
    }

    fn type_and_send(&self, had: &Snapshot, room: &str, text: &str) -> AppResult<Sent> {
        let old: HashSet<&str> = had.messages_in(room).map(|m| m.id.as_str()).collect();
        // 켤 때마다 다른 수. 앞서 연 링크와 겹치지 않는다
        let seed = chrono::Utc::now().timestamp_millis() as usize;
        ax::open_behind(&link(room, None, seed))?;
        let c = Composer::open()?;
        c.fill(room, text, seed)?;
        c.focus()?;
        ax::press(c.pid, Key::Return);
        // 여기부터는 실패해도 이미 나갔을 수 있다
        let mine = || {
            let now = self.read().ok()?;
            let mut all = now.messages_in(room);
            let new =
                all.find(|m| m.mine && !old.contains(m.id.as_str()) && flat(&m.text) == flat(text));
            new.map(|_| Sent::Delivered)
        };
        if let Some(sent) = wait(SENT_WAIT, mine) {
            return Ok(sent);
        }
        if c.text().is_some_and(|t| copies(&t, text) == Some(1)) {
            c.clear()?;
            return Err(changed("Return did not send the text"));
        }
        Ok(Sent::Uncertain)
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(AppError::internal)
}

#[async_trait]
impl Teams for Live {
    async fn status(&self) -> Status {
        // 화면이 자주 묻는다. 방금 본 것은 다시 쓴다
        let seen = lock(&self.0.seen).clone();
        if let Some((_, s)) = seen.filter(|(at, _)| at.elapsed() < STATUS_FOR) {
            return s;
        }
        let me = self.0.clone();
        let now = blocking(move || me.status()).await.unwrap_or(Status {
            state: State::NotInstalled,
            accessibility: false,
            sends: false,
        });
        *lock(&self.0.seen) = Some((Instant::now(), now.clone()));
        now
    }

    async fn read(&self) -> AppResult<Arc<Snapshot>> {
        let me = self.0.clone();
        blocking(move || me.read()).await?
    }

    async fn send(&self, room: &str, text: &str) -> AppResult<Sent> {
        let (me, room, text) = (self.0.clone(), room.to_string(), text.to_string());
        blocking(move || me.send(&room, &text)).await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_carries_the_text_as_it_is() {
        assert_eq!(
            link("48:notes", None, 7),
            "msteams:/l/chat/48:notes/conversations?n=7"
        );
        assert_eq!(
            link("19:a@thread.v2", Some("- 가 <b> & c+d\n끝"), 8),
            "msteams:/l/chat/19:a@thread.v2/conversations?n=8&message=-%20%EA%B0%80%20%26lt%3Bb%26gt%3B%20%26amp%3B%20c%2Bd%0A%EB%81%9D"
        );
    }

    #[test]
    fn only_our_own_text_counts() {
        let text = "- 하나\n\n- 둘 <b>";
        assert_eq!(copies("", text), Some(0));
        assert_eq!(copies("- 하나\u{a0}\r\n\n- 둘 <b>\n", text), Some(1));
        assert_eq!(
            copies("- 하나\n\n- 둘 <b>- 하나\n\n- 둘 <b>", text),
            Some(2)
        );
        assert_eq!(copies("쓰던 글- 하나\n\n- 둘 <b>", text), None);
        assert_eq!(copies("- 하나", text), None);
    }
}
