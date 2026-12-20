//! 앱 이름이 바뀌기 전의 이름들 (TNG-5535). 깔려 있는 앱이 남긴 자료 · 등록 · 저장된 값을 새 이름으로 옮길 때만 쓴다.

const NOW: &str = "tting-task-manager";

pub const APP_ID: &str = "ai.tting.os"; // keep-legacy-name
pub const NAME: &str = "tting-os"; // keep-legacy-name
/// 0.1.49 부터의 앱 이름 (앱 묶음 · 로그인 항목). 그 전에는 `NAME` 이었다.
pub const PRODUCT: &str = "ttingOS"; // keep-legacy-name
pub const ENV_PREFIX: &str = "TTING_OS_"; // keep-legacy-name
pub const APP_REPO: &str = "VMS-Holdings/tting-os"; // keep-legacy-name
pub const PLUGIN_REPO: &str = "VMS-Holdings/tting-os-plugin"; // keep-legacy-name
pub const DATA_FORMAT: &str = "tting-os-data"; // keep-legacy-name
pub const SECRETS_METHOD: &str = "tting_os/secrets"; // keep-legacy-name

/// 앱이 띄우던 MCP 서버 이름(앱 · memory · work · connect)의 새 이름. 플러그인 MCP 처럼 사용자가 등록한 이름은 그대로 둔다.
pub fn server_name(old: &str) -> Option<String> {
    let tail = old.strip_prefix(NAME)?;
    matches!(tail, "" | "-memory" | "-work" | "-connect").then(|| format!("{NOW}{tail}"))
}

pub fn tool_rule(old: &str) -> Option<String> {
    let rest = old.strip_prefix("mcp__")?;
    let (server, tool) = match rest.split_once("__") {
        Some((s, t)) => (s, Some(t)),
        None => (rest, None),
    };
    let server = server_name(server)?;
    Some(match tool {
        Some(t) => format!("mcp__{server}__{t}"),
        None => format!("mcp__{server}"),
    })
}

pub fn env_name(now: &str) -> Option<String> {
    let tail = now.strip_prefix("TTING_TASK_MANAGER_")?;
    Some(format!("{ENV_PREFIX}{tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apps_own_servers_get_the_new_name() {
        let renamed = |s: &str| server_name(s);
        assert_eq!(renamed(NAME).as_deref(), Some("tting-task-manager"));
        assert_eq!(
            renamed(&format!("{NAME}-connect")).as_deref(),
            Some("tting-task-manager-connect")
        );
        assert_eq!(
            renamed(&format!("{NAME}-memory")).as_deref(),
            Some("tting-task-manager-memory")
        );
        assert_eq!(renamed(&format!("{NAME}-hello")), None);
        assert_eq!(renamed("tting-task-manager"), None);
        assert_eq!(renamed("linear"), None);
    }

    #[test]
    fn tool_rules_keep_the_tool_and_change_the_server() {
        assert_eq!(
            tool_rule(&format!("mcp__{NAME}__queue_output")).as_deref(),
            Some("mcp__tting-task-manager__queue_output")
        );
        assert_eq!(
            tool_rule(&format!("mcp__{NAME}")).as_deref(),
            Some("mcp__tting-task-manager")
        );
        assert_eq!(
            tool_rule(&format!("mcp__{NAME}-memory__search")).as_deref(),
            Some("mcp__tting-task-manager-memory__search")
        );
        for other in [
            "Bash",
            "mcp__linear__list",
            "mcp__tting-task-manager__report",
        ] {
            assert_eq!(tool_rule(other), None, "{other}");
        }
    }

    #[test]
    fn plugin_variables_have_an_old_twin() {
        assert_eq!(
            env_name("TTING_TASK_MANAGER_PLUGIN_DB"),
            Some(format!("{ENV_PREFIX}PLUGIN_DB"))
        );
        assert_eq!(env_name("PATH"), None);
    }
}
