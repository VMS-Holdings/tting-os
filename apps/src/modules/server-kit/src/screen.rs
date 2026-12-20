//! 앱 화면에서 온 요청인지 가린다. 데스크톱 앱이 서버를 띄울 때 표준 입력으로 준 값을 요청마다 헤더로 싣는다.
//! 환경 변수 · 파일에 두지 않아 같은 컴퓨터의 다른 프로그램(에이전트 · 자동화)은 그 값을 모른다.

use std::io::BufRead;
use std::sync::OnceLock;

use http::HeaderMap;
use tting_task_manager_base::{AppError, AppResult};

pub const SCREEN_HEADER: &str = "x-tting-task-manager-screen";
/// `stdin` 이면 서버가 첫 줄을 화면 값으로 읽는다.
pub const SCREEN_ENV: &str = "TTING_TASK_MANAGER_SCREEN";
pub const SCREEN_STDIN: &str = "stdin";
const TOKEN_MIN: usize = 16;

static TOKEN: OnceLock<String> = OnceLock::new();

tokio::task_local! {
    static FROM_SCREEN: bool;
}

/// 서버가 뜰 때 한 번 부른다. 값을 못 받으면 화면에서만 되는 일이 모두 거절된다.
pub fn read_screen_token() {
    if std::env::var(SCREEN_ENV).as_deref() != Ok(SCREEN_STDIN) {
        return;
    }
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_ok() && line.trim().len() >= TOKEN_MIN {
        let _ = TOKEN.set(line.trim().to_string());
    }
}

pub(crate) fn is_screen(headers: &HeaderMap) -> bool {
    let sent = headers.get(SCREEN_HEADER).and_then(|v| v.to_str().ok());
    TOKEN.get().is_some() && sent == TOKEN.get().map(String::as_str)
}

pub(crate) async fn scoped<F: Future>(screen: bool, f: F) -> F::Output {
    FROM_SCREEN.scope(screen, f).await
}

/// 시험에서 화면이 부른 것처럼 돌린다.
pub async fn as_screen<F: Future>(f: F) -> F::Output {
    scoped(true, f).await
}

pub fn require_screen() -> AppResult<()> {
    if FROM_SCREEN.try_with(|s| *s).unwrap_or(false) {
        return Ok(());
    }
    Err(
        AppError::forbidden("only a person can do this, in the app window")
            .with_key("server.error.screen_only", Default::default()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_screen_passes() {
        assert!(require_screen().is_err());
        assert!(scoped(false, async { require_screen() }).await.is_err());
        assert!(as_screen(async { require_screen() }).await.is_ok());
        let in_task = as_screen(async { tokio::spawn(async { require_screen() }).await.unwrap() });
        assert!(in_task.await.is_err(), "따로 띄운 작업에는 이어지지 않는다");

        let mut h = HeaderMap::new();
        h.insert(SCREEN_HEADER, "".parse().unwrap());
        assert!(
            !is_screen(&h),
            "값을 못 받은 서버는 무엇도 화면으로 보지 않는다"
        );
        TOKEN.set("0123456789abcdef".into()).unwrap();
        assert!(!is_screen(&h));
        h.insert(SCREEN_HEADER, "0123456789abcdef".parse().unwrap());
        assert!(is_screen(&h));
    }
}
