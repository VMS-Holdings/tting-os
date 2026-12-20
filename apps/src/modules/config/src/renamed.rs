//! 앱 이름이 바뀌기 전에 저장된 값 (TNG-5535): 도구 규칙의 서버 이름과 플러그인 저장소.

use serde_yaml::Value;
use tting_task_manager_base::{AppError, AppResult, legacy};

use crate::{Config, EditOp, Paths, PluginSettings};

/// 플러그인 저장소로 받아 주는 이름들. 우리 저장소가 이름을 바꾸기 전에 서명한 레지스트리와 자산 주소는 옛 이름을 적고 있다.
pub fn plugin_repo_names(repo: &str) -> Vec<String> {
    let ours = PluginSettings::default().repo;
    if [ours.as_str(), legacy::PLUGIN_REPO]
        .iter()
        .any(|n| n.eq_ignore_ascii_case(repo))
    {
        vec![ours, legacy::PLUGIN_REPO.into()]
    } else {
        vec![repo.to_string()]
    }
}

impl Config {
    pub(crate) fn rename_stored(&mut self) -> Vec<EditOp> {
        let mut ops = Vec::new();
        if self.plugins.repo.eq_ignore_ascii_case(legacy::PLUGIN_REPO) {
            self.plugins.repo = PluginSettings::default().repo;
            ops.push(EditOp::set(
                &["plugins", "repo"],
                self.plugins.repo.as_str(),
            ));
        }
        let work = &mut self.work;
        for (area, a) in [
            ("chat", &mut work.chat),
            ("task_chat", &mut work.task_chat),
            ("run", &mut work.run),
        ] {
            for (key, rules) in [("ask", &mut a.ask), ("deny", &mut a.deny)] {
                if rename_rules(rules) {
                    ops.push(EditOp::set(
                        &["work", area, key],
                        Value::from(rules.clone()),
                    ));
                }
            }
        }
        ops
    }
}

fn rename_rules(rules: &mut Vec<String>) -> bool {
    let before = rules.clone();
    for r in rules.iter_mut() {
        if let Some(now) = legacy::tool_rule(r) {
            *r = now;
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    rules.retain(|r| seen.insert(r.clone()));
    *rules != before
}

/// `config.yml` 에 남은 옛 이름을 새 이름으로 고쳐 적는다. 고쳤으면 참. 앱 서버가 켜질 때 한 번 부른다.
pub fn rename_stored_names(paths: &Paths) -> AppResult<bool> {
    let text = match std::fs::read_to_string(paths.config_file()) {
        Ok(t) if !t.trim().is_empty() => t,
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(AppError::internal(format!("config.yml: {e}"))),
    };
    let mut stored: Config =
        serde_yaml::from_str(&text).map_err(|e| AppError::invalid(format!("config.yml: {e}")))?;
    let ops = stored.rename_stored();
    if ops.is_empty() {
        return Ok(false);
    }
    crate::edit_config_file(paths, None, &ops)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old_config() -> String {
        let server = legacy::NAME;
        format!(
            "# 내 설정\nlanguage: ko\nplugins:\n  repo: {repo}\n  channel: stable\nwork:\n  chat:\n    ask:\n      - mcp__{server}__queue_output\n      - Bash\n  run:\n    deny:\n      - mcp__{server}-memory\n      - mcp__linear__create_issue\n",
            repo = legacy::PLUGIN_REPO,
        )
    }

    #[test]
    fn stored_tool_rules_and_plugin_repo_read_as_the_new_names() {
        let c = crate::parse(&old_config()).unwrap();
        assert_eq!(c.plugins.repo, "VMS-Holdings/tting-task-manager-plugin");
        assert_eq!(
            c.work.chat.ask,
            ["mcp__tting-task-manager__queue_output", "Bash"]
        );
        assert_eq!(
            c.work.run.deny,
            [
                "mcp__tting-task-manager-memory",
                "mcp__linear__create_issue"
            ]
        );
    }

    #[test]
    fn the_file_is_rewritten_once_and_keeps_everything_else() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        std::fs::write(paths.config_file(), old_config()).unwrap();

        assert!(rename_stored_names(&paths).unwrap());
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(!text.contains(legacy::NAME), "{text}");
        assert!(text.starts_with("# 내 설정\nlanguage: ko\n"), "{text}");
        assert!(text.contains("mcp__linear__create_issue") && text.contains("channel: stable"));
        let c = crate::load(&paths).unwrap();
        assert_eq!(
            c.work.chat.ask,
            ["mcp__tting-task-manager__queue_output", "Bash"]
        );

        assert!(
            !rename_stored_names(&paths).unwrap(),
            "두 번째에는 고칠 것이 없다"
        );
        assert_eq!(std::fs::read_to_string(paths.config_file()).unwrap(), text);
    }

    #[test]
    fn a_rule_written_under_both_names_is_kept_once() {
        let mut rules = vec![
            format!("mcp__{}", legacy::NAME),
            "mcp__tting-task-manager".to_string(),
        ];
        assert!(rename_rules(&mut rules));
        assert_eq!(rules, ["mcp__tting-task-manager"]);
    }

    #[test]
    fn settings_without_old_names_are_not_touched() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::at(home.path(), home.path());
        assert!(!rename_stored_names(&paths).unwrap());
        std::fs::write(paths.config_file(), "language: en\n").unwrap();
        assert!(!rename_stored_names(&paths).unwrap());
    }

    #[test]
    fn our_plugin_repo_answers_to_both_names_and_others_to_one() {
        assert_eq!(
            plugin_repo_names("vms-holdings/TTING-task-manager-plugin"),
            [
                "VMS-Holdings/tting-task-manager-plugin",
                legacy::PLUGIN_REPO
            ]
        );
        assert_eq!(
            plugin_repo_names(legacy::PLUGIN_REPO),
            plugin_repo_names("VMS-Holdings/tting-task-manager-plugin")
        );
        assert_eq!(plugin_repo_names("acme/plugins"), ["acme/plugins"]);
    }
}
