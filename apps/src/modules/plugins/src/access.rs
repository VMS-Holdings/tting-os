//! 플러그인이 부르는 앱 RPC(`host.call`)의 범위 · 승인 상태 · 사람이 누르는 동작.

use std::collections::BTreeMap;

use serde::Serialize;

/// 범위 → 그 범위로 부를 수 있는 앱 RPC. 여기에 없는 RPC(설정 · 비밀 · 계정 · 플러그인)는 열지 않는다.
const SCOPES: [(&str, &[&str]); 15] = [
    (
        "tasks:read",
        &[
            "workspaces.list",
            "projects.list",
            "app.tasks",
            "app.item",
            "app.today",
            "app.search",
            "app.scrum",
            "app.memos",
            "app.notes",
            "folders.tree",
            "app.made_from",
        ],
    ),
    (
        "tasks:write",
        &[
            "app.capture",
            "app.to_task",
            "app.tidy",
            "app.update",
            "app.move",
            "app.decide",
            "app.undo",
            "app.merge",
            "app.scrum_save",
            "app.setup_close",
            "folders.create",
            "folders.update",
            "folders.move",
            "folders.archive",
            "folders.delete",
            "folders.place",
            "folders.restore_task",
            "folders.cell",
            "folders.kind_create",
            "task_mcp.decide",
        ],
    ),
    ("today:read", &["app.my_turn", "app.agenda", "app.setup"]),
    ("runs:read", &["runs.list", "runs.live", "runs.place"]),
    ("chat:read", &["chat.rooms", "chat.room", "chat.messages"]),
    (
        "chat:write",
        &[
            "chat.create",
            "chat.stop",
            "chat.set_model",
            "chat.set_done",
        ],
    ),
    (
        "notes:read",
        &[
            "note.tree",
            "note.get",
            "note.trash",
            "note.image",
            "note.activity",
        ],
    ),
    (
        "notes:write",
        &[
            "note.create",
            "note.save",
            "note.move",
            "note.delete",
            "note.restore",
            "note.add_image",
        ],
    ),
    (
        "memory:read",
        &[
            "knowledge.search",
            "knowledge.graph",
            "knowledge.node",
            "knowledge.health",
            "knowledge.pending",
            "knowledge.check_duplicate",
            "knowledge.judge_duplicate",
            "task_mcp.received",
        ],
    ),
    (
        "memory:write",
        &["knowledge.review", "knowledge.resolve", "knowledge.refresh"],
    ),
    (
        "people:read",
        &["app.people", "app.timeline", "app.connections"],
    ),
    ("people:write", &["app.person_group", "app.person_id"]),
    ("models:read", &["agents.overview", "agents.work"]),
    (
        "automations:read",
        &[
            "schedules.list",
            "watch.list",
            "jobs.list",
            "jobs.history",
            "settings.loops",
        ],
    ),
    (
        "automations:write",
        &[
            "schedules.delete",
            "watch.add",
            "watch.set",
            "watch.check_now",
            "jobs.delete",
        ],
    ),
];

/// 사람이 눌러야 하는 동작. 화면(iframe)에서 시작된 요청만 통과한다 (b01 §1-2).
pub const ACTIONS: [&str; 12] = [
    "app.finish",
    "app.delete",
    "runs.start",
    "outputs.release",
    "chat.send",
    "note.purge",
    "note.empty_trash",
    "schedules.save",
    "jobs.save",
    "jobs.run_now",
    "runs.start_many",
    "settings.set_loop",
];

/// 설치만으로는 열리지 않고 처음 쓸 때 사용자가 승인하는 범위.
const ASK_FIRST: [&str; 2] = ["memory:read", "memory:write"];

pub const NETWORK: &str = "network";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Grant {
    Allow,
    Deny,
    /// 사람이 누르는 동작: 화면에서 시작된 요청만.
    Screen,
    /// 아직 묻지 않음.
    Ask,
}

impl Grant {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            "screen" => Some(Self::Screen),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Screen,
    Process,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask(&'static str),
    Deny(String),
}

pub fn is_known(name: &str) -> bool {
    SCOPES.iter().any(|(s, _)| *s == name) || ACTIONS.contains(&name)
}

pub fn scope_of(method: &str) -> Option<&'static str> {
    if let Some(a) = ACTIONS.iter().find(|a| **a == method) {
        return Some(a);
    }
    SCOPES
        .iter()
        .find(|(_, ms)| ms.contains(&method))
        .map(|(s, _)| *s)
}

/// 사용자가 아무것도 정하지 않았을 때의 상태.
pub fn default_grant(scope: &str) -> Grant {
    if ACTIONS.contains(&scope) {
        Grant::Screen
    } else if ASK_FIRST.contains(&scope) {
        Grant::Ask
    } else {
        Grant::Allow
    }
}

pub fn grant_of(grants: &BTreeMap<String, String>, scope: &str) -> Grant {
    grants
        .get(scope)
        .and_then(|g| Grant::parse(g))
        .unwrap_or_else(|| default_grant(scope))
}

/// 고를 수 있는 상태. 사람이 누르는 동작은 `allow` 가 없다.
pub fn choices(scope: &str) -> &'static [&'static str] {
    if ACTIONS.contains(&scope) {
        &["screen", "deny"]
    } else {
        &["allow", "deny"]
    }
}

pub fn decide(
    declared: &[String],
    grants: &BTreeMap<String, String>,
    method: &str,
    origin: Origin,
) -> Decision {
    let Some(scope) = scope_of(method) else {
        return Decision::Deny(format!("{method} is not open to plugins"));
    };
    if !declared.iter().any(|d| d == scope) {
        return Decision::Deny(format!("{scope} is not in permissions.app"));
    }
    match (grant_of(grants, scope), origin) {
        (Grant::Deny, _) => Decision::Deny(format!("{scope} is turned off")),
        (Grant::Ask, _) => Decision::Ask(scope),
        (Grant::Screen, Origin::Process) => {
            Decision::Deny(format!("{scope} needs a person on the screen"))
        }
        (Grant::Screen | Grant::Allow, _) => Decision::Allow,
    }
}

/// 서버 이벤트를 받을 수 있는 범위. `None` 이면 플러그인에 보내지 않는다.
pub fn event_scope(kind: &str, changed_scope: Option<&str>) -> Option<&'static str> {
    match (kind, changed_scope) {
        ("changed", Some("tasks" | "projects" | "memos" | "scrum" | "folders")) => {
            Some("tasks:read")
        }
        ("changed", Some("outputs" | "accounts" | "notices")) => Some("today:read"),
        ("changed", Some("runs")) | ("run", _) => Some("runs:read"),
        ("changed", Some("note" | "notes")) => Some("notes:read"),
        ("changed", Some("chat")) | ("chat", _) => Some("chat:read"),
        ("changed", Some("people")) => Some("people:read"),
        ("changed", Some("knowledge")) => Some("memory:read"),
        ("changed", Some("agents" | "settings" | "skills")) => Some("models:read"),
        ("changed", Some("schedules" | "watch" | "jobs")) => Some("automations:read"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> Vec<String> {
        ["tasks:read", "tasks:write", "memory:read", "app.finish"]
            .map(String::from)
            .to_vec()
    }

    #[test]
    fn scopes_and_origins() {
        let none = BTreeMap::new();
        let d = |m: &str, o| decide(&declared(), &none, m, o);
        assert_eq!(d("app.tasks", Origin::Process), Decision::Allow);
        assert_eq!(d("app.move", Origin::Process), Decision::Allow);
        assert!(matches!(
            d("settings.get", Origin::Screen),
            Decision::Deny(_)
        ));
        assert!(matches!(
            d("plugins.remove", Origin::Screen),
            Decision::Deny(_)
        ));
        assert!(
            matches!(d("runs.list", Origin::Screen), Decision::Deny(_)),
            "선언하지 않은 범위"
        );
        assert_eq!(d("app.finish", Origin::Screen), Decision::Allow);
        assert!(matches!(
            d("app.finish", Origin::Process),
            Decision::Deny(_)
        ));
        assert!(matches!(d("app.delete", Origin::Screen), Decision::Deny(_)));
        assert_eq!(
            d("knowledge.search", Origin::Process),
            Decision::Ask("memory:read")
        );
    }

    /// 할 일 · 대화에 붙인 파일을 읽는 길은 어느 범위로도 열지 않는다
    #[test]
    fn attached_files_are_never_open_to_plugins() {
        for m in [
            "files.put",
            "files.attach",
            "files.list",
            "files.image",
            "files.path",
            "files.remove",
        ] {
            assert_eq!(scope_of(m), None, "{m}");
        }
    }

    /// Run 을 움직이거나 지우는 RPC 는 사람이 누른 화면에서 와도 플러그인에 열지 않는다
    #[test]
    fn runs_are_never_changed_by_plugins() {
        for m in ["runs.delete", "runs.undelete", "runs.discard", "runs.stop"] {
            assert_eq!(scope_of(m), None, "{m}");
            let d = decide(&declared(), &BTreeMap::new(), m, Origin::Screen);
            assert!(matches!(d, Decision::Deny(_)), "{m}");
        }
    }

    /// 에이전트 폴더에 쓰는 「스킬」 화면 RPC 는 어느 범위로도 열지 않는다
    #[test]
    fn skillhub_is_never_open_to_plugins() {
        for m in [
            "skillhub.overview",
            "skillhub.skill",
            "skillhub.mcp",
            "skillhub.rescan",
            "skillhub.save",
            "skillhub.install",
            "skillhub.uninstall",
            "skillhub.delete",
            "skillhub.review",
            "skillhub.reveal",
            "role_skills.read",
            "role_skills.save",
            "role_skills.create",
            "role_skills.import",
            "role_skills.delete",
        ] {
            assert_eq!(scope_of(m), None, "{m}");
            let d = decide(&declared(), &BTreeMap::new(), m, Origin::Screen);
            assert!(matches!(d, Decision::Deny(_)), "{m}");
        }
        assert_eq!(event_scope("changed", Some("skillhub")), None);
    }

    #[test]
    fn user_choices_win() {
        let mut g = BTreeMap::new();
        g.insert("memory:read".to_string(), "allow".to_string());
        g.insert("tasks:write".to_string(), "deny".to_string());
        g.insert("app.finish".to_string(), "deny".to_string());
        let d = |m: &str| decide(&declared(), &g, m, Origin::Screen);
        assert_eq!(d("knowledge.node"), Decision::Allow);
        assert!(matches!(d("app.update"), Decision::Deny(_)));
        assert!(matches!(d("app.finish"), Decision::Deny(_)));
        assert_eq!(choices("app.finish"), ["screen", "deny"]);
    }

    #[test]
    fn events_follow_scopes() {
        assert_eq!(event_scope("changed", Some("tasks")), Some("tasks:read"));
        assert_eq!(event_scope("run", None), Some("runs:read"));
        assert_eq!(event_scope("changed", Some("people")), Some("people:read"));
        assert_eq!(event_scope("changed", Some("note")), Some("notes:read"));
        assert_eq!(
            event_scope("changed", Some("watch")),
            Some("automations:read")
        );
        assert_eq!(
            event_scope("changed", Some("jobs")),
            Some("automations:read")
        );
        assert_eq!(event_scope("changed", Some("accounts")), Some("today:read"));
        assert_eq!(
            event_scope("changed", Some("settings")),
            Some("models:read")
        );
        assert_eq!(event_scope("changed", Some("vaults")), None);
        assert_eq!(event_scope("notice", None), None);
    }
}
