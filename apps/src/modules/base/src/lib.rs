//! 모든 크레이트가 쓰는 공용 계층. 파일·프로세스·네트워크를 다루는 코드는 두지 않는다.

pub mod chat_models;
mod error;
pub mod hash;
pub mod ids;
pub mod layout;
pub mod ports;
pub mod refs;
pub mod text;
pub mod time;
pub mod via;

pub use error::{AppError, AppResult, vars};

/// 빌드 버전. 릴리스 빌드는 `TTING_TASK_MANAGER_VERSION` (scripts/version.sh), 없으면 Cargo 버전.
pub const VERSION: &str = match option_env!("TTING_TASK_MANAGER_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// `TTING_TASK_MANAGER_VERSION` 으로 낸 릴리스 빌드인가. 개발 빌드의 `VERSION` 은 Cargo 버전(0.1.0)이라 릴리스 번호가 아니다.
pub const RELEASE: bool = option_env!("TTING_TASK_MANAGER_VERSION").is_some();
