//! 이 컴퓨터에 깔린 카카오톡(공식 앱)을 읽고 쓴다. 화면은 손쉬운 사용으로, 도착한 메시지는 macOS 알림 기록으로 읽는다.
//! 대화 DB 는 열지 않는다: 26.5.0 부터 키를 암호화해 보관해 밖에서 풀 수 없다.

#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod live;
mod notices;
pub mod parse;
mod when;

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};

pub use live::Live;
pub use notices::Notice;
pub use when::When;

pub const BUNDLE_ID: &str = "com.kakao.KakaoTalkMac";
/// 설정 `accounts.<계정>.source` 이자 기억의 `source`.
pub const SOURCE: &str = "kakaotalk";
/// 설정 `accounts.<계정>.open_rooms`: 방을 열어 안 읽은 글까지 읽는다.
pub const OPEN_ROOMS: &str = "open_rooms";

pub const NO_PERMISSION: &str = "server.error.kakaotalk_permission";
pub const NOT_RUNNING: &str = "server.error.kakaotalk_not_running";
pub const LOGGED_OUT: &str = "server.error.kakaotalk_logged_out";
pub const UNSUPPORTED: &str = "server.error.kakaotalk_unsupported";

/// 이 컴퓨터의 카카오톡. 화면이 하나라 프로세스에 하나만 둔다.
pub fn app() -> Arc<dyn KakaoTalk> {
    static APP: LazyLock<Arc<dyn KakaoTalk>> = LazyLock::new(|| Arc::new(Live));
    APP.clone()
}

/// 이 오류들은 사람이 풀어야 한다. 다시 해도 같다.
pub fn needs_person(e: &AppError) -> bool {
    e.key()
        .is_some_and(|k| [NO_PERMISSION, NOT_RUNNING, LOGGED_OUT, UNSUPPORTED].contains(&k))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Ready,
    /// 이 OS 에서는 읽을 수 없다
    Unsupported,
    /// 손쉬운 사용 허락이 없거나 앱 업데이트로 풀렸다
    NoPermission,
    NotRunning,
    LoggedOut,
}

impl State {
    pub fn check(self) -> AppResult<()> {
        let (text, key) = match self {
            State::Ready => return Ok(()),
            State::Unsupported => ("KakaoTalk can be read on macOS only", UNSUPPORTED),
            State::NoPermission => (
                "Accessibility permission is off for tting-task-manager",
                NO_PERMISSION,
            ),
            State::NotRunning => ("KakaoTalk is not running on this computer", NOT_RUNNING),
            State::LoggedOut => ("KakaoTalk is logged out on this computer", LOGGED_OUT),
        };
        Err(AppError::forbidden(text).with_key(key, serde_json::Map::new()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub state: State,
    /// 알림 기록을 읽을 수 있다 (전체 디스크 접근)
    pub notices: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomKind {
    Direct,
    Group,
    Open,
    Me,
}

impl RoomKind {
    pub const ALL: [&str; 4] = ["direct", "group", "open", "me"];

    pub fn as_str(self) -> &'static str {
        match self {
            RoomKind::Direct => "direct",
            RoomKind::Group => "group",
            RoomKind::Open => "open",
            RoomKind::Me => "me",
        }
    }
}

/// 방 목록의 한 줄.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Room {
    pub name: String,
    pub kind: RoomKind,
    pub members: Option<u32>,
    pub unread: u32,
    /// `300+` 처럼 더 있는데 줄여 보인다
    pub unread_more: bool,
    /// 안 읽은 글 가운데 나를 부른 것이 있다
    pub mentioned: bool,
    pub muted: bool,
    /// 마지막 글. 길면 카카오톡이 `…` 로 줄인다
    pub last: Option<String>,
    pub at: Option<When>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    /// 보낸 사람. 내 글이면 없다
    pub from: Option<String>,
    pub mine: bool,
    pub text: String,
    /// 분까지만 안다
    pub at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sent {
    /// 방에 내 말풍선으로 나타났다
    Delivered,
    /// 보내기를 눌렀지만 말풍선을 보지 못했다. 다시 보내면 두 번 갈 수 있다
    Uncertain,
}

/// 어디까지 읽을지.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// 최근 순으로 이만큼
    Latest(usize),
    /// 오늘 글이 온 방까지. 목록은 최근 글 순서다
    Today,
}

/// 카카오톡 앱. 시험은 가짜(`fake`)를 끼운다.
#[async_trait]
pub trait KakaoTalk: Send + Sync {
    async fn status(&self) -> Status;
    /// 로그인한 사람 = 「나와의 채팅」의 이름. 방 목록을 훑어 느리다.
    async fn me(&self) -> AppResult<Option<String>>;
    /// 방 목록. 읽음 처리되지 않는다. `show` 면 닫힌 카카오톡 창을 열어서라도 읽는다.
    async fn rooms(&self, reach: Reach, show: bool) -> AppResult<Vec<Room>>;
    /// 방을 열어 최근 글을 읽고, 우리가 연 창이면 닫는다. 그 방은 읽음 처리된다.
    async fn read_room(&self, room: &str, limit: usize) -> AppResult<Vec<Message>>;
    async fn send(&self, room: &str, text: &str) -> AppResult<Sent>;
    /// 알림 기록에 남아 있는 메시지. 허락이 없으면 빈 목록이다.
    async fn notices(&self) -> AppResult<Vec<Notice>>;
}
