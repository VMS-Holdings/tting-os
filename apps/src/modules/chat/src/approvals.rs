//! 승인 카드를 띄울 앱 MCP 도구 호출. 나머지는 곧바로 허락한다.

use serde_json::Value;
use tting_task_manager_runtime::{Ask, PluginServer, plugin_tool};

use crate::claude::APP_SERVER;

/// (도구, 고르는 인자, 카드를 띄우는 값). 인자가 비면 늘 띄운다.
type Rule = (&'static str, &'static str, &'static [&'static str]);

/// 바깥으로 보내기와 데이터 가져오기. Run 은 스스로 끝까지 하므로 대화방에서만 띄운다.
const IN_CHATS: [Rule; 2] = [("queue_output", "", &[]), (IMPORT, "", &[])];

/// 되돌릴 수 없거나, 돈이 들거나, 앞으로 혼자 돌 일을 만들거나, 카드를 대신 누른다. Run 에서도 띄운다.
const EVERYWHERE: [Rule; 11] = [
    ("manage_task", "action", &["delete", "merge", "delete_run"]),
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
    ("work_run_control", "action", &["approve", "delete"]),
    ("run_market_item", "", &[]),
    (CALL, "", &[]),
];

const IMPORT: &str = "import_data";
const CALL: &str = "work_call";

/// `work_call` 로 불러도 카드를 띄우지 않는 RPC: 읽기만 한다. 여기 없는 것은 모두 띄운다.
pub const CALL_READS: [&str; 104] = [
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
    "plugins.changes",
    "plugins.list",
    "plugins.permissions",
    "plugins.views",
    "preview.comments",
    "preview.file",
    "preview.get",
    "preview.list",
    "preview.path",
    "projects.list",
    "role_skills.get",
    "role_skills.list",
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

/// 플러그인이 승인을 받겠다고 선언한 도구.
pub(crate) fn plugin_ask_rules(plugins: &[PluginServer]) -> Vec<String> {
    let of = |p: &PluginServer| {
        let asks = p.tools.iter().filter(|t| t.ask != Ask::Never);
        asks.map(|t| p.tool_name(&t.name)).collect::<Vec<_>>()
    };
    plugins.iter().flat_map(of).collect()
}

/// 플러그인 도구가 이 인자로 부를 때 승인을 받는지. 대화와 Run 이 같다.
pub(crate) fn plugin_needs_card(plugins: &[PluginServer], tool: &str, input: &Value) -> bool {
    let Some((id, name)) = plugin_tool(tool) else {
        return false;
    };
    plugins
        .iter()
        .filter(|p| p.id == id)
        .flat_map(|p| &p.tools)
        .any(|t| t.name == name && t.ask.wants(input))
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
    use proptest::prelude::*;
    use serde_json::json;

    fn full(tool: &str) -> String {
        format!("mcp__{APP_SERVER}__{tool}")
    }

    fn chat(tool: &str, input: Value) -> bool {
        needs_card(true, &full(tool), &input)
    }

    fn run(tool: &str, input: Value) -> bool {
        needs_card(false, &full(tool), &input)
    }

    const FREE: [&str; 4] = ["review_knowledge", "resolve_conflict", "report", "decide"];

    const KEYS: [&str; 5] = ["action", "kind", "verdict", "resolution", "method"];

    fn any_tool() -> impl Strategy<Value = &'static str> {
        let ruled = IN_CHATS.iter().chain(&EVERYWHERE).map(|(t, ..)| *t);
        prop::sample::select(ruled.chain(FREE).chain(["capture"]).collect::<Vec<_>>())
    }

    fn any_input() -> impl Strategy<Value = Value> {
        let ruled = EVERYWHERE.iter().flat_map(|(.., v)| *v).copied();
        let words: Vec<&str> = ruled
            .chain([
                "done",
                "confirm",
                "keep_a",
                "undo",
                "app.item",
                "app.delete",
            ])
            .collect();
        let word = prop::sample::select(words).prop_map(|w| json!(w));
        let args = prop::collection::btree_map(prop::sample::select(&KEYS), word, 0..5);
        (args, prop::option::of(any::<bool>())).prop_map(|(args, dry)| {
            let mut v = json!(args);
            if let Some(d) = dry {
                v["dry_run"] = json!(d);
            }
            v
        })
    }

    proptest! {
        /// 앱 안의 결과 반영은 무엇을 넣어도 묻지 않는다.
        #[test]
        fn free_tools_never_ask(tool in prop::sample::select(&FREE), input in any_input(), in_chat: bool) {
            prop_assert!(!needs_card(in_chat, &full(tool), &input));
        }

        /// Run 에서 묻는 것은 대화에서도 묻고, 묻는 것은 엔진에 준 목록에 있으며, 다시 봐도 같다.
        #[test]
        fn cards_agree_with_the_engine_list(tool in any_tool(), input in any_input()) {
            let (c, r) = (chat(tool, input.clone()), run(tool, input.clone()));
            prop_assert!(!r || c);
            prop_assert!(!c || ask_rules().contains(&full(tool)));
            prop_assert_eq!((c, r), (chat(tool, input.clone()), run(tool, input)));
        }
    }

    /// 왕복: 엔진에 준 이름은 모두 이 앱의 도구로 되읽혀 카드가 뜨는 입력이 있다.
    #[test]
    fn every_listed_tool_can_ask() {
        for (tool, key, values) in IN_CHATS.iter().chain(&EVERYWHERE) {
            let input = values.first().map_or(json!({}), |v| json!({ *key: v }));
            assert!(ask_rules().contains(&full(tool)));
            assert!(chat(tool, input), "{tool}");
        }
    }

    #[test]
    fn applying_results_inside_the_app_never_asks() {
        for (tool, input) in [
            ("review_knowledge", json!({"verdict": "confirm"})),
            ("review_knowledge", json!({"verdict": "reject"})),
            ("review_knowledge", json!({"verdict": "pin"})),
            ("resolve_conflict", json!({"resolution": "keep_a"})),
            ("resolve_conflict", json!({"resolution": "dismiss"})),
            ("report", json!({"kind": "done"})),
            ("report", json!({"kind": "progress"})),
            ("decide", json!({"action": "done"})),
            ("decide", json!({"action": "tomorrow"})),
        ] {
            assert!(!chat(tool, input.clone()), "{tool} {input}");
            assert!(!run(tool, input.clone()), "{tool} {input}");
            assert!(!ask_rules().contains(&full(tool)), "{tool}");
        }
    }

    #[test]
    fn sending_out_and_importing_ask_in_chats_but_not_in_runs() {
        for (tool, input, asks) in [
            ("queue_output", json!({}), true),
            ("import_data", json!({"path": "/a"}), true),
            ("import_data", json!({"path": "/a", "dry_run": false}), true),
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
            ("manage_task", json!({"action": "delete_run"}), true),
            ("manage_task", json!({"action": "undelete_run"}), false),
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
            ("work_run_control", json!({"action": "delete"}), true),
            ("work_run_control", json!({"action": "undelete"}), false),
            ("work_call", json!({"method": "runs.delete"}), true),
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
