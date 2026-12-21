//! 실제 카카오톡. 손쉬운 사용 호출은 막히는 호출이라 따로 띄운 스레드에서 한 번에 하나만 한다.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Local;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::ax::{self, Element, Node};

use crate::parse::{self, CHATS_TAB, MAIN_WINDOW, OPEN_ROOM};
use crate::{BUNDLE_ID, KakaoTalk, Message, Notice, Reach, Room, RoomKind, Sent, State, Status};
use crate::{notices, parse::shortened};

/// 줄 → 칸 → 스크롤 → 글.
const ROW_DEPTH: usize = 3;
/// 창 → 단추 · 표가 있는 데까지. 줄은 따로 읽는다.
const CHROME_DEPTH: usize = 1;
const OPEN_WAIT: Duration = Duration::from_secs(5);
const SEND_WAIT: Duration = Duration::from_secs(6);
const PRESS_WAIT: Duration = Duration::from_millis(1500);
const POLL: Duration = Duration::from_millis(100);
const STATUS_FOR: Duration = Duration::from_secs(1);
/// 목록 위쪽에 고정한 옛 방이 있어, 이만큼 이어서 오늘 글이 없어야 그친다.
const OLD_IN_A_ROW: usize = 40;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub struct Live;

#[derive(Clone)]
struct App {
    pid: i32,
    root: Element,
}

struct RoomWindow {
    app: App,
    window: Element,
    /// 우리가 열었다. 다 쓰면 닫는다
    ours: bool,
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
    AppError::unavailable(format!("KakaoTalk's window is not as expected: {what}"))
        .with_key("server.error.kakaotalk_screen", serde_json::Map::new())
}

impl App {
    fn new() -> AppResult<Self> {
        if !ax::SUPPORTED {
            State::Unsupported.check()?;
        }
        if !ax::trusted() {
            State::NoPermission.check()?;
        }
        let Some(pid) = ax::pid_of(BUNDLE_ID) else {
            State::NotRunning.check()?;
            unreachable!("not running is an error");
        };
        Ok(Self {
            pid,
            root: Element::app(pid),
        })
    }

    fn windows(&self) -> Vec<Element> {
        self.root.list("AXWindows")
    }

    fn main(&self) -> Option<Element> {
        let id = |w: &Element| w.text("AXIdentifier");
        self.windows()
            .into_iter()
            .find(|w| id(w).as_deref() == Some(MAIN_WINDOW))
    }

    /// 로그인한 주 창. 닫혀 있으면 `show` 일 때만 연다.
    fn ready(&self, show: bool) -> AppResult<Option<Element>> {
        let window = match self.main() {
            Some(w) => w,
            None if show => {
                ax::launch(BUNDLE_ID)?;
                wait(OPEN_WAIT, || self.main()).ok_or_else(|| changed("no main window"))?
            }
            None => return Ok(None),
        };
        if !parse::logged_in(&window.tree(CHROME_DEPTH)) {
            State::LoggedOut.check()?;
        }
        Ok(Some(window))
    }

    fn table(window: &Element) -> Option<Element> {
        window
            .list("AXChildren")
            .into_iter()
            .filter(|e| e.text("AXRole").as_deref() == Some("AXScrollArea"))
            .find_map(|s| {
                s.list("AXChildren")
                    .into_iter()
                    .find(|t| t.text("AXRole").as_deref() == Some("AXTable"))
            })
    }

    /// 채팅 탭의 줄들. 다른 탭이 보이면 채팅 탭을 누른다. `asked` 가 아니면 사용자가 카카오톡을 쓰는 동안에는 누르지 않는다.
    fn rows(&self, main: &Element, asked: bool) -> AppResult<Vec<Element>> {
        let now = Local::now();
        let read = || {
            let rows = Self::table(main)?.list("AXRows");
            let shown = rows
                .iter()
                .take(5)
                .any(|r| parse::room(&r.tree(ROW_DEPTH), now).is_some());
            shown.then_some(rows)
        };
        if let Some(rows) = read() {
            return Ok(rows);
        }
        if !asked && self.root.flag("AXFrontmost") {
            return Ok(vec![]);
        }
        let tab = main
            .list("AXChildren")
            .into_iter()
            .find(|e| e.text("AXIdentifier").as_deref() == Some(CHATS_TAB))
            .ok_or_else(|| changed("no chats tab"))?;
        tab.press("AXPress")?;
        wait(OPEN_WAIT, read).ok_or_else(|| changed("no chat list"))
    }

    fn room_window(&self, name: &str) -> Option<Element> {
        let is = |w: &Element| {
            w.text("AXIdentifier").as_deref() != Some(MAIN_WINDOW)
                && w.text("AXTitle").as_deref() == Some(name)
        };
        self.windows().into_iter().find(is)
    }

    /// `only` 면 이름이 같은 방이 또 있는지 끝까지 본다. 방이 수백 개면 수십 초 걸려 보낼 때만 한다.
    fn open(&self, name: &str, only: bool) -> AppResult<RoomWindow> {
        let main = self.ready(true)?.ok_or_else(|| changed("no main window"))?;
        let now = Local::now();
        let mut found = Vec::new();
        for row in self.rows(&main, true)? {
            let title = row_name(&row);
            if title.is_some_and(|t| t == name || t.ends_with(&format!(", {name}"))) {
                let room = parse::room(&row.tree(ROW_DEPTH), now);
                found.extend(room.filter(|r| r.name == name).map(|_| row));
            }
            if !only && !found.is_empty() {
                break;
            }
        }
        let row = match &found[..] {
            [row] => row,
            [] => {
                return Err(AppError::not_found(format!("KakaoTalk room {name}")).keyed(
                    "server.error.kakaotalk_no_room",
                    "room",
                    name,
                ));
            }
            // 이름이 같은 방이 여럿이면 어느 방인지 알 수 없어 열지 않는다
            many => {
                return Err(AppError::conflict(format!(
                    "{} KakaoTalk rooms are named {name}",
                    many.len()
                ))
                .keyed("server.error.kakaotalk_same_name", "room", name));
            }
        };
        if let Some(window) = self.room_window(name) {
            return Ok(RoomWindow {
                app: self.clone(),
                window,
                ours: false,
            });
        }
        self.enter(row)?;
        let window = wait(OPEN_WAIT, || self.room_window(name));
        Ok(RoomWindow {
            app: self.clone(),
            window: window.ok_or_else(|| changed("the room did not open"))?,
            ours: true,
        })
    }

    /// 줄의 메뉴에서 「채팅방 열기」를 누른다. 메뉴는 반드시 닫고 끝낸다.
    fn enter(&self, row: &Element) -> AppResult<()> {
        if self.root.open_menu(self.pid).is_some() {
            return Err(AppError::conflict("a KakaoTalk menu is already open")
                .with_key("server.error.kakaotalk_busy", serde_json::Map::new()));
        }
        let cell = row.list("AXChildren").into_iter().next();
        // 메뉴가 떠도 시간 초과로 답하는 때가 있어 결과를 보지 않고 메뉴를 찾는다
        let _ = cell
            .ok_or_else(|| changed("empty row"))?
            .press("AXShowMenu");
        let menu = wait(OPEN_WAIT, || self.root.open_menu(self.pid))
            .ok_or_else(|| changed("no room menu"))?;
        let item = menu.list("AXChildren").into_iter().find(|i| {
            i.text("AXTitle")
                .is_some_and(|t| OPEN_ROOM.contains(&t.trim()))
        });
        let pressed = match item {
            Some(i) => i.press("AXPress"),
            None => Err(changed("no open item in the room menu")),
        };
        if pressed.is_err() {
            let _ = menu.press("AXCancel");
        }
        pressed
    }
}

/// 줄의 방 이름만 빨리 읽는다.
fn row_name(row: &Element) -> Option<String> {
    let cell = row.list("AXChildren").into_iter().next()?;
    cell.list("AXChildren")
        .into_iter()
        .find(|e| e.text("AXRole").as_deref() == Some("AXStaticText"))?
        .text("AXValue")
}

impl RoomWindow {
    fn done(self) {
        if self.ours
            && let Some(b) = self.window.one("AXCloseButton")
        {
            let _ = b.press("AXPress");
        }
    }

    fn messages(&self, limit: usize) -> AppResult<Vec<Message>> {
        let table = App::table(&self.window).ok_or_else(|| changed("no messages"))?;
        let frame = table.tree(0);
        let rows = table.list("AXRows");
        // 날짜 줄 · 빈 줄이 섞여 있어 넉넉히 읽는다
        let from = rows.len().saturating_sub(limit * 2 + 10);
        let rows: Vec<Node> = rows[from..].iter().map(|r| r.tree(ROW_DEPTH)).collect();
        let mut all = parse::messages(&rows, frame.x, frame.x + frame.w, Local::now());
        Ok(all.split_off(all.len().saturating_sub(limit)))
    }

    /// 글 칸과 보내기 단추. 단추에 이름이 없는 판이 있어 자리(글 칸 아래 맨 오른쪽)로 찾는다.
    fn composer(&self) -> AppResult<(Element, Element)> {
        let kids = self.window.list("AXChildren");
        let field = kids
            .iter()
            .filter(|e| e.text("AXRole").as_deref() == Some("AXScrollArea"))
            .find_map(|s| {
                let mut inner = s.list("AXChildren").into_iter();
                inner.find(|t| t.text("AXRole").as_deref() == Some("AXTextArea"))
            })
            .ok_or_else(|| changed("no text field"))?;
        let below = field.tree(0);
        let button = kids
            .into_iter()
            .map(|e| (e.tree(0), e))
            .filter(|(n, _)| n.role == "AXButton" && n.y >= below.y + below.h - 4.0 && n.w >= 40.0)
            .max_by(|(a, _), (b, _)| a.x.total_cmp(&b.x))
            .ok_or_else(|| changed("no send button"))?;
        Ok((field, button.1))
    }

    /// 카카오톡 안에서 이 방의 글 칸에 커서를 둔다. 다른 방에 두어졌으면 보내지 않는다.
    fn focus(&self, field: &Element) -> AppResult<()> {
        let here = || {
            let window = self.app.root.one("AXFocusedWindow")?;
            let at = self.app.root.one("AXFocusedUIElement")?;
            (window.is(&self.window) && at.is(field)).then_some(())
        };
        let _ = self.window.turn_on("AXMain");
        let _ = field.turn_on("AXFocused");
        if wait(PRESS_WAIT, here).is_none() {
            let _ = field.put("AXValue", "");
            return Err(changed("the cursor is not in the room"));
        }
        Ok(())
    }

    fn send(&self, text: &str) -> AppResult<Sent> {
        const RECENT: usize = 20;
        let (field, button) = self.composer()?;
        let typed = || field.text("AXValue").unwrap_or_default();
        if !typed().is_empty() {
            return Err(AppError::conflict("the room has an unsent draft")
                .with_key("server.error.kakaotalk_draft", serde_json::Map::new()));
        }
        let same = |m: &Message| m.mine && shortened(&m.text, text);
        let count =
            |w: &Self| Ok::<_, AppError>(w.messages(RECENT)?.iter().filter(|m| same(m)).count());
        let before = count(self)?;
        // AXValue 로 넣으면 보내기 단추가 켜지지 않는다
        field.put("AXSelectedText", text)?;
        let flat = |s: &str| s.replace("\r\n", "\n").replace('\r', "\n");
        let ready = wait(SEND_WAIT, || {
            (flat(&typed()) == flat(text) && button.flag("AXEnabled")).then_some(())
        });
        if ready.is_none() {
            let _ = field.put("AXValue", "");
            return Err(changed("the text did not go into the room"));
        }
        // 여기부터는 실패해도 이미 나갔을 수 있다
        let _ = button.press("AXPress");
        // 26.5 는 단추 누르기를 받고도 보내지 않는다. 글이 그대로면 Return 으로 보낸다
        if wait(PRESS_WAIT, || typed().is_empty().then_some(())).is_none() {
            self.focus(&field)?;
            ax::press(self.app.pid, ax::Key::Return);
            if wait(SEND_WAIT, || typed().is_empty().then_some(())).is_none() {
                // Return 이 줄바꿈인 설정이다. 넣은 글을 지우고 보내지 못했다고 한다
                let _ = field.put("AXValue", "");
                return Err(changed("neither the send button nor Return sent the text"));
            }
        }
        let shown = wait(SEND_WAIT, || {
            (typed().is_empty() && count(self).is_ok_and(|n| n > before)).then_some(())
        });
        Ok(match shown {
            Some(()) => Sent::Delivered,
            None => Sent::Uncertain,
        })
    }
}

fn rooms(reach: Reach, show: bool) -> AppResult<Vec<Room>> {
    let app = App::new()?;
    let Some(main) = app.ready(show)? else {
        return Ok(vec![]);
    };
    let now = Local::now();
    let mut out: Vec<Room> = Vec::new();
    let mut old = 0;
    for row in app.rows(&main, show)? {
        let Some(room) = parse::room(&row.tree(ROW_DEPTH), now) else {
            continue;
        };
        old = match room.at {
            Some(w) if w.minute => 0,
            _ => old + 1,
        };
        out.push(room);
        let enough = match reach {
            Reach::Latest(n) => out.len() >= n,
            Reach::Today => old >= OLD_IN_A_ROW,
        };
        if enough {
            break;
        }
    }
    Ok(out)
}

fn status() -> Status {
    let notices = notices::readable(&notices::path());
    let of = |state| Status { state, notices };
    let app = match App::new() {
        Ok(a) => a,
        Err(e) => return of(state_of(&e)),
    };
    match app.ready(false) {
        // 창을 닫아 둔 것도 된 것으로 본다. 로그인은 창을 열어야 안다
        Ok(_) => of(State::Ready),
        Err(e) => of(state_of(&e)),
    }
}

fn state_of(e: &AppError) -> State {
    match e.key() {
        Some(crate::UNSUPPORTED) => State::Unsupported,
        Some(crate::NO_PERMISSION) => State::NoPermission,
        Some(crate::NOT_RUNNING) => State::NotRunning,
        Some(crate::LOGGED_OUT) => State::LoggedOut,
        _ => State::NotRunning,
    }
}

fn me() -> AppResult<Option<String>> {
    let app = App::new()?;
    let Some(main) = app.ready(true)? else {
        return Ok(None);
    };
    let now = Local::now();
    let rows = app.rows(&main, true)?;
    let mut rooms = rows
        .iter()
        .filter_map(|r| parse::room(&r.tree(ROW_DEPTH), now));
    Ok(rooms.find(|r| r.kind == RoomKind::Me).map(|r| r.name))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(move || {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        f()
    })
    .await
    .map_err(AppError::internal)?
}

#[async_trait]
impl KakaoTalk for Live {
    async fn status(&self) -> Status {
        // 긴 읽기가 도는 동안에도 화면이 상태를 묻는다. 줄을 서지 않고, 방금 본 것은 다시 쓴다
        static SEEN: Mutex<Option<(Instant, Status)>> = Mutex::new(None);
        let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some((_, s)) = seen.filter(|(at, _)| at.elapsed() < STATUS_FOR) {
            return s;
        }
        let now = tokio::task::spawn_blocking(status).await.unwrap_or(Status {
            state: State::NotRunning,
            notices: false,
        });
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), now.clone()));
        now
    }

    async fn me(&self) -> AppResult<Option<String>> {
        blocking(me).await
    }

    async fn rooms(&self, reach: Reach, show: bool) -> AppResult<Vec<Room>> {
        blocking(move || rooms(reach, show)).await
    }

    async fn read_room(&self, room: &str, limit: usize) -> AppResult<Vec<Message>> {
        let room = room.to_string();
        blocking(move || {
            let w = App::new()?.open(&room, false)?;
            let got = w.messages(limit);
            w.done();
            got
        })
        .await
    }

    async fn send(&self, room: &str, text: &str) -> AppResult<Sent> {
        let (room, text) = (room.to_string(), text.to_string());
        blocking(move || {
            let w = App::new()?.open(&room, true)?;
            let got = w.send(&text);
            w.done();
            got
        })
        .await
    }

    async fn notices(&self) -> AppResult<Vec<Notice>> {
        blocking(|| notices::read(&notices::path())).await
    }
}
