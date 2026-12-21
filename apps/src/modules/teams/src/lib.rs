//! 이 컴퓨터에 깔린 Microsoft Teams(새 Teams 앱)를 읽고 쓴다. 읽기는 앱이 디스크에 둔 대화 저장소에서, 보내기는 앱 화면으로 한다.
//! Graph 를 쓰지 않는다: 앱을 등록해야 하고, 개인 계정의 대화는 읽지 못한다.

mod cache;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod html;
mod idb;
mod leveldb;
mod live;
mod v8;

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::{ax, open_teams};

pub use live::Live;

pub const BUNDLE_ID: &str = "com.microsoft.teams2";
/// 설정 `accounts.<계정>.source` 이자 기억의 `source`.
pub const SOURCE: &str = "teams";

pub const NO_PERMISSION: &str = "server.error.teams_permission";
pub const NOT_INSTALLED: &str = "server.error.teams_not_installed";
pub const LOGGED_OUT: &str = "server.error.teams_logged_out";
pub const UNSUPPORTED: &str = "server.error.teams_unsupported";
pub const CANNOT_SEND: &str = "server.error.teams_send_permission";

/// 이 컴퓨터의 Teams.
pub fn app() -> Arc<dyn Teams> {
    static APP: LazyLock<Arc<dyn Teams>> = LazyLock::new(|| Arc::new(Live::here()));
    APP.clone()
}

/// Teams 를 앞으로 가져온다. 꺼져 있으면 켠다.
pub fn launch() -> AppResult<()> {
    match ax::SUPPORTED {
        true => ax::launch(BUNDLE_ID),
        false => open_teams(),
    }
}

/// 이 오류들은 사람이 풀어야 한다. 다시 해도 같다.
pub fn needs_person(e: &AppError) -> bool {
    e.key().is_some_and(|k| {
        [
            NO_PERMISSION,
            NOT_INSTALLED,
            LOGGED_OUT,
            UNSUPPORTED,
            CANNOT_SEND,
        ]
        .contains(&k)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    /// 읽을 수는 있지만 꺼져 있어 새 글이 오지 않는다
    NotRunning,
    /// 이 OS 의 Teams 앱은 없다
    Unsupported,
    /// 전체 디스크 접근 허락이 없거나 앱 업데이트로 풀렸다
    NoPermission,
    NotInstalled,
    LoggedOut,
}

impl State {
    /// 읽을 수 있는가.
    pub fn check(self) -> AppResult<()> {
        let (text, key) = match self {
            State::Ready | State::NotRunning => return Ok(()),
            State::Unsupported => ("Teams can be read on macOS and Windows only", UNSUPPORTED),
            State::NoPermission => (
                "Full Disk Access is off for tting-task-manager",
                NO_PERMISSION,
            ),
            State::NotInstalled => ("the Teams app is not on this computer", NOT_INSTALLED),
            State::LoggedOut => ("no one is signed in to Teams on this computer", LOGGED_OUT),
        };
        Err(AppError::forbidden(text).with_key(key, serde_json::Map::new()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub state: State,
    /// 손쉬운 사용 허락. 보낼 때만 쓴다
    pub accessibility: bool,
    /// 이 OS 에서 보낼 수 있는가
    pub sends: bool,
}

impl Status {
    pub fn check_send(&self) -> AppResult<()> {
        self.state.check()?;
        if !self.sends {
            return State::Unsupported.check();
        }
        if !self.accessibility {
            let e = AppError::forbidden("Accessibility permission is off for tting-task-manager");
            return Err(e.with_key(CANNOT_SEND, serde_json::Map::new()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomKind {
    Direct,
    Group,
    Meeting,
    Channel,
    Me,
}

impl RoomKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RoomKind::Direct => "direct",
            RoomKind::Group => "group",
            RoomKind::Meeting => "meeting",
            RoomKind::Channel => "channel",
            RoomKind::Me => "me",
        }
    }
}

/// 이 컴퓨터의 Teams 에 로그인한 계정.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Account {
    /// `<테넌트>:<사용자>`
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub org: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Room {
    pub id: String,
    /// [`Account::id`]
    pub account: String,
    /// 채널은 `팀 / 채널`
    pub name: String,
    pub kind: RoomKind,
    pub members: Option<usize>,
    pub unread: usize,
    /// 안 읽은 글 가운데 나를 부른 것이 있다
    pub mentioned: bool,
    pub last: Option<String>,
    pub last_from: Option<String>,
    pub at: Option<DateTime<Utc>>,
    /// 쓰다 만 글이 있다
    pub draft: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub id: String,
    /// [`Room::id`]
    pub room: String,
    /// 보낸 사람
    pub from: Option<String>,
    pub from_id: Option<String>,
    pub mine: bool,
    pub text: String,
    pub at: DateTime<Utc>,
    /// 고칠 때마다 커진다
    pub version: i64,
    /// 답글이면 원글의 id
    pub reply_to: Option<String>,
    /// 글에서 나를 불렀다
    pub mentions_me: bool,
    /// 봇이 쓴 글
    pub bot: bool,
}

/// 지금 디스크에 있는 대화. Teams 가 최근 것만 남겨, 옛 글은 없을 수 있다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub accounts: Vec<Account>,
    /// 최근 글 순서
    pub rooms: Vec<Room>,
    /// 오래된 것부터
    pub messages: Vec<Message>,
}

impl Snapshot {
    /// 이름이나 id 가 정확히 같은 방. 이름이 같은 방이 여럿이면 고르지 않는다.
    pub fn room(&self, name: &str) -> AppResult<&Room> {
        let name = name.trim();
        if let Some(r) = self.rooms.iter().find(|r| r.id == name) {
            return Ok(r);
        }
        let mut same = self.rooms.iter().filter(|r| r.name == name);
        match (same.next(), same.count()) {
            (Some(r), 0) => Ok(r),
            (Some(_), n) => Err(AppError::conflict(format!(
                "{} Teams chats are named {name}; use the id",
                n + 1
            ))
            .keyed("server.error.teams_same_name", "room", name)),
            (None, _) => Err(AppError::not_found(format!("Teams chat {name}")).keyed(
                "server.error.teams_no_room",
                "room",
                name,
            )),
        }
    }

    pub fn messages_in<'a>(&'a self, room: &'a str) -> impl Iterator<Item = &'a Message> {
        self.messages.iter().filter(move |m| m.room == room)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sent {
    /// 내 글로 저장된 것을 보았다
    Delivered,
    /// 보냈지만 저장된 것을 보지 못했다. 다시 보내면 두 번 갈 수 있다
    Uncertain,
}

/// Teams 앱. 시험은 가짜(`fake`)를 끼운다.
#[async_trait]
pub trait Teams: Send + Sync {
    async fn status(&self) -> Status;
    /// 상대에게 읽음으로 보이지 않는다.
    async fn read(&self) -> AppResult<Arc<Snapshot>>;
    /// `room` 은 [`Room::id`]. 보내는 동안 Teams 창이 앞으로 나올 수 있다.
    async fn send(&self, room: &str, text: &str) -> AppResult<Sent>;
}
