//! 지침 보기 · 고치기 (`skills.list` · `skills.get` · `skills.save` · `skills.reset`): 번들 스킬 섹션을 `~/.tting/skills` 사본으로 고쳐 쓴다.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_skills::{SkillDoc, slots_in, valid_id};

const SECTION_MAX: usize = 20_000;

#[derive(Debug, Deserialize)]
pub(crate) struct SkillArgs {
    pub(crate) id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SaveArgs {
    id: String,
    sections: BTreeMap<String, String>,
}

struct Docs {
    code: Option<SkillDoc>,
    user: Option<SkillDoc>,
}

fn docs(ctx: &Ctx, id: &str) -> AppResult<Docs> {
    if !valid_id(id) || tting_task_manager_skills::is_role_skill(id) {
        return Err(AppError::invalid(format!("invalid skill id: {id}")));
    }
    let d = Docs {
        code: SkillDoc::read(&ctx.skills.code_file(id)),
        user: SkillDoc::read(&ctx.skills.user_file(id)),
    };
    if d.code.is_none() && d.user.is_none() {
        return Err(AppError::not_found(format!("skill {id}")));
    }
    Ok(d)
}

/// 번들 원본이 쓰는 슬롯. 원본이 없는 내 역할은 Run 이 채우는 슬롯.
fn allowed_slots(id: &str, original: Option<&str>) -> Vec<String> {
    match original {
        Some(o) => slots_in(o).into_iter().collect(),
        None if id.starts_with("roles/") => tting_task_manager_config::ROLE_SLOTS
            .iter()
            .map(|s| s.to_string())
            .collect(),
        None => Vec::new(),
    }
}

const CHARS_PER_TOKEN: usize = 4;

/// tting-task-manager 가 쓰는 스킬 모두. 고친 사본이 있으면 그 글로 센다.
pub(crate) fn list(ctx: &Ctx) -> Value {
    let ids = ctx.skills.get().all_ids();
    let items: Vec<Value> = ids
        .iter()
        .filter(|id| !tting_task_manager_skills::is_role_skill(id))
        .filter_map(|id| {
            let d = docs(ctx, id).ok()?;
            let text = |key: &str, original: &str| -> usize {
                let mine = d.user.as_ref().and_then(|u| u.section(key));
                mine.unwrap_or(original).chars().count()
            };
            let base = d.code.as_ref().or(d.user.as_ref())?;
            let chars: usize = base.sections.iter().map(|(k, t)| text(k, t)).sum();
            let (group, name) = id.split_once('/')?;
            Some(json!({
                "id": id,
                "group": group,
                "name": name,
                "description": base.description,
                "edited": d.code.is_some() && d.user.is_some(),
                "custom": d.code.is_none(),
                "tokens": chars.div_ceil(CHARS_PER_TOKEN),
            }))
        })
        .collect();
    json!({ "items": items })
}

pub(crate) fn get(ctx: &Ctx, id: &str) -> AppResult<Value> {
    let d = docs(ctx, id)?;
    let base = d
        .code
        .as_ref()
        .or(d.user.as_ref())
        .cloned()
        .unwrap_or_default();
    let mut keys: Vec<String> = base.sections.iter().map(|(k, _)| k.clone()).collect();
    if let Some(u) = &d.user {
        keys.extend(
            u.sections
                .iter()
                .map(|(k, _)| k.clone())
                .filter(|k| base.section(k).is_none()),
        );
    }
    let sections: Vec<Value> = keys
        .iter()
        .map(|k| {
            let original = d.code.as_ref().and_then(|c| c.section(k));
            let text = d
                .user
                .as_ref()
                .and_then(|u| u.section(k))
                .or(original)
                .unwrap_or_default();
            json!({"key": k, "text": text, "original": original, "slots": allowed_slots(id, original)})
        })
        .collect();
    let user = d.user.as_ref();
    Ok(json!({
        "id": id,
        "title": user.map(|u| u.title.clone()).filter(|t| !t.is_empty()).unwrap_or(base.title),
        "description": base.description,
        "edited": user.is_some(),
        "custom": d.code.is_none(),
        "sections": sections,
    }))
}

pub(crate) fn save(ctx: &Ctx, a: SaveArgs) -> AppResult<Value> {
    let d = docs(ctx, &a.id)?;
    let base = d
        .code
        .as_ref()
        .or(d.user.as_ref())
        .cloned()
        .unwrap_or_default();
    let mut clean = BTreeMap::new();
    for (k, text) in &a.sections {
        let Some(current) = base
            .section(k)
            .or_else(|| d.user.as_ref().and_then(|u| u.section(k)))
        else {
            return Err(AppError::invalid(format!("section not in {}: {k}", a.id)));
        };
        let text = text.trim();
        if text.is_empty() && !current.trim().is_empty() {
            return Err(AppError::invalid(format!(
                "## {k} cannot be empty (use reset instead)"
            )));
        }
        if text.chars().count() > SECTION_MAX {
            return Err(AppError::invalid(format!(
                "## {k} is limited to {SECTION_MAX} characters"
            )));
        }
        let allowed = allowed_slots(&a.id, d.code.as_ref().and_then(|c| c.section(k)));
        let bad: Vec<String> = slots_in(text)
            .into_iter()
            .filter(|s| !allowed.contains(s))
            .collect();
        if !bad.is_empty() {
            return Err(AppError::invalid(format!(
                "## {k} uses unknown slots: {} (allowed: {})",
                bad.iter()
                    .map(|s| format!("{{{{{s}}}}}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                if allowed.is_empty() {
                    "none".to_string()
                } else {
                    allowed.join(", ")
                }
            )));
        }
        clean.insert(k.clone(), text.to_string());
    }
    if !clean.is_empty() {
        ctx.skills.write_user(&a.id, &clean, None)?;
        ctx.events.changed("skills");
    }
    get(ctx, &a.id)
}

pub(crate) fn reset(ctx: &Ctx, id: &str) -> AppResult<Value> {
    let d = docs(ctx, id)?;
    if d.code.is_none() {
        return Err(AppError::invalid(
            "custom role rules have no original to reset to",
        ));
    }
    ctx.skills.remove_user(id)?;
    ctx.events.changed("skills");
    get(ctx, id)
}
