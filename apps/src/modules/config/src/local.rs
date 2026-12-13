//! 설정 파일에 적지 않는 것을 채운다: 로컬 vault 폴더 (b03 §1-2) · 기본 workspace (b01 §1-1).

use std::path::Path;

use crate::{Config, Paths, ProjectConfig, VaultConfig, WorkspaceConfig};

/// 첫 실행에 만드는 기본 vault 이름.
pub const DEFAULT_VAULT: &str = "default";
/// workspace 가 하나도 없을 때 할 일이 들어가는 workspace.
pub const DEFAULT_WORKSPACE: &str = "default";

/// `~/.tting/vault/*` 폴더를 vault 로 더한다. 속성(title · default · personal)은 그 폴더의 `index.json` 에서 읽고,
/// `config.yml` 에 같은 이름이 있으면 설정이 앞선다. vault 가 하나도 없으면 `default` 를 둔다.
pub fn apply_local_vaults(cfg: &mut Config, paths: &Paths) {
    let root = paths.vault_root();
    if let Ok(rd) = std::fs::read_dir(&root) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.path().is_dir() || cfg.vaults.contains_key(&name) {
                continue;
            }
            cfg.vaults.insert(name, read_index(&e.path()));
        }
    }
    if cfg.vaults.is_empty() {
        cfg.vaults.insert(
            DEFAULT_VAULT.into(),
            VaultConfig {
                default: true,
                ..VaultConfig::default()
            },
        );
    }
}

fn read_index(dir: &Path) -> VaultConfig {
    let v: serde_json::Value = std::fs::read_to_string(dir.join("index.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    VaultConfig {
        title: v["title"].as_str().map(str::to_string),
        default: v["default"].as_bool().unwrap_or(false),
        personal: v["personal"].as_bool().unwrap_or(false),
        ..VaultConfig::default()
    }
}

impl Config {
    /// 할 일 RPC 가 workspace 를 받지 않았을 때 쓰는 이름: 첫 workspace, 없으면 `default`.
    pub fn default_workspace(&self) -> &str {
        self.workspaces
            .iter()
            .map(|w| w.name.trim())
            .find(|n| !n.is_empty())
            .unwrap_or(DEFAULT_WORKSPACE)
    }

    pub fn workspace(&self, name: &str) -> Option<&WorkspaceConfig> {
        self.workspaces.iter().find(|w| w.name == name)
    }

    /// `'{workspace}/{project}'` 로 project 를 찾는다 (09 B1).
    pub fn project(&self, project_ref: &str) -> Option<(&WorkspaceConfig, &ProjectConfig)> {
        let (ws, p) = split_project_ref(project_ref)?;
        let w = self.workspace(ws)?;
        w.projects.iter().find(|x| x.name == p).map(|x| (w, x))
    }

    /// 모든 project 의 `'{workspace}/{project}'`.
    pub fn project_refs(&self) -> Vec<String> {
        self.workspaces
            .iter()
            .flat_map(|w| {
                w.projects
                    .iter()
                    .map(move |p| format!("{}/{}", w.name, p.name))
            })
            .collect()
    }
}

/// `'{workspace}/{project}'` → `(workspace, project)`.
pub fn split_project_ref(r: &str) -> Option<(&str, &str)> {
    let (ws, p) = r.trim().split_once('/')?;
    (!ws.is_empty() && !p.is_empty() && !p.contains('/')).then_some((ws, p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_vaults_and_default_workspace() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path(), d.path());
        let mut cfg = Config::default();
        apply_local_vaults(&mut cfg, &paths);
        assert_eq!(cfg.default_vault(), Some("default"));
        assert_eq!(cfg.default_workspace(), "default");

        std::fs::create_dir_all(paths.vault_dir("home")).unwrap();
        std::fs::write(
            paths.vault_dir("home").join("index.json"),
            r#"{"title":"Home","personal":true}"#,
        )
        .unwrap();
        let mut cfg: Config = serde_yaml::from_str(
            "workspaces:\n  - name: acme\n    projects:\n      - name: web\n        git: { url: 'https://github.com/acme/web' }\n",
        )
        .unwrap();
        apply_local_vaults(&mut cfg, &paths);
        assert!(cfg.vaults["home"].personal);
        assert_eq!(cfg.default_workspace(), "acme");
        assert!(cfg.project("acme/web").unwrap().1.git.is_some());
        assert!(cfg.project("acme/none").is_none());
        assert!(split_project_ref("web").is_none());
        assert_eq!(cfg.project_refs(), vec!["acme/web".to_string()]);
    }
}
