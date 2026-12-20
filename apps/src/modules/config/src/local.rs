//! 설정 파일에 적지 않는 것을 채운다: 로컬 vault 폴더 · 옛 workspace 의 project.

use std::collections::BTreeSet;
use std::path::Path;

use crate::{Config, Paths, ProjectConfig, VaultConfig};

pub const DEFAULT_VAULT: &str = "default";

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
    pub fn project(&self, name: &str) -> Option<&ProjectConfig> {
        let name = name.trim();
        self.projects.iter().find(|p| p.name == name)
    }

    pub fn project_names(&self) -> Vec<String> {
        self.projects.iter().map(|p| p.name.clone()).collect()
    }

    /// 옛 `workspaces[].projects[]` 를 `projects` 에 더한다. 이름은 [`fold_names`] 가 정한다.
    pub(crate) fn fold_workspaces(&mut self) {
        let mut taken: BTreeSet<String> = self.projects.iter().map(|p| p.name.clone()).collect();
        let pairs: Vec<(String, String)> = self.legacy_projects().collect();
        self.folded = fold_names(pairs, &mut taken);
        for f in self.folded.clone() {
            let Some(p) = self
                .workspaces
                .iter()
                .find(|w| w.name == f.workspace)
                .and_then(|w| w.projects.iter().find(|p| p.name == f.from))
            else {
                continue;
            };
            self.projects.push(ProjectConfig {
                name: f.to,
                ..p.clone()
            });
        }
    }

    /// 옛 설정의 (workspace, project) 를 적힌 차례대로.
    pub fn legacy_projects(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.workspaces.iter().flat_map(|w| {
            w.projects
                .iter()
                .map(move |p| (w.name.clone(), p.name.clone()))
        })
    }
}

/// 옛 workspace 의 project 하나가 받는 새 이름.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedName {
    pub workspace: String,
    pub from: String,
    pub to: String,
}

/// 앞선 것이 이름을 그대로 갖고, 이미 쓰인 이름이면 `{project}-{workspace}`, 그것도 쓰였으면 뒤에 `-2` · `-3` 을 붙인다.
pub fn fold_names(
    pairs: impl IntoIterator<Item = (String, String)>,
    taken: &mut BTreeSet<String>,
) -> Vec<FoldedName> {
    let mut out: Vec<FoldedName> = Vec::new();
    for (ws, p) in pairs {
        if out.iter().any(|f| f.workspace == ws && f.from == p) {
            continue;
        }
        let base = if taken.contains(&p) || !valid_name(&p) {
            format!("{p}-{ws}")
        } else {
            p.clone()
        };
        let base = if valid_name(&base) {
            base
        } else {
            "project".to_string()
        };
        let mut to = base.clone();
        let mut n = 2;
        while taken.contains(&to) {
            to = format!("{base}-{n}");
            n += 1;
        }
        taken.insert(to.clone());
        out.push(FoldedName {
            workspace: ws,
            from: p,
            to,
        });
    }
    out
}

pub const NAME_MAX_CHARS: usize = 64;
const RESERVED_NAMES: [&str; 6] = ["con", "prn", "aux", "nul", "com1", "lpt1"];

/// project 이름은 폴더 이름이 된다: 글자 · 숫자로 시작하고, 글자 · 숫자 · 빈칸 · `-` `_` `.` 만 쓴다.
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

/// project 값. 예전 자료의 `'{workspace}/{project}'` 는 project 이름만 남긴다.
pub fn project_name(s: &str) -> Option<String> {
    let name = s.rsplit('/').next().unwrap_or(s).trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// `projects` 를 통째로 다시 쓰는 편집 (목록 한 칸만 고치는 편집이 없다).
pub fn projects_op(list: &[ProjectConfig]) -> crate::EditOp {
    let value = serde_yaml::to_value(list).unwrap_or(serde_yaml::Value::Null);
    crate::EditOp::set(&["projects"], value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_vaults_and_projects() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path(), d.path());
        let mut cfg = Config::default();
        apply_local_vaults(&mut cfg, &paths);
        assert_eq!(cfg.default_vault(), Some("default"));
        assert!(cfg.projects.is_empty());

        std::fs::create_dir_all(paths.vault_dir("home")).unwrap();
        std::fs::write(
            paths.vault_dir("home").join("index.json"),
            r#"{"title":"Home","personal":true}"#,
        )
        .unwrap();
        let mut cfg = crate::parse(
            "projects:\n  - name: web\n    git: { url: 'https://github.com/acme/web' }\n",
        )
        .unwrap();
        apply_local_vaults(&mut cfg, &paths);
        assert!(cfg.vaults["home"].personal);
        assert!(cfg.project("web").unwrap().git.is_some());
        assert!(cfg.project("none").is_none());
        for ok in ["web", "ads-billing", "광고 정산", "v1.2_api", "Q1 launch"] {
            assert!(valid_name(ok), "{ok}");
        }
        for bad in [
            "", " web", "web ", "web.", "a/b", "..", "a..b", "-x", "con", "a:b", "한\n글",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(!valid_name(&"가".repeat(NAME_MAX_CHARS + 1)));
        let yaml = serde_yaml::to_string(&cfg.projects).unwrap();
        assert!(!yaml.contains("tting: false") && !yaml.contains("branch: null"));
        assert_eq!(cfg.project_names(), vec!["web".to_string()]);
    }

    #[test]
    fn old_workspaces_fold_into_one_project_list() {
        let cfg = crate::parse(
            "workspaces:\n  - name: acme\n    projects:\n      - name: web\n        git: { url: 'https://github.com/acme/web' }\n      - name: api\n  - name: home\n    projects:\n      - name: web\n      - name: notes\n",
        )
        .unwrap();
        assert_eq!(cfg.project_names(), ["web", "api", "web-home", "notes"]);
        assert!(cfg.project("web").unwrap().git.is_some());
        assert!(cfg.project("web-home").unwrap().git.is_none());
        let mut taken: BTreeSet<String> = ["web".to_string(), "web-home".to_string()].into();
        let f = fold_names([("home".into(), "web".into())], &mut taken);
        assert_eq!(f[0].to, "web-home-2");
    }
}
