//! PATH 가 짧은 환경(데스크톱 자식 프로세스)에서 `claude`·`agy`·`codex` 를 찾는다. OS 차이는 platform 이 맡는다.

use std::path::PathBuf;

/// PATH 뒤에 사용자 bin 폴더를 붙인다 (앞에 두지 않아 사용자 선택을 존중).
pub fn with_user_path(path: Option<&str>) -> String {
    tting_os_platform::user_path(path.map(std::ffi::OsStr::new))
        .to_string_lossy()
        .into_owned()
}

/// 실행 파일 절대 경로. 못 찾으면 이름 그대로 (spawn 이 ENOENT 를 낸다).
pub fn resolve_cli_bin(name: &str) -> PathBuf {
    tting_os_platform::resolve_bin(name)
}
