//! `tting_os_platform` 을 그대로 넘긴다. 새 코드는 platform 을 바로 부른다.

use std::path::PathBuf;

pub fn with_user_path(path: Option<&str>) -> String {
    tting_os_platform::user_path(path.map(std::ffi::OsStr::new))
        .to_string_lossy()
        .into_owned()
}

pub fn resolve_cli_bin(name: &str) -> PathBuf {
    tting_os_platform::resolve_bin(name)
}
