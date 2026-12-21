//! 시험용 카카오톡.

use std::sync::Mutex;

use async_trait::async_trait;
use tting_task_manager_base::{AppError, AppResult};

use crate::{KakaoTalk, Message, Notice, Reach, Room, Sent, State, Status};

pub struct Fake {
    pub status: Mutex<Status>,
    pub me: Mutex<Option<String>>,
    pub rooms: Mutex<Vec<Room>>,
    pub messages: Mutex<Vec<(String, Vec<Message>)>>,
    pub notices: Mutex<Vec<Notice>>,
    /// 열어 읽은 방
    pub opened: Mutex<Vec<String>>,
    pub sent: Mutex<Vec<(String, String)>>,
    pub delivery: Mutex<Sent>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            status: Mutex::new(Status {
                state: State::Ready,
                notices: false,
            }),
            me: Mutex::new(Some("알렉스".into())),
            rooms: Mutex::default(),
            messages: Mutex::default(),
            notices: Mutex::default(),
            opened: Mutex::default(),
            sent: Mutex::default(),
            delivery: Mutex::new(Sent::Delivered),
        }
    }
}

impl Fake {
    fn check(&self) -> AppResult<()> {
        self.status.lock().unwrap().state.check()
    }
}

#[async_trait]
impl KakaoTalk for Fake {
    async fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    async fn me(&self) -> AppResult<Option<String>> {
        self.check()?;
        Ok(self.me.lock().unwrap().clone())
    }

    async fn rooms(&self, reach: Reach, _show: bool) -> AppResult<Vec<Room>> {
        self.check()?;
        let all = self.rooms.lock().unwrap().clone();
        let n = match reach {
            Reach::Latest(n) => n,
            Reach::Today => all.len(),
        };
        Ok(all.into_iter().take(n).collect())
    }

    async fn read_room(&self, room: &str, limit: usize) -> AppResult<Vec<Message>> {
        self.check()?;
        self.opened.lock().unwrap().push(room.to_string());
        let all = self.messages.lock().unwrap();
        let (_, m) = all
            .iter()
            .find(|(r, _)| r == room)
            .ok_or_else(|| AppError::not_found(room))?;
        Ok(m[m.len().saturating_sub(limit)..].to_vec())
    }

    async fn send(&self, room: &str, text: &str) -> AppResult<Sent> {
        self.check()?;
        self.sent.lock().unwrap().push((room.into(), text.into()));
        Ok(*self.delivery.lock().unwrap())
    }

    async fn notices(&self) -> AppResult<Vec<Notice>> {
        Ok(self.notices.lock().unwrap().clone())
    }
}
