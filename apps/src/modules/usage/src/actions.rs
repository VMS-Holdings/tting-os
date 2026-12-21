//! 화면이 부른 RPC → 보낼 기능 이벤트. 여기 없는 RPC 는 세지 않는다.
//! `type` 에는 앱이 정한 값(상태 · 제공자 · 설정 키)만 싣는다. 사람이 지은 이름은 어디에도 싣지 않는다.

use chrono::TimeDelta;
use serde_json::Value;

use crate::log::code;

/// 화면이 글자를 칠 때마다 부르는 검색을 하나로 센다.
const TYPING: TimeDelta = TimeDelta::seconds(60);
/// 내장 화면이 보기 칸에서 부른 RPC 는 이 이름으로 감싸여 온다.
const HOST_CALL: &str = "plugins.host_call";
const BUILTIN: &str = "window";
const USAGE_KEY: &str = "telemetry.usage";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Action {
    pub name: &'static str,
    pub kind: Option<String>,
    pub model: Option<String>,
    pub once_in: Option<TimeDelta>,
}

impl Action {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            kind: None,
            model: None,
            once_in: None,
        }
    }

    fn kind(self, v: &Value) -> Self {
        let kind = v.as_str().and_then(code);
        Self { kind, ..self }
    }

    fn model(self, v: &Value) -> Self {
        let model = v.as_str().and_then(code);
        Self { model, ..self }
    }

    pub fn once_in(self, gap: TimeDelta) -> Self {
        Self {
            once_in: Some(gap),
            ..self
        }
    }
}

/// 화면이 `usage.track` 으로 알리는 것.
pub(crate) fn from_screen(name: &str) -> Option<Action> {
    let known = ["open_quick_chat", "summon_assistant", "start_voice"];
    known.into_iter().find(|n| *n == name).map(Action::new)
}

pub(crate) fn of(method: &str, a: &Value) -> Option<Action> {
    if method == HOST_CALL {
        let inner = a["method"].as_str().filter(|m| *m != HOST_CALL)?;
        return (a["id"] == BUILTIN).then(|| of(inner, &a["args"]))?;
    }
    let new = Action::new;
    Some(match method {
        "app.capture" if a["kind"] == "note" => new("create_memo"),
        "app.capture" => new("create_task"),
        "app.to_task" => new("convert_to_task").kind(&a["from"]["kind"]),
        "app.move" => new("move_task").kind(&a["status"]),
        "app.decide" => new("decide_task").kind(&a["action"]),
        "app.finish" => new("finish_task"),
        "app.merge" => new("merge_tasks"),
        "app.search" | "app.find" | "knowledge.search" => new("search").once_in(TYPING),

        "runs.start" => new("start_run").model(&a["model"]),
        "runs.start_many" => new("start_run_many").model(&a["model"]),
        "runs.reply" => new("reply_run"),
        "runs.stop" => new("stop_run"),
        "runs.accept" => new("accept_run"),
        "runs.discard" => new("discard_run"),
        "preview.add" => new("comment_output"),
        "outputs.release" => new("send_output"),

        "chat.send" => new("send_chat"),
        "chat.set_model" | "runs.set_model" => new("change_model").model(&a["model"]),
        "chat.approve" if a["allow"] == true => new("answer_approval").kind(&"allow".into()),
        "chat.approve" => new("answer_approval").kind(&"deny".into()),
        "assistant.send" => new("ask_assistant"),
        "assistant.make_character" => new("make_character"),

        "schedules.save" => new("save_schedule"),
        "jobs.save" => new("save_job"),
        "jobs.run_now" => new("run_job"),
        "watch.add" => new("add_watch"),

        "note.create" => new("create_note"),
        "folders.create" => new("create_folder"),
        "projects.create" => new("create_project").kind(&a["source"]),
        "workspaces.create" => new("create_workspace"),

        // 있던 연결을 다시 잇는 로그인은 새 연결이 아니다
        "accounts.connect" if a["connection"].as_str().is_some_and(|c| !c.is_empty()) => {
            return None;
        }
        "accounts.connect" => new("add_connection").kind(&a["provider"]),
        "accounts.add_custom_mcp" => new("add_connection").kind(&"custom".into()),
        "tting.sign_in" => new("sign_in_tting"),

        "market.search" => new("search_market").once_in(TYPING),
        "market.detail" => new("view_market_item"),
        "market.run" if a["confirm"] == true => new("run_market_item"),
        "plugins.install" => new("install_plugin"),
        "skillhub.save" => new("save_skill"),
        "skillhub.install" => new("install_skill").kind(&a["provider"]),
        "lab.run" => new("run_lab"),

        "data.export" => new("export_data"),
        "data.import" if a["dry_run"] != true => new("import_data"),
        "settings.set" if a["path"] == USAGE_KEY => new("share_usage"),
        "settings.set" => new("change_setting").kind(&a["path"]),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn short(method: &str, a: Value) -> Option<(&'static str, String, String)> {
        let a = of(method, &a)?;
        Some((
            a.name,
            a.kind.unwrap_or_default(),
            a.model.unwrap_or_default(),
        ))
    }

    fn s(name: &'static str, kind: &str, model: &str) -> Option<(&'static str, String, String)> {
        Some((name, kind.into(), model.into()))
    }

    #[test]
    fn only_the_apps_own_words_are_kept() {
        let task = json!({"kind": "task", "title": "견적서 보내기", "project": "acme/web"});
        assert_eq!(short("app.capture", task), s("create_task", "", ""));
        let run = json!({"task": "#T1001", "note": "비밀", "role": "내 역할", "model": "claude-opus-5-5-high"});
        assert_eq!(
            short("runs.start", run),
            s("start_run", "", "claude-opus-5-5-high")
        );
        let mail = json!({"from": {"kind": "mail", "id": "M1"}});
        assert_eq!(
            short("app.to_task", mail),
            s("convert_to_task", "mail", "")
        );
        let set = json!({"path": "assistant.name", "value": "지니"});
        assert_eq!(
            short("settings.set", set),
            s("change_setting", "assistant.name", "")
        );
        let odd = json!({"session": "S", "model": "my model @home"});
        assert_eq!(short("chat.set_model", odd), s("change_model", "", ""));
    }

    #[test]
    fn a_built_in_view_counts_like_the_shell_and_other_plugins_do_not() {
        let call = |id: &str| json!({"id": id, "method": "app.move", "args": {"ref": "#T1", "status": "done"}});
        assert_eq!(
            short("plugins.host_call", call("window")),
            s("move_task", "done", "")
        );
        assert_eq!(short("plugins.host_call", call("folders")), None);
        let nested = json!({"id": "window", "method": "plugins.host_call", "args": call("window")});
        assert_eq!(short("plugins.host_call", nested), None);
    }

    #[test]
    fn reads_previews_and_renewed_logins_are_not_uses() {
        assert_eq!(short("app.today", json!({})), None);
        assert_eq!(short("market.run", json!({"confirm": false})), None);
        assert_eq!(short("data.import", json!({"dry_run": true})), None);
        let renew = json!({"provider": "notion", "connection": "default_notion"});
        assert_eq!(short("accounts.connect", renew), None);
        let new = json!({"provider": "notion", "name": "내 노션"});
        assert_eq!(
            short("accounts.connect", new),
            s("add_connection", "notion", "")
        );
    }
}
