//! 작업 설계(`work` · `roles`)와 시스템 배치 주기(`loops`) 설정.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
pub use tting_task_manager_base::chat_models::EFFORTS;

use crate::Config;

/// 번들 지침(`skills/roles/role-<이름>`)이 있는 Run 역할.
pub const BUILTIN_ROLES: [&str; 11] = [
    "developer",
    "designer",
    "planner",
    "manager",
    "ai",
    "marketing",
    "sales",
    "hr",
    "learning",
    "legal",
    "life",
];
/// 지난 기본 역할 이름과 이어받은 역할. 이 이름으로 남은 Run · 일정은 이어받은 역할로 돈다.
pub const PAST_ROLES: [(&str, &str); 2] = [("design", "designer"), ("pm", "planner")];
/// 역할 지침(`roles/role-<이름>` `## rules`)이 쓸 수 있는 슬롯 — Run 이 채운다.
pub const ROLE_SLOTS: [&str; 3] = ["skill_dir", "preview_dir", "run"];

/// 일반 대화 · 할 일 대화방 · Run 의 기본값.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Work {
    pub chat: Area,
    pub task_chat: Area,
    pub run: Area,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Area {
    /// 할 일 대화방만 쓴다 (비우면 일반 대화 모델). 일반 대화 · Run 모델은 `models.conversation` · `models.run`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub effort: String,
    /// 쓰기 전에 승인 카드를 띄우는 도구
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ask: Vec<String>,
    /// 아예 못 쓰는 도구
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deny: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkArea {
    Chat,
    TaskChat,
    Run,
}

impl WorkArea {
    pub const ALL: [WorkArea; 3] = [WorkArea::Chat, WorkArea::TaskChat, WorkArea::Run];

    pub fn as_str(self) -> &'static str {
        match self {
            WorkArea::Chat => "chat",
            WorkArea::TaskChat => "task_chat",
            WorkArea::Run => "run",
        }
    }

    pub fn parse(s: &str) -> Option<WorkArea> {
        Self::ALL.into_iter().find(|a| a.as_str() == s)
    }

    /// 대화방 종류(`kind`)와 할 일 연결로 영역을 정한다
    pub fn of_session(kind: &str, has_task: bool) -> WorkArea {
        match (kind, has_task) {
            ("run", _) => WorkArea::Run,
            (_, true) => WorkArea::TaskChat,
            _ => WorkArea::Chat,
        }
    }
}

impl Work {
    pub fn area(&self, a: WorkArea) -> &Area {
        match a {
            WorkArea::Chat => &self.chat,
            WorkArea::TaskChat => &self.task_chat,
            WorkArea::Run => &self.run,
        }
    }
}

/// Run 역할. 기본 역할은 바꾼 칸만 덮고, 그 밖의 이름은 내 역할이다
/// (지침은 `~/.tting/skills/roles/role-<이름>/SKILL.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleConfig {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub effort: String,
    /// 끄면 새 Run 의 역할로 고를 수 없다
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// 기본과 다르게 켜고 끈 스킬, 더한 스킬 (`role-skills/<이름>`)
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub skills: BTreeMap<String, bool>,
}

/// `loops.<이름>` — 비운 칸은 기본값.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoopSetting {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekdays_only: Option<bool>,
}

#[derive(Debug, Clone, Copy)]
pub struct LoopSpec {
    pub name: &'static str,
    pub default_minutes: u32,
    pub min_minutes: u32,
    pub max_minutes: u32,
    /// 이 배치가 부르는 시스템 모델 (`models.judge` · `models.batch`)
    pub model_role: Option<&'static str>,
    /// 평일에만 도는 선택이 있는 배치의 기본값
    pub weekdays_only: Option<bool>,
}

const DAY: u32 = 24 * 60;

pub const LOOPS: [LoopSpec; 5] = [
    LoopSpec {
        name: "collect",
        default_minutes: 10,
        min_minutes: 5,
        max_minutes: DAY,
        model_role: None,
        weekdays_only: None,
    },
    LoopSpec {
        name: "enrich",
        default_minutes: 60,
        min_minutes: 30,
        max_minutes: DAY,
        model_role: Some("batch"),
        weekdays_only: Some(true),
    },
    LoopSpec {
        name: "knowledge",
        default_minutes: 1,
        min_minutes: 1,
        max_minutes: 60,
        model_role: Some("judge"),
        weekdays_only: None,
    },
    LoopSpec {
        name: "knowledge_layers",
        default_minutes: 30,
        min_minutes: 5,
        max_minutes: DAY,
        model_role: Some("batch"),
        weekdays_only: None,
    },
    LoopSpec {
        name: "watch",
        default_minutes: 1,
        min_minutes: 1,
        max_minutes: 60,
        model_role: Some("judge"),
        weekdays_only: None,
    },
];

pub fn loop_spec(name: &str) -> Option<&'static LoopSpec> {
    LOOPS.iter().find(|s| s.name == name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopPlan {
    pub enabled: bool,
    pub every: Duration,
    pub every_minutes: u32,
    pub weekdays_only: bool,
}

impl Config {
    pub fn area_model(&self, a: WorkArea) -> String {
        match a {
            WorkArea::Chat => self.models.conversation.clone(),
            WorkArea::Run => self.models.run_model().to_string(),
            WorkArea::TaskChat => Some(self.work.task_chat.model.trim())
                .filter(|m| !m.is_empty())
                .unwrap_or(&self.models.conversation)
                .to_string(),
        }
    }

    /// 지금 쓰는 역할 이름. 내 역할이 지난 기본 역할의 이름을 쓰고 있으면 내 역할이다.
    pub fn role_name<'a>(&self, name: &'a str) -> &'a str {
        if self.roles.contains_key(name) {
            return name;
        }
        PAST_ROLES
            .iter()
            .find(|(past, _)| *past == name)
            .map_or(name, |(_, now)| now)
    }

    pub fn role_known(&self, name: &str) -> bool {
        let name = self.role_name(name);
        BUILTIN_ROLES.contains(&name) || self.roles.contains_key(name)
    }

    pub fn role_enabled(&self, name: &str) -> bool {
        let set = self.roles.get(self.role_name(name));
        self.role_known(name) && set.and_then(|r| r.enabled).unwrap_or(true)
    }

    /// 새 Run 에 고를 수 있는 역할.
    pub fn roles_on(&self) -> Vec<&str> {
        let mut on = self.role_names();
        on.retain(|r| self.role_enabled(r));
        on
    }

    /// 새 Run 에 고를 수 있는 역할과, 내 역할이면 화면에서 붙인 이름.
    pub fn role_offers(&self) -> Vec<(&str, Option<&str>)> {
        let title = |name: &str| {
            let own = self.roles.get(name).map(|r| r.title.trim());
            own.filter(|t| !t.is_empty() && !BUILTIN_ROLES.contains(&name))
        };
        let on = self.roles_on().into_iter();
        on.map(|name| (name, title(name))).collect()
    }

    /// 기본 역할, 내 역할 순서.
    pub fn role_names(&self) -> Vec<&str> {
        let own = self.roles.keys().map(String::as_str);
        BUILTIN_ROLES
            .into_iter()
            .chain(own.filter(|n| !BUILTIN_ROLES.contains(n)))
            .collect()
    }

    pub fn role_model(&self, name: &str) -> Option<&str> {
        self.roles
            .get(self.role_name(name))
            .map(|r| r.model.trim())
            .filter(|m| !m.is_empty())
    }

    /// Run 강도: 역할 > Run 영역
    pub fn effort_for(&self, a: WorkArea, role: Option<&str>) -> Option<String> {
        role.and_then(|r| self.roles.get(self.role_name(r)))
            .map(|r| r.effort.trim())
            .filter(|e| !e.is_empty())
            .or_else(|| Some(self.work.area(a).effort.trim()).filter(|e| !e.is_empty()))
            .filter(|e| EFFORTS.contains(e))
            .map(str::to_string)
    }

    pub fn loop_plan(&self, name: &str) -> LoopPlan {
        let spec = loop_spec(name);
        let set = self.loops.get(name).copied().unwrap_or_default();
        let minutes = match spec {
            Some(s) => set
                .every_minutes
                .unwrap_or(s.default_minutes)
                .clamp(s.min_minutes, s.max_minutes),
            None => set.every_minutes.unwrap_or(1).max(1),
        };
        LoopPlan {
            enabled: set.enabled.unwrap_or(true),
            every: Duration::from_secs(u64::from(minutes) * 60),
            every_minutes: minutes,
            weekdays_only: set
                .weekdays_only
                .or(spec.and_then(|s| s.weekdays_only))
                .unwrap_or(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_areas_roles_and_loops_resolve_defaults() {
        let cfg: Config = serde_yaml::from_str(
            r#"
models: { conversation: m-chat, run: "" }
work:
  task_chat: { model: m-task, effort: high, ask: [Bash] }
  run: { effort: medium, deny: [WebFetch] }
roles:
  developer: { effort: max }
  reviewer: { title: 리뷰어, model: m-review }
  planner: { model: m-plan }
  life: { enabled: false, skills: { tang: false } }
loops:
  collect: { every_minutes: 1 }
  watch: { enabled: false }
"#,
        )
        .unwrap();
        assert_eq!(cfg.area_model(WorkArea::Chat), "m-chat");
        assert_eq!(cfg.area_model(WorkArea::Run), "m-chat");
        assert_eq!(cfg.area_model(WorkArea::TaskChat), "m-task");
        assert_eq!(cfg.work.area(WorkArea::TaskChat).ask, vec!["Bash"]);
        assert!(cfg.role_known("reviewer") && cfg.role_known("pm") && !cfg.role_known("x"));
        assert_eq!(
            (cfg.role_name("pm"), cfg.role_model("pm")),
            ("planner", Some("m-plan"))
        );
        assert!(cfg.role_enabled("developer") && !cfg.role_enabled("life"));
        assert!(!cfg.role_enabled("x"));
        assert_eq!(cfg.role_names().last(), Some(&"reviewer"));
        assert_eq!(cfg.role_names().len(), BUILTIN_ROLES.len() + 1);
        let offers = cfg.role_offers();
        assert!(offers.contains(&("reviewer", Some("리뷰어"))) && offers.contains(&("hr", None)));
        assert!(!offers.iter().any(|(name, _)| *name == "life"));
        assert_eq!(cfg.role_model("reviewer"), Some("m-review"));
        assert_eq!(
            cfg.effort_for(WorkArea::Run, Some("developer")).as_deref(),
            Some("max")
        );
        assert_eq!(
            cfg.effort_for(WorkArea::Run, Some("reviewer")).as_deref(),
            Some("medium")
        );
        assert_eq!(cfg.effort_for(WorkArea::Chat, None), None);
        assert_eq!(cfg.loop_plan("collect").every_minutes, 5);
        assert!(!cfg.loop_plan("watch").enabled);
        let enrich = cfg.loop_plan("enrich");
        assert!(enrich.enabled && enrich.weekdays_only && enrich.every_minutes == 60);
        assert_eq!(WorkArea::of_session("app", true), WorkArea::TaskChat);
        assert_eq!(WorkArea::of_session("run", true), WorkArea::Run);
        assert_eq!(WorkArea::of_session("app", false), WorkArea::Chat);
    }
}
