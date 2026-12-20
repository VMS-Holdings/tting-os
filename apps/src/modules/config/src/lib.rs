//! 사용자 셋업 `~/.tting/` 와 단일 설정 파일 `config.yml`.

mod edit;
mod local;
mod paths;
mod renamed;
mod shortcut;
mod types;
mod work;

pub use edit::{EditOp, edit_config_file, replace_config_file, revision_of};
pub use local::{
    DEFAULT_VAULT, DEFAULT_WORKSPACE, NAME_MAX_CHARS, apply_local_vaults, split_project_ref,
    valid_name, workspaces_op,
};
pub use paths::Paths;
pub use renamed::{plugin_repo_names, rename_stored_names};
pub use shortcut::normalize_shortcut;
pub use types::*;
pub use work::*;

use tting_task_manager_base::{AppError, AppResult};

/// `config.yml` 을 읽고 로컬 vault 폴더를 채운다. 파일이 없으면 기본값.
pub fn load(paths: &Paths) -> AppResult<Config> {
    let file = paths.config_file();
    let mut config = match std::fs::read_to_string(&file) {
        Ok(t) => parse(&t)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(AppError::internal(format!("{}: {e}", file.display()))),
    };
    apply_local_vaults(&mut config, paths);
    Ok(config)
}

pub fn parse(text: &str) -> AppResult<Config> {
    if text.trim().is_empty() {
        return Ok(Config::default());
    }
    let mut config: Config =
        serde_yaml::from_str(text).map_err(|e| AppError::invalid(format!("config.yml: {e}")))?;
    config.fill_accounts();
    config.rename_stored();
    Ok(config)
}

pub fn read_raw(paths: &Paths) -> AppResult<(String, String)> {
    let text = std::fs::read_to_string(paths.config_file()).unwrap_or_default();
    let rev = revision_of(&text);
    Ok((text, rev))
}
