//! `~/.tting/plugins/state.json` (b02 §1) — 서버와 CLI 심(`plugin-mcp`)이 같이 읽는다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tting_os_base::{AppError, AppResult};
use tting_os_config::Paths;

use crate::manifest::{self, Manifest};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PluginState {
    pub version: Option<String>,
    pub enabled: bool,
    pub auto_update: bool,
    pub latest: Option<String>,
    pub error: Option<String>,
    pub checked_at: Option<DateTime<Utc>>,
    pub previous: Option<String>,
    /// 사용자가 동의한 권한 지문 (`Manifest::consent_digest`).
    #[serde(default)]
    pub granted: Option<String>,
    /// 레지스트리에서 빠졌으면 그 사유 (`i18n` · `security` · `missing` …).
    #[serde(default)]
    pub delisted: Option<String>,
    /// 새 버전이 권한을 더 달라고 해서 자동 업데이트를 멈춘 버전.
    #[serde(default)]
    pub needs_consent: Option<String>,
}

pub type States = BTreeMap<String, PluginState>;

pub fn file(paths: &Paths) -> PathBuf {
    paths.plugins_dir().join("state.json")
}

pub fn read(paths: &Paths) -> States {
    std::fs::read_to_string(file(paths))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn write(paths: &Paths, s: &States) -> AppResult<()> {
    std::fs::create_dir_all(paths.plugins_dir()).map_err(AppError::internal)?;
    let f = file(paths);
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s)?).map_err(AppError::internal)?;
    std::fs::rename(tmp, f).map_err(AppError::internal)
}

pub fn installed_dir(paths: &Paths, id: &str, ver: &str) -> PathBuf {
    paths.plugins_dir().join(id).join(ver)
}

pub fn read_manifest(dir: &Path) -> AppResult<Manifest> {
    let text = std::fs::read_to_string(dir.join("plugin.json")).map_err(|e| {
        AppError::invalid(format!("plugin.json: {e}")).with_key(
            "server.error.plugin_manifest_invalid",
            crate::registry::vars(&[("reason", &e.to_string())]),
        )
    })?;
    manifest::parse(&text).map_err(|e| {
        AppError::invalid(format!("plugin.json: {e}")).with_key(
            "server.error.plugin_manifest_invalid",
            crate::registry::vars(&[("reason", &e)]),
        )
    })
}

/// `TTING_OS_PLUGIN_DEV=/abs/a:/abs/b` 개발 폴더 (04 §4-3).
pub fn dev_dirs() -> Vec<PathBuf> {
    std::env::var_os("TTING_OS_PLUGIN_DEV")
        .map(|s| {
            std::env::split_paths(&s)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

/// 지금 쓰는 플러그인 폴더: 개발 폴더 → 설치된 버전.
pub fn current_dir(paths: &Paths, id: &str) -> Option<(PathBuf, Manifest, bool)> {
    for d in dev_dirs() {
        if let Ok(m) = read_manifest(&d)
            && m.id == id
        {
            return Some((d, m, true));
        }
    }
    let ver = read(paths).get(id)?.version.clone()?;
    let dir = installed_dir(paths, id, &ver);
    let m = read_manifest(&dir).ok()?;
    Some((dir, m, false))
}
