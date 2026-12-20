//! 설정 파일에 적지 않는 것을 채운다: 로컬 vault 폴더 · 기본 workspace.

use std::path::Path;

use crate::{Config, Paths, ProjectConfig, VaultConfig, WorkspaceConfig};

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

    /// 0.1.69 의 `projects[]` 를 `default` workspace 에 더한다(이름이 같은 것은 건너뛴다).
    pub(crate) fn unfold_projects(&mut self) {
        if self.projects.is_empty() {
            return;
        }
        let at = match self
            .workspaces
            .iter()
            .position(|w| w.name == DEFAULT_WORKSPACE)
        {
            Some(i) => i,
            None => {
                self.workspaces.push(WorkspaceConfig {
                    name: DEFAULT_WORKSPACE.into(),
                    projects: vec![],
                });
                self.workspaces.len() - 1
            }
        };
        let w = &mut self.workspaces[at];
        for p in &self.projects {
            if !w.projects.iter().any(|x| x.name == p.name) {
                w.projects.push(p.clone());
            }
        }
    }

    pub fn workspace(&self, name: &str) -> Option<&WorkspaceConfig> {
        self.workspaces.iter().find(|w| w.name == name)
    }

    pub fn project(&self, project_ref: &str) -> Option<(&WorkspaceConfig, &ProjectConfig)> {
        let (ws, p) = split_project_ref(project_ref)?;
        let w = self.workspace(ws)?;
        w.projects.iter().find(|x| x.name == p).map(|x| (w, x))
    }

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

pub const NAME_MAX_CHARS: usize = 64;
const RESERVED_NAMES: [&str; 6] = ["con", "prn", "aux", "nul", "com1", "lpt1"];

/// workspace · project 이름은 폴더 이름이 된다: 글자 · 숫자로 시작하고, 글자 · 숫자 · 빈칸 · `-` `_` `.` 만 쓴다.
pub fn valid_name(name: &str) -> bool {
    let n = name.chars().count();
    let ok = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
    (1..=NAME_MAX_CHARS).contains(&n)
        && name.chars().next().is_some_and(char::is_alphanumeric)
        && name.chars().all(ok)
        && !name.ends_with([' ', '.'])
        && !name.contains("..")
        && !RESERVED_NAMES.contains(&name.to_lowercase().as_str())
}

/// `workspaces` 를 통째로 다시 쓰는 편집 (목록 한 칸만 고치는 편집이 없다).
pub fn workspaces_op(list: &[WorkspaceConfig]) -> crate::EditOp {
    let value = serde_yaml::to_value(list).unwrap_or(serde_yaml::Value::Null);
    crate::EditOp::set(&["workspaces"], value)
}

/// `folders` 를 통째로 다시 쓰는 편집.
pub fn folders_op(list: &[crate::DiskFolder]) -> crate::EditOp {
    let value = serde_yaml::to_value(list).unwrap_or(serde_yaml::Value::Null);
    crate::EditOp::set(&["folders"], value)
}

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
        for ok in ["web", "ads-billing", "광고 정산", "v1.2_api", "Q1 launch"] {
            assert!(valid_name(ok), "{ok}");
        }
        for bad in [
            "", " web", "web ", "web.", "a/b", "..", "a..b", "-x", "con", "a:b", "한\n글",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(!valid_name(&"가".repeat(NAME_MAX_CHARS + 1)));
        let yaml = serde_yaml::to_string(&cfg.workspaces).unwrap();
        assert!(!yaml.contains("tting: false") && !yaml.contains("branch: null"));
        assert_eq!(cfg.project_refs(), vec!["acme/web".to_string()]);
    }

    #[test]
    fn projects_written_by_0_1_69_go_back_into_the_default_workspace() {
        let cfg = crate::parse(
            "projects:\n  - name: web\n    git: { url: 'https://github.com/acme/web' }\n  - name: notes\n",
        )
        .unwrap();
        assert_eq!(cfg.default_workspace(), "default");
        assert!(cfg.project("default/web").unwrap().1.git.is_some());
        assert!(cfg.project("default/notes").is_some());
        assert_eq!(cfg.project_refs(), ["default/web", "default/notes"]);
    }
}
