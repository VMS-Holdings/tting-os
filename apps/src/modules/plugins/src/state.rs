//! `~/.tting/plugins/state.json` — 서버와 CLI 심(`plugin-mcp`)이 같이 읽는다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Paths;

use crate::manifest::{self, Manifest};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PluginState {
    pub version: Option<String>,
    pub enabled: bool,
    pub error: Option<String>,
    pub previous: Option<String>,
    /// 사용자가 동의한 권한 지문 (`Manifest::consent_digest`).
    #[serde(default)]
    pub granted: Option<String>,
    /// 레지스트리에서 빠졌으면 그 사유 (`i18n` · `security` · `missing` …).
    #[serde(default)]
    pub delisted: Option<String>,
    /// 알림으로 알린 새 버전. 같은 버전은 한 번만 알린다.
    #[serde(default)]
    pub told: Option<String>,
    /// 마지막 업데이트가 실패한 까닭 (`AppError::body`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_error: Option<serde_json::Value>,
    /// 범위 · 동작 · `network` 마다 사용자가 정한 상태 (`allow` · `deny` · `screen`). 없으면 `access::default_grant`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub grants: BTreeMap<String, String>,
}

pub type States = BTreeMap<String, PluginState>;

fn file(paths: &Paths) -> PathBuf {
    paths.plugins_dir().join("state.json")
}

/// 읽기만 하는 곳. 없거나 깨졌으면 빈 목록으로 보고 계속한다.
pub fn read(paths: &Paths) -> States {
    lenient(&file(paths))
}

/// 고쳐서 다시 쓸 곳. 깨진 파일을 빈 목록으로 덮어 다른 플러그인 상태를 지우지 않게 오류로 돌려준다.
pub fn read_for_update(paths: &Paths) -> AppResult<States> {
    strict(&file(paths))
}

fn strict<T: DeserializeOwned + Default>(f: &Path) -> AppResult<T> {
    match std::fs::read_to_string(f) {
        Ok(t) => serde_json::from_str(&t)
            .map_err(|e| AppError::internal(format!("{}: {e}", f.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(AppError::internal(format!("{}: {e}", f.display()))),
    }
}

fn lenient<T: DeserializeOwned + Default>(f: &Path) -> T {
    strict(f).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "plugin state unreadable, using empty");
        T::default()
    })
}

pub fn write(paths: &Paths, s: &States) -> AppResult<()> {
    std::fs::create_dir_all(paths.plugins_dir()).map_err(AppError::internal)?;
    let f = file(paths);
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s)?).map_err(AppError::internal)?;
    std::fs::rename(tmp, f).map_err(AppError::internal)
}

/// 보기 자리마다 원래 보기 대신 쓸 보기: `{ "tasks.view": { "window.list": "other.list" } }`.
pub type ViewChoices = BTreeMap<String, BTreeMap<String, String>>;

fn views_file(paths: &Paths) -> PathBuf {
    paths.plugins_dir().join("views.json")
}

pub fn read_views(paths: &Paths) -> ViewChoices {
    lenient(&views_file(paths))
}

pub fn read_views_for_update(paths: &Paths) -> AppResult<ViewChoices> {
    strict(&views_file(paths))
}

pub fn write_views(paths: &Paths, v: &ViewChoices) -> AppResult<()> {
    std::fs::create_dir_all(paths.plugins_dir()).map_err(AppError::internal)?;
    let f = views_file(paths);
    let tmp = f.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(v)?).map_err(AppError::internal)?;
    std::fs::rename(tmp, f).map_err(AppError::internal)
}

pub fn installed_dir(paths: &Paths, id: &str, ver: &str) -> PathBuf {
    paths.plugins_dir().join(id).join(ver)
}

pub fn read_manifest(dir: &Path) -> AppResult<Manifest> {
    let text = std::fs::read_to_string(dir.join("plugin.json")).map_err(|e| {
        AppError::invalid(format!("plugin.json: {e}")).with_key(
            "server.error.plugin_manifest_invalid",
            tting_task_manager_base::vars(&[("reason", &e.to_string())]),
        )
    })?;
    manifest::parse(&text).map_err(|e| {
        AppError::invalid(format!("plugin.json: {e}")).with_key(
            "server.error.plugin_manifest_invalid",
            tting_task_manager_base::vars(&[("reason", &e)]),
        )
    })
}

/// `TTING_TASK_MANAGER_PLUGIN_DEV=/abs/a:/abs/b` 개발 폴더.
pub fn dev_dirs() -> Vec<PathBuf> {
    std::env::var_os("TTING_TASK_MANAGER_PLUGIN_DEV")
        .map(|s| {
            std::env::split_paths(&s)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

/// 그 플러그인을 띄우는 개발 폴더.
pub(crate) fn dev_dir(id: &str) -> Option<(PathBuf, Manifest)> {
    dev_dirs().into_iter().find_map(|d| {
        let m = read_manifest(&d).ok()?;
        (m.id == id).then_some((d, m))
    })
}

/// 지금 쓰는 플러그인 폴더: 개발 폴더 → 설치된 버전.
pub fn current_dir(paths: &Paths, id: &str) -> Option<(PathBuf, Manifest, bool)> {
    if let Some((d, m)) = dev_dir(id) {
        return Some((d, m, true));
    }
    let ver = read(paths).get(id)?.version.clone()?;
    let dir = installed_dir(paths, id, &ver);
    let m = read_manifest(&dir).ok()?;
    Some((dir, m, false))
}

/// 사용자가 고친 스킬 사본을 두는 곳.
pub(crate) fn user_skills_dir(paths: &Paths, id: &str) -> PathBuf {
    paths.user_skills_dir().join("plugins").join(id)
}

/// 키 저장소의 플러그인 비밀 `plugins/<id>/<key>`.
pub(crate) fn secret_ref(id: &str, key: &str) -> String {
    format!("{}{key}", secret_prefix(id))
}

pub(crate) fn secret_prefix(id: &str) -> String {
    format!("plugins/{id}/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_state_is_not_read_for_update() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path(), d.path());
        assert!(read_for_update(&paths).unwrap().is_empty());
        std::fs::create_dir_all(paths.plugins_dir()).unwrap();
        std::fs::write(file(&paths), "{ broken").unwrap();
        assert!(read(&paths).is_empty());
        assert!(read_for_update(&paths).is_err());
        assert!(read_views_for_update(&paths).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(file(&paths)).unwrap(), "{ broken");
    }

    #[test]
    fn fields_it_does_not_know_are_ignored() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path(), d.path());
        std::fs::create_dir_all(paths.plugins_dir()).unwrap();
        std::fs::write(
            file(&paths),
            r#"{"hello": {"version": "0.1.0", "enabled": true, "auto_update": false, "latest": "0.2.0",
                "error": null, "checked_at": "2026-12-23T10:27:52Z", "previous": null, "needs_consent": null}}"#,
        )
        .unwrap();
        let s = read_for_update(&paths).unwrap();
        assert!(s["hello"].enabled);
        assert_eq!(s["hello"].version.as_deref(), Some("0.1.0"));
        write(&paths, &s).unwrap();
        assert_eq!(read(&paths), s);
    }
}
