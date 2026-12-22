//! 작업 설계 (`agents.work` …): 영역(일반 대화 · 할 일 대화방 · Run)별 모델 · 강도 · 도구와 Run 역할.
//!
//! 바꾼 값은 새로 띄우는 대화 프로세스부터 따른다.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use serde_yaml::Value as Yaml;
use tting_task_manager_base::chat_models::split_effort;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{BUILTIN_ROLES, Config, EFFORTS, EditOp, ROLE_SLOTS, WorkArea};
use tting_task_manager_model::catalog;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::PAGES;

/// 승인 · 막기 칩으로 고르는 도구 (Claude Code 도구 이름, `mcp__<서버>` 는 그 서버 도구 전부)
const TOOLS: [&str; 12] = [
    "Bash",
    "Edit",
    "Write",
    "NotebookEdit",
    "WebFetch",
    "WebSearch",
    "Read",
    "Grep",
    "Glob",
    "Agent",
    "mcp__tting-task-manager",
    "mcp__tting-task-manager-memory",
];
const TOOL_NAME_MAX: usize = 100;
const ROLE_NAME_MAX: usize = 31;
const ROLE_TITLE_MAX: usize = 40;
const ROLE_RULES_MAX: usize = 20_000;

#[derive(Debug, Deserialize)]
pub(crate) struct AreaArgs {
    pub area: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub ask: Option<Vec<String>>,
    pub deny: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RoleArgs {
    pub name: String,
    pub title: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub rules: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RoleNameArgs {
    pub name: String,
}

fn area_skills(a: WorkArea) -> &'static [&'static str] {
    match a {
        WorkArea::Chat => &["app-sessions/app-mcp-instructions", PAGES],
        WorkArea::TaskChat => &["app-sessions/task-chat-room-rules", PAGES],
        WorkArea::Run => &[
            "delegated-runs/run-rules",
            "delegated-runs/run-start-message",
            PAGES,
        ],
    }
}

fn role_skill(name: &str) -> String {
    format!("roles/role-{name}")
}

/// 영역이 지금 쓰는 (모델, 노력).
pub(crate) fn area_default(cfg: &Config, a: WorkArea) -> (String, String) {
    let model = catalog::resolve(&cfg.area_model(a));
    let (id, own) = split_effort(&model);
    let effort = own.map_or_else(|| cfg.work.area(a).effort.clone(), String::from);
    (id.to_string(), effort)
}

pub(crate) fn view(ctx: &Arc<Ctx>) -> Value {
    let cfg = ctx.config();
    let areas: serde_json::Map<String, Value> = WorkArea::ALL
        .into_iter()
        .map(|a| {
            let s = cfg.work.area(a);
            let (model, effort) = area_default(&cfg, a);
            let mut v = json!({
                "model": model,
                "effort": effort,
                "ask": s.ask,
                "deny": s.deny,
                "skills": area_skills(a),
            });
            if a == WorkArea::TaskChat {
                v["follows"] = json!(s.model.trim().is_empty());
            }
            (a.as_str().to_string(), v)
        })
        .collect();
    let role = |name: &str, builtin: bool| {
        let r = cfg.roles.get(name).cloned().unwrap_or_default();
        json!({
            "name": name,
            "title": if builtin { String::new() } else { r.title },
            "builtin": builtin,
            "model": if r.model.is_empty() { r.model } else { catalog::resolve(&r.model) },
            "effort": r.effort,
            "skill": role_skill(name),
        })
    };
    let mut roles: Vec<Value> = BUILTIN_ROLES.iter().map(|n| role(n, true)).collect();
    roles.extend(
        cfg.roles
            .keys()
            .filter(|n| !BUILTIN_ROLES.contains(&n.as_str()))
            .map(|n| role(n, false)),
    );
    json!({
        "areas": areas,
        "roles": roles,
        "tools": TOOLS,
        "chat_models": catalog::choices(&cfg.models),
        "model_efforts": catalog::current().efforts(),
    })
}

pub(crate) fn check_effort(e: &str) -> AppResult<()> {
    if e.is_empty() || EFFORTS.contains(&e) {
        Ok(())
    } else {
        Err(AppError::invalid(format!("unknown effort: {e}")))
    }
}

pub(crate) fn check_model(m: &str, empty_ok: bool) -> AppResult<()> {
    if (m.is_empty() && empty_ok) || tting_task_manager_base::chat_models::is_valid_model_setting(m)
    {
        Ok(())
    } else {
        Err(AppError::invalid(format!("invalid model: {m}")))
    }
}

/// 다듬은 도구 이름 목록 (빈 것 · 겹친 것 빼고, 순서 유지)
fn tool_list(v: &[String]) -> AppResult<Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for t in v.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        if t.len() > TOOL_NAME_MAX
            || !t
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
        {
            return Err(AppError::invalid(format!("invalid tool name: {t}")));
        }
        if seen.insert(t.to_string()) {
            out.push(t.to_string());
        }
    }
    Ok(out)
}

/// 빈 값이면 키를 지우고, 아니면 쓴다
fn set_or_delete(path: &[&str], v: Yaml, empty: bool) -> EditOp {
    if empty {
        EditOp::delete(path)
    } else {
        EditOp::set(path, v)
    }
}

fn apply(ctx: &Arc<Ctx>, ops: &[EditOp]) -> AppResult<Value> {
    if !ops.is_empty() {
        tting_task_manager_config::edit_config_file(&ctx.paths, None, ops)?;
        ctx.reload_config()?;
        ctx.events.changed("settings");
    }
    Ok(view(ctx))
}

/// `agents.set_area` — 준 칸만 바꾼다
pub(crate) fn set_area(ctx: &Arc<Ctx>, a: AreaArgs) -> AppResult<Value> {
    let area = WorkArea::parse(&a.area)
        .ok_or_else(|| AppError::invalid(format!("unknown area: {}", a.area)))?;
    let key = area.as_str();
    let cfg = ctx.config();
    let mut ops = Vec::new();
    if let Some(m) = a.model.as_deref().map(str::trim) {
        match area {
            WorkArea::Chat => {
                check_model(m, false)?;
                ops.push(EditOp::set(&["models", "conversation"], m));
            }
            WorkArea::Run => {
                check_model(m, true)?;
                ops.push(EditOp::set(&["models", "run"], m));
            }
            WorkArea::TaskChat => {
                check_model(m, true)?;
                ops.push(set_or_delete(
                    &["work", key, "model"],
                    m.into(),
                    m.is_empty(),
                ));
            }
        }
    }
    if let Some(e) = a.effort.as_deref().map(str::trim) {
        check_effort(e)?;
        ops.push(set_or_delete(
            &["work", key, "effort"],
            e.into(),
            e.is_empty(),
        ));
    }
    let cur = cfg.work.area(area);
    let mut ask = match &a.ask {
        Some(v) => tool_list(v)?,
        None => cur.ask.clone(),
    };
    let deny = match &a.deny {
        Some(v) => tool_list(v)?,
        None => cur.deny.clone(),
    };
    // 막은 도구는 승인 목록에서 뺀다
    ask.retain(|t| !deny.contains(t));
    if a.ask.is_some() || a.deny.is_some() {
        let seq = |v: &[String]| Yaml::Sequence(v.iter().map(|t| Yaml::from(t.as_str())).collect());
        ops.push(set_or_delete(
            &["work", key, "ask"],
            seq(&ask),
            ask.is_empty(),
        ));
        ops.push(set_or_delete(
            &["work", key, "deny"],
            seq(&deny),
            deny.is_empty(),
        ));
    }
    apply(ctx, &ops)
}

fn check_role_name(name: &str) -> AppResult<()> {
    let ok = name.len() <= ROLE_NAME_MAX
        && name.len() >= 2
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid(
            "role names are 2–31 characters starting with a lowercase letter (lowercase · digits · -)",
        ))
    }
}

/// 역할 지침이 Run 이 채우지 못하는 슬롯을 쓰면 거절한다
fn check_role_rules(rules: &str) -> AppResult<()> {
    if rules.trim().is_empty() || rules.chars().count() > ROLE_RULES_MAX {
        return Err(AppError::invalid(format!(
            "role rules must be 1–{ROLE_RULES_MAX} characters"
        )));
    }
    let unknown: Vec<String> = tting_task_manager_skills::slots_in(rules)
        .into_iter()
        .filter(|s| !ROLE_SLOTS.contains(&s.as_str()))
        .collect();
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(AppError::invalid(format!(
            "role rules use unknown slots: {} (allowed: {})",
            unknown.join(", "),
            ROLE_SLOTS.join(", ")
        )))
    }
}

/// `agents.save_role` — 기본 역할은 모델 · 강도만, 내 역할은 이름 · 지침까지
pub(crate) fn save_role(ctx: &Arc<Ctx>, a: RoleArgs) -> AppResult<Value> {
    let name = a.name.trim();
    check_role_name(name)?;
    let builtin = BUILTIN_ROLES.contains(&name);
    let exists = builtin || ctx.config().roles.contains_key(name);
    let mut ops = Vec::new();
    if let Some(m) = a.model.as_deref().map(str::trim) {
        check_model(m, true)?;
        ops.push(set_or_delete(
            &["roles", name, "model"],
            m.into(),
            m.is_empty(),
        ));
    }
    if let Some(e) = a.effort.as_deref().map(str::trim) {
        check_effort(e)?;
        ops.push(set_or_delete(
            &["roles", name, "effort"],
            e.into(),
            e.is_empty(),
        ));
    }
    if !builtin {
        let title = a
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(String::from)
            .or_else(|| (!exists).then(|| name.to_string()));
        if let Some(t) = &title {
            if t.chars().count() > ROLE_TITLE_MAX {
                return Err(AppError::invalid(format!(
                    "role title is limited to {ROLE_TITLE_MAX} characters"
                )));
            }
            ops.push(EditOp::set(&["roles", name, "title"], t.as_str()));
        }
        match a.rules.as_deref() {
            Some(r) => {
                check_role_rules(r)?;
                let mut sections = BTreeMap::new();
                sections.insert("rules".to_string(), r.trim().to_string());
                ctx.skills.write_user(
                    &role_skill(name),
                    &sections,
                    Some(title.as_deref().unwrap_or(name)),
                )?;
            }
            None if !exists => return Err(AppError::invalid("a new role needs rules")),
            None => {}
        }
    }
    apply(ctx, &ops)
}

/// `agents.delete_role` — 내 역할만 (설정과 지침 사본을 지운다)
pub(crate) fn delete_role(ctx: &Arc<Ctx>, name: &str) -> AppResult<Value> {
    if BUILTIN_ROLES.contains(&name) {
        return Err(AppError::invalid("built-in roles cannot be deleted"));
    }
    check_role_name(name)?;
    if !ctx.config().roles.contains_key(name) {
        return Err(AppError::not_found(format!("role {name}")));
    }
    ctx.skills.remove_user(&role_skill(name))?;
    apply(ctx, &[EditOp::delete(&["roles", name])])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tools_and_rules_are_checked() {
        assert!(check_role_name("reviewer").is_ok());
        assert!(check_role_name("qa-2").is_ok());
        for bad in ["R", "x", "1abc", "has space", "a/b", &"a".repeat(32)] {
            assert!(check_role_name(bad).is_err(), "{bad}");
        }
        assert_eq!(
            tool_list(&[
                " Bash ".into(),
                "".into(),
                "Bash".into(),
                "mcp__tting-task-manager".into()
            ])
            .unwrap(),
            vec!["Bash", "mcp__tting-task-manager"]
        );
        assert!(tool_list(&["rm -rf".into()]).is_err());
        assert!(check_role_rules("검토만 한다 {{run}}").is_ok());
        assert!(check_role_rules("{{secret}}").is_err());
        assert!(check_role_rules("  ").is_err());
        assert!(
            check_effort("xhigh").is_ok()
                && check_effort("").is_ok()
                && check_effort("ultra").is_err()
        );
    }
}
