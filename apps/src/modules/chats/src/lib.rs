//! 이 Mac 의 LINE · WhatsApp · 메시지 앱을 읽는다. 쓰지 않는다.
//! WhatsApp · 메시지는 앱이 디스크에 둔 대화를 그때그때 읽는다. LINE 은 대화를 암호화해 두고 화면의 글자도 내주지 않아 도착한 알림만 읽는다.

mod apple;
mod contacts;
mod db;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod live;
pub mod notices;
mod typed;
mod whatsapp;

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::ax;

pub use live::{HOME_ENV, Live};
pub use notices::Notice;

pub const NO_PERMISSION: &str = "server.error.chats_permission";
pub const NOT_INSTALLED: &str = "server.error.chats_not_installed";
pub const LOGGED_OUT: &str = "server.error.chats_logged_out";
pub const UNSUPPORTED: &str = "server.error.chats_unsupported";
pub const CHANGED: &str = "server.error.chats_changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum App {
    Line,
    Whatsapp,
    AppleMessages,
}

impl App {
    pub const ALL: [App; 3] = [App::Line, App::Whatsapp, App::AppleMessages];

    /// 설정 `accounts.<계정>.source`.
    pub const fn source(self) -> &'static str {
        match self {
            App::Line => "line",
            App::Whatsapp => "whatsapp",
            App::AppleMessages => "apple_messages",
        }
    }

    pub fn of(source: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.source() == source)
    }

    pub const fn bundle(self) -> &'static str {
        match self {
            App::Line => "jp.naver.line.mac",
            App::Whatsapp => "net.whatsapp.WhatsApp",
            App::AppleMessages => "com.apple.MobileSMS",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            App::Line => "LINE",
            App::Whatsapp => "WhatsApp",
            App::AppleMessages => "Apple Messages",
        }
    }

    /// 앱을 앞으로 가져온다. 꺼져 있으면 켠다.
    pub fn launch(self) -> AppResult<()> {
        ax::launch(self.bundle())
    }

    /// 앱이 저장하는 모양이 바뀌어 읽지 못한다.
    pub(crate) fn changed(self, e: impl std::fmt::Display) -> AppError {
        AppError::unavailable(format!("{} chats could not be read: {e}", self.name())).keyed(
            CHANGED,
            "app",
            self.name(),
        )
    }
}

/// 이 컴퓨터의 앱들.
pub fn here() -> Arc<dyn Chats> {
    static APPS: LazyLock<Arc<dyn Chats>> = LazyLock::new(|| Arc::new(Live::here()));
    APPS.clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    /// 읽을 수는 있지만 꺼져 있어 새 글이 오지 않는다
    NotRunning,
    /// macOS 가 아니다
    Unsupported,
    /// 전체 디스크 접근 허락이 없거나 앱 업데이트로 풀렸다
    NoPermission,
    NotInstalled,
    LoggedOut,
}

impl State {
    /// 읽을 수 있는가.
    pub fn check(self, app: App) -> AppResult<()> {
        let name = app.name();
        let (text, key) = match self {
            State::Ready | State::NotRunning => return Ok(()),
            State::Unsupported => (format!("{name} can be read on macOS only"), UNSUPPORTED),
            State::NoPermission => (
                "Full Disk Access is off for tting-task-manager".into(),
                NO_PERMISSION,
            ),
            State::NotInstalled => (
                format!("the {name} app is not on this computer"),
                NOT_INSTALLED,
            ),
            State::LoggedOut => (
                format!("no one is signed in to {name} on this computer"),
                LOGGED_OUT,
            ),
        };
        Err(AppError::forbidden(text).keyed(key, "app", name))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomKind {
    Direct,
    Group,
}

impl RoomKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RoomKind::Direct => "direct",
            RoomKind::Group => "group",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub kind: RoomKind,
    pub members: Option<usize>,
    pub unread: usize,
    pub last: Option<Message>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub id: String,
    /// [`Room::id`]
    pub room: String,
    pub room_name: String,
    /// 보낸 사람. 내가 쓴 글에는 없다
    pub from: Option<String>,
    pub mine: bool,
    pub text: String,
    pub at: DateTime<Utc>,
    /// 메시지 앱의 `iMessage` · `SMS` · `RCS`
    pub service: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Rooms {
    pub unread_only: bool,
    pub kind: Option<String>,
    pub limit: usize,
}

impl Rooms {
    fn fits(&self, r: &Room) -> bool {
        (!self.unread_only || r.unread > 0)
            && self.kind.as_deref().is_none_or(|k| k == r.kind.as_str())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Want {
    /// 방의 이름이나 id
    pub room: Option<String>,
    /// 글에 든 말
    pub q: Option<String>,
    /// 보낸 사람 이름의 일부
    pub from: Option<String>,
    pub since: Option<DateTime<Utc>>,
    pub limit: usize,
}

impl Want {
    fn fits(&self, m: &Message) -> bool {
        let has = |all: &str, part: &str| all.to_lowercase().contains(&part.trim().to_lowercase());
        self.q.as_deref().is_none_or(|q| has(&m.text, q))
            && self
                .from
                .as_deref()
                .is_none_or(|f| m.from.as_deref().is_some_and(|n| has(n, f)))
    }
}

/// 이름이나 id 가 정확히 같은 방. 이름이 같은 방이 여럿이면 고르지 않는다.
fn pick<'a, T>(
    app: App,
    rooms: &'a [T],
    want: &str,
    id: impl Fn(&T) -> &str,
    name: impl Fn(&T) -> &str,
) -> AppResult<&'a T> {
    let want = want.trim();
    if let Some(r) = rooms.iter().find(|r| id(r) == want) {
        return Ok(r);
    }
    let mut same = rooms.iter().filter(|r| name(r) == want);
    match (same.next(), same.count()) {
        (Some(r), 0) => Ok(r),
        (Some(_), n) => Err(AppError::conflict(format!(
            "{} {} chats are named {want}; use the id",
            n + 1,
            app.name()
        ))),
        (None, _) => Err(AppError::not_found(format!("{} chat {want}", app.name()))),
    }
}

/// 이 Mac 의 앱들. 시험은 가짜(`fake`)를 끼운다.
#[async_trait]
pub trait Chats: Send + Sync {
    async fn state(&self, app: App) -> State;
    /// 앱에 로그인한 계정. 앱이 적어 두지 않으면 비어 있다.
    async fn accounts(&self, app: App) -> AppResult<Vec<String>>;
    /// 최근 글 순서. 읽음으로 바뀌지 않는다.
    async fn rooms(&self, app: App, want: Rooms) -> AppResult<Vec<Room>>;
    /// 최근 것부터. 읽음으로 바뀌지 않는다.
    async fn messages(&self, app: App, want: Want) -> AppResult<Vec<Message>>;
    /// 알림 센터에 남아 있는 이 앱의 알림. 오래된 것부터.
    async fn notices(&self, app: App) -> AppResult<Vec<Notice>>;
}
