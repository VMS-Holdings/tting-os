//! 이 Mac 에서 읽는다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::{ax, user_home};

use crate::{App, Chats, Message, Notice, Room, Rooms, State, Want, apple, notices, whatsapp};

/// 시험할 때 읽을 홈 폴더. 이때는 허락과 앱이 켜져 있는지를 보지 않는다.
pub const HOME_ENV: &str = "TTING_TASK_MANAGER_CHATS_HOME";

#[derive(Clone)]
pub struct Live {
    home: Arc<Path>,
    test: bool,
}

impl Live {
    pub fn here() -> Self {
        let set = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty());
        match set {
            Some(d) => Self::at(PathBuf::from(d)),
            None => Self {
                home: user_home().into(),
                test: false,
            },
        }
    }

    pub fn at(home: PathBuf) -> Self {
        Self {
            home: home.into(),
            test: true,
        }
    }

    /// 허락 없이 다른 앱의 폴더를 열면 macOS 가 묻는 창을 띄우고 답할 때까지 멈춘다. 그래서 먼저 본다.
    fn now(&self, app: App) -> State {
        if !self.test && !ax::SUPPORTED {
            return State::Unsupported;
        }
        if !self.test && !ax::full_disk() {
            return State::NoPermission;
        }
        let kept = match app {
            // 앱을 켜지 않아도 macOS 가 새 메시지를 받아 둔다
            App::AppleMessages if self.home.join(apple::DB).exists() => return State::Ready,
            App::AppleMessages => return State::LoggedOut,
            App::Whatsapp => whatsapp::chats_file(&self.home).exists(),
            App::Line => true,
        };
        if self.test {
            return if kept { State::Ready } else { State::LoggedOut };
        }
        match (ax::installed(app.bundle()), kept) {
            (false, _) => State::NotInstalled,
            (_, false) => State::LoggedOut,
            _ if ax::pid_of(app.bundle()).is_none() => State::NotRunning,
            _ => State::Ready,
        }
    }

    async fn on<T: Send + 'static>(
        &self,
        app: App,
        f: impl FnOnce(&Path) -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let me = self.clone();
        let work = move || {
            me.now(app).check(app)?;
            f(&me.home)
        };
        tokio::task::spawn_blocking(work)
            .await
            .map_err(AppError::internal)?
    }
}

/// LINE 의 대화는 읽을 수 없다. 모아 둔 알림은 부르는 쪽이 갖고 있다.
fn only_notices() -> AppError {
    AppError::invalid("LINE keeps its chats encrypted; only its notifications can be read")
}

#[async_trait]
impl Chats for Live {
    async fn state(&self, app: App) -> State {
        let me = self.clone();
        let state = tokio::task::spawn_blocking(move || me.now(app)).await;
        state.unwrap_or(State::Unsupported)
    }

    async fn accounts(&self, app: App) -> AppResult<Vec<String>> {
        self.on(app, move |home| match app {
            App::AppleMessages => apple::Db::open(home)?.accounts(),
            App::Whatsapp | App::Line => Ok(vec![]),
        })
        .await
    }

    async fn rooms(&self, app: App, want: Rooms) -> AppResult<Vec<Room>> {
        self.on(app, move |home| match app {
            App::AppleMessages => apple::Db::open(home)?.rooms(&want),
            App::Whatsapp => whatsapp::Db::open(home)?.rooms(&want),
            App::Line => Err(only_notices()),
        })
        .await
    }

    async fn messages(&self, app: App, want: Want) -> AppResult<Vec<Message>> {
        self.on(app, move |home| match app {
            App::AppleMessages => apple::Db::open(home)?.messages(&want),
            App::Whatsapp => whatsapp::Db::open(home)?.messages(&want),
            App::Line => Err(only_notices()),
        })
        .await
    }

    async fn notices(&self, app: App) -> AppResult<Vec<Notice>> {
        self.on(app, move |home| {
            notices::read(&notices::path(home), app.bundle())
        })
        .await
    }
}
