//! 사용자 셋업 `~/.tting/` 와 단일 설정 파일 `config.yml`.
//!
//! 앱 묶음은 기본값만 갖고, 사용자 설정·비밀키·스킬 사본·설치 플러그인은 모두 `~/.tting/` 에 둔다.

mod edit;
mod local;
mod paths;
mod types;
mod work;

pub use edit::{EditOp, edit_config_file, replace_config_file, revision_of};
pub use local::{DEFAULT_VAULT, DEFAULT_WORKSPACE, apply_local_vaults, split_project_ref};
pub use paths::Paths;
pub use types::*;
pub use work::*;

use tting_os_base::{AppError, AppResult};

/// `config.yml` 을 읽는다. 파일이 없으면 기본값.
pub fn load(paths: &Paths) -> AppResult<Config> {
    let file = paths.config_file();
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(AppError::internal(format!("{}: {e}", file.display()))),
    };
    parse(&text)
}

pub fn parse(text: &str) -> AppResult<Config> {
    if text.trim().is_empty() {
        return Ok(Config::default());
    }
    serde_yaml::from_str(text).map_err(|e| AppError::invalid(format!("config.yml: {e}")))
}

/// config.yml 원문 + 리비전 (UI 가 편집할 때 같이 돌려보낸다).
pub fn read_raw(paths: &Paths) -> AppResult<(String, String)> {
    let text = std::fs::read_to_string(paths.config_file()).unwrap_or_default();
    let rev = revision_of(&text);
    Ok((text, rev))
}
