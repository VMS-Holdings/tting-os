//! 승인 카드를 띄울 앱 MCP 도구 호출. 나머지는 곧바로 허락한다.

use serde_json::Value;

use crate::claude::APP_SERVER;

/// (도구, 고르는 인자, 카드를 띄우는 값). 인자가 비면 늘 띄운다.
type Rule = (&'static str, &'static str, &'static [&'static str]);

/// 결과 반영. Run 은 스스로 끝까지 하므로 대화방에서만 띄운다.
const IN_CHATS: [Rule; 6] = [
    ("queue_output", "", &[]),
    ("review_knowledge", "", &[]),
    ("resolve_conflict", "", &[]),
    ("report", "kind", &["done"]),
    ("decide", "action", &["done"]),
    (IMPORT, "", &[]),
];

/// 되돌릴 수 없거나, 돈이 들거나, 앞으로 혼자 돌 일을 만들거나, 카드를 대신 누른다. Run 에서도 띄운다.
const EVERYWHERE: [Rule; 11] = [
    ("manage_task", "action", &["delete", "merge"]),
    ("edit_note", "action", &["purge", "empty_trash"]),
    ("edit_folder", "action", &["delete"]),
    ("edit_file", "action", &["remove"]),
    (
        "edit_workspace",
        "action",
        &["rename", "delete", "rename_project", "delete_project"],
    ),
    ("edit_vault", "action", &["delete"]),
    ("edit_automation", "", &[]),
    ("work_chat_control", "action", &["delete", "approve"]),
    ("work_run_control", "action", &["approve"]),
    ("run_market_item", "", &[]),
    (CALL, "", &[]),
];

const IMPORT: &str = "import_data";
const CALL: &str = "work_call";

/// `work_call` 로 불러도 카드를 띄우지 않는 RPC: 읽기만 한다. 여기 없는 것은 모두 띄운다.
pub const CALL_READS: [&str; 101] = [
    "accounts.catalog",
    "accounts.list",
    "agents.overview",
    "agents.today",
    "agents.work",
    "app.agenda",
    "app.connections",
    "app.find",
    "app.item",
    "app.live",
    "app.made_from",
    "app.memos",
    "app.my_turn",
    "app.notes",
    "app.people",
    "app.scrum",
    "app.search",
    "app.setup",
    "app.tasks",
    "app.timeline",
    "app.today",
    "assistant.get",
    "calendar.events",
    "calendar.list",
    "chat.file",
    "chat.file_data",
    "chat.file_path",
    "chat.files",
    "chat.messages",
    "chat.processes",
    "chat.room",
    "chat.rooms",
    "chat.topics",
    "chat.trace",
    "data.info",
    "files.image",
    "files.list",
    "files.path",
    "folders.tree",
    "jobs.history",
    "jobs.list",
    "knowledge.check_duplicate",
    "knowledge.graph",
    "knowledge.health",
    "knowledge.node",
    "knowledge.pending",
    "knowledge.proposals",
    "knowledge.search",
    "lab.get",
    "lab.list",
    "local_app.status",
    "mail.accounts",
    "mail.list",
    "mail.read",
    "mail.received",
    "market.detail",
    "market.home",
    "market.runs",
    "market.search",
    "memory.collecting",
    "memory.connections",
    "memory.events",
    "memory.mail",
    "memory.mails",
    "memory.status",
    "memory.subscriptions",
    "note.activity",
    "note.get",
    "note.image",
    "note.trash",
    "note.tree",
    "notices.list",
    "outputs.list",
    "plugins.about",
    "plugins.about_image",
    "plugins.catalog",
    "plugins.list",
    "plugins.permissions",
    "plugins.views",
    "preview.comments",
    "preview.file",
    "preview.get",
    "preview.list",
    "preview.path",
    "projects.list",
    "runs.get",
    "runs.list",
    "runs.live",
    "schedules.list",
    "settings.get",
    "settings.loops",
    "skillhub.events",
    "skillhub.overview",
    "skillhub.usage",
    "skills.get",
    "skills.list",
    "task_mcp.list",
    "task_mcp.received",
    "vault.list",
    "watch.list",
    "workspaces.list",
];

/// 엔진이 물어보게 할 도구 이름. 카드를 띄울지는 그때 [`needs_card`] 가 정한다.
pub(crate) fn ask_rules() -> Vec<String> {
    IN_CHATS
        .iter()
        .chain(&EVERYWHERE)
        .map(|(t, ..)| format!("mcp__{APP_SERVER}__{t}"))
        .collect()
}

pub(crate) fn needs_card(in_chat: bool, tool: &str, input: &Value) -> bool {
    let Some(name) = tool
        .strip_prefix("mcp__")
        .and_then(|t| t.strip_prefix(APP_SERVER))
        .and_then(|t| t.strip_prefix("__"))
    else {
        return false;
    };
    let text = |k: &str| input.get(k).and_then(Value::as_str);
    let hit = |rules: &[Rule]| {
        rules.iter().any(|(t, key, values)| {
            *t == name && (key.is_empty() || text(key).is_some_and(|v| values.contains(&v)))
        })
    };
    match name {
        CALL => !text("method").is_some_and(|m| CALL_READS.contains(&m)),
        IMPORT => in_chat && input.get("dry_run") != Some(&Value::Bool(true)),
        _ => hit(&EVERYWHERE) || (in_chat && hit(&IN_CHATS)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chat(tool: &str, input: Value) -> bool {
        needs_card(true, &format!("mcp__{APP_SERVER}__{tool}"), &input)
    }

    fn run(tool: &str, input: Value) -> bool {
        needs_card(false, &format!("mcp__{APP_SERVER}__{tool}"), &input)
    }

    #[test]
    fn applying_results_asks_in_chats_but_not_in_runs() {
        for (tool, input, asks) in [
            ("queue_output", json!({}), true),
            ("report", json!({"kind": "done"}), true),
            ("report", json!({"kind": "progress"}), false),
            ("decide", json!({"action": "done"}), true),
            ("decide", json!({"action": "tomorrow"}), false),
            ("import_data", json!({"path": "/a"}), true),
            ("import_data", json!({"path": "/a", "dry_run": true}), false),
        ] {
            assert_eq!(chat(tool, input.clone()), asks, "{tool} {input}");
            assert!(!run(tool, input.clone()), "{tool} {input}");
        }
        assert!(!needs_card(true, "Bash", &json!({})));
        assert!(!needs_card(
            true,
            "mcp__tting-task-manager-memory__work_call",
            &json!({})
        ));
    }

    #[test]
    fn what_cannot_be_undone_asks_everywhere() {
        for (tool, input, asks) in [
            ("manage_task", json!({"action": "delete"}), true),
            ("manage_task", json!({"action": "undo"}), false),
            ("edit_note", json!({"action": "empty_trash"}), true),
            ("edit_note", json!({"action": "delete"}), false),
            (
                "edit_automation",
                json!({"action": "save", "kind": "run"}),
                true,
            ),
            ("run_market_item", json!({"confirm": true}), true),
            ("work_run_control", json!({"action": "approve"}), true),
            ("work_run_control", json!({"action": "stop"}), false),
            ("work_call", json!({"method": "app.item"}), false),
            ("work_call", json!({"method": "app.delete"}), true),
            ("work_call", json!({"method": "note.empty_trash"}), true),
            ("work_call", json!({}), true),
        ] {
            assert_eq!(chat(tool, input.clone()), asks, "{tool} {input}");
            assert_eq!(run(tool, input.clone()), asks, "{tool} {input}");
        }
    }
}
