//! 새 Microsoft Teams 앱이 자료를 두는 곳.

use std::path::PathBuf;

use tting_task_manager_base::{AppError, AppResult};

/// Teams 폴더를 시험용 폴더로 바꾼다.
pub const TEAMS_DIR_ENV: &str = "TTING_TASK_MANAGER_TEAMS_DIR";

pub fn teams_dir_override() -> Option<PathBuf> {
    std::env::var_os(TEAMS_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// 앱의 자료 폴더. 앱이 깔려 있지 않으면 없는 경로고, 앱이 나오지 않는 OS 면 `None` 이다.
pub fn teams_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return Some(crate::user_home().join(
        "Library/Containers/com.microsoft.teams2/Data/Library/Application Support/Microsoft/MSTeams",
    ));
    #[cfg(target_os = "windows")]
    return Some(
        dirs::data_local_dir()?.join("Packages/MSTeams_8wekyb3d8bbwe/LocalCache/Microsoft/MSTeams"),
    );
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    None
}

/// Teams 를 켠다.
pub fn open_teams() -> AppResult<()> {
    open::that_detached("msteams:").map_err(AppError::internal)
}
