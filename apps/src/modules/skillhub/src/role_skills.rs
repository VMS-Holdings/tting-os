//! Run 역할의 스킬 고치기: 파일 보기 · 고치기, 만들기, 가져오기, 되돌리기, 지우기.
//! 치우는 것은 지우지 않고 보관함의 `.removed` 로 옮긴다.

use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::EditOp;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc, require_screen};
use tting_task_manager_skills::{role_skill_id, split_head};

use crate::{blocking, folder, hub, library};

const BUCKET: &str = "role-skills";
const NAME_MAX: usize = 64;

#[derive(Deserialize)]
struct NameArgs {
    name: String,
}

#[derive(Deserialize)]
struct FileArgs {
    name: String,
    path: String,
}

#[derive(Deserialize)]
struct SaveArgs {
    name: String,
    path: String,
    text: String,
    /// 화면이 읽은 글. 없으면 새 파일이다
    was: Option<String>,
}

#[derive(Deserialize)]
struct CreateArgs {
    name: String,
    description: String,
    /// 주면 이 역할에 켜서 넣는다
    role: Option<String>,
}

#[derive(Deserialize)]
struct ImportArgs {
    /// 보관함 · 내 디렉토리 · 에이전트에 있는 스킬
    key: String,
    role: Option<String>,
}

fn row(ctx: &Ctx, name: &str) -> AppResult<Value> {
    let cfg = ctx.config();
    let skills = ctx.skills.get();
    let id = role_skill_id(name);
    let dir = skills
        .dir(&id)
        .ok_or_else(|| AppError::not_found(format!("skill {name}")))?;
    let text = std::fs::read_to_string(dir.join(folder::SKILL_FILE)).unwrap_or_default();
    let used = |role: &&str| {
        let set = cfg.roles.get(*role).map(|r| r.skills.clone());
        let members = skills.role_members(role, &set.unwrap_or_default());
        members.iter().any(|m| m.name == name)
    };
    let original = skills.code_skill(&id);
    let bundled = original.is_some();
    let copied = skills.has_user_copy(&id);
    let about = skills.description(&id);
    Ok(json!({
        "name": name,
        "own_description": original.is_none_or(|s| s.head.field("description") != about),
        "description": about.unwrap_or_default(),
        "custom": !bundled,
        "edited": bundled && copied,
        "tokens": folder::tokens(split_head(&text).1),
        "roles": cfg.role_names().into_iter().filter(used).collect::<Vec<_>>(),
    }))
}

fn list(ctx: &Ctx) -> AppResult<Value> {
    let names = ctx.skills.get().role_skill_names();
    let items = names.iter().map(|n| row(ctx, n));
    Ok(json!({ "items": items.collect::<AppResult<Vec<_>>>()? }))
}

fn get(ctx: &Ctx, name: &str) -> AppResult<Value> {
    let files = ctx.skills.role_skill_files(name)?;
    let mut v = row(ctx, name)?;
    v["files"] = json!(files);
    Ok(v)
}

fn read(ctx: &Ctx, a: &FileArgs) -> AppResult<Value> {
    let (text, original) = ctx.skills.role_skill_text(&a.name, &a.path)?;
    Ok(json!({"path": a.path, "text": text, "original": original}))
}

fn edit_config(ctx: &Ctx, ops: &[EditOp]) -> AppResult<()> {
    if !ops.is_empty() {
        tting_task_manager_config::edit_config_file(&ctx.paths, None, ops)?;
        ctx.reload_config()?;
        ctx.events.changed("settings");
    }
    Ok(())
}

fn check_role(ctx: &Ctx, role: Option<&str>) -> AppResult<()> {
    match role {
        Some(r) if !ctx.config().role_names().contains(&r) => {
            Err(AppError::not_found(format!("role {r}")))
        }
        _ => Ok(()),
    }
}

fn added(ctx: &Ctx, name: &str, role: Option<&str>) -> AppResult<Value> {
    if let Some(role) = role {
        edit_config(ctx, &[EditOp::set(&["roles", role, "skills", name], true)])?;
    }
    ctx.events.changed("skills");
    get(ctx, name)
}

/// 폴더 이름을 역할 스킬의 이름(소문자 · 숫자 · `-`)으로.
fn slug(folder: &str) -> String {
    let lower = folder.to_lowercase();
    let words = lower.split(|c: char| !c.is_ascii_alphanumeric());
    let name = words.filter(|w| !w.is_empty()).collect::<Vec<_>>();
    name.join("-").chars().take(NAME_MAX).collect()
}

fn create(ctx: &Ctx, a: &CreateArgs) -> AppResult<Value> {
    let name = a.name.trim();
    if name.len() > NAME_MAX {
        return Err(AppError::invalid(format!(
            "a skill name is limited to {NAME_MAX} characters"
        )));
    }
    check_role(ctx, a.role.as_deref())?;
    ctx.skills.create_role_skill(name, &a.description)?;
    added(ctx, name, a.role.as_deref())
}

async fn import(ctx: &Arc<Ctx>, a: ImportArgs) -> AppResult<Value> {
    check_role(ctx, a.role.as_deref())?;
    let at = hub(ctx).located(&a.key).await?;
    let name = slug(&at.folder);
    let (c, n) = (ctx.clone(), name.clone());
    blocking(move || {
        let to = c.skills.new_role_skill(&n)?;
        c.skills
            .finish_role_skill(&n, folder::copy_into(&at.dir, &to))
    })
    .await??;
    added(ctx, &name, a.role.as_deref())
}

/// 사용자 폴더의 스킬을 보관함의 `.removed` 로 옮긴다.
fn retire(ctx: &Ctx, name: &str) -> AppResult<()> {
    let copy = ctx.skills.role_skill_copy(name)?;
    if copy.is_dir() {
        library::retire(&ctx.paths.skill_library_dir(), BUCKET, name, &copy)?;
    }
    ctx.skills.reload();
    ctx.events.changed("skills");
    Ok(())
}

fn is_bundled(ctx: &Ctx, name: &str) -> AppResult<bool> {
    ctx.skills.role_skill_dir(name)?;
    Ok(ctx.skills.get().code_skill(&role_skill_id(name)).is_some())
}

fn reset(ctx: &Ctx, name: &str) -> AppResult<Value> {
    if !is_bundled(ctx, name)? {
        return Err(AppError::invalid("your own skill has no original"));
    }
    retire(ctx, name)?;
    get(ctx, name)
}

fn delete(ctx: &Ctx, name: &str) -> AppResult<Value> {
    if is_bundled(ctx, name)? {
        return Err(AppError::invalid(
            "a skill that comes with the app cannot be deleted; turn it off in the role",
        ));
    }
    retire(ctx, name)?;
    let cfg = ctx.config();
    let with = cfg
        .roles
        .iter()
        .filter(|(_, r)| r.skills.contains_key(name));
    let ops = with.map(|(role, _)| EditOp::delete(&["roles", role, "skills", name]));
    edit_config(ctx, &ops.collect::<Vec<_>>())?;
    Ok(json!({}))
}

fn reveal(ctx: &Arc<Ctx>, name: &str) -> AppResult<Value> {
    let dir = ctx.skills.role_skill_dir(name)?;
    let open: &(dyn Fn(&Path) -> AppResult<()> + Send + Sync) = &*hub(ctx).out.reveal.clone();
    open(&dir)?;
    Ok(json!({}))
}

pub(crate) fn register(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "role_skills.list", |c, _: NoArgs| async move {
        blocking(move || list(&c)).await?
    });
    r.handle(ctx, "role_skills.get", |c, a: NameArgs| async move {
        blocking(move || get(&c, &a.name)).await?
    });
    r.handle(ctx, "role_skills.read", |c, a: FileArgs| async move {
        require_screen()?;
        blocking(move || read(&c, &a)).await?
    });
    r.handle(ctx, "role_skills.save", |c, a: SaveArgs| async move {
        require_screen()?;
        blocking(move || {
            let was = a.was.as_deref();
            let done = c.skills.write_role_skill(&a.name, &a.path, &a.text, was);
            c.events.changed("skills");
            done?;
            get(&c, &a.name)
        })
        .await?
    });
    r.handle(
        ctx,
        "role_skills.delete_file",
        |c, a: FileArgs| async move {
            require_screen()?;
            blocking(move || {
                c.skills.delete_role_skill_file(&a.name, &a.path)?;
                c.events.changed("skills");
                get(&c, &a.name)
            })
            .await?
        },
    );
    r.handle(ctx, "role_skills.create", |c, a: CreateArgs| async move {
        require_screen()?;
        blocking(move || create(&c, &a)).await?
    });
    r.handle(ctx, "role_skills.import", |c, a: ImportArgs| async move {
        require_screen()?;
        import(&c, a).await
    });
    r.handle(ctx, "role_skills.reset", |c, a: NameArgs| async move {
        require_screen()?;
        blocking(move || reset(&c, &a.name)).await?
    });
    r.handle(ctx, "role_skills.delete", |c, a: NameArgs| async move {
        require_screen()?;
        blocking(move || delete(&c, &a.name)).await?
    });
    r.handle(ctx, "role_skills.reveal", |c, a: NameArgs| async move {
        require_screen()?;
        blocking(move || reveal(&c, &a.name)).await?
    });
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn folder_names_become_skill_names() {
        assert_eq!(slug("My Skill_v2.1"), "my-skill-v2-1");
        assert_eq!(slug("pdf"), "pdf");
        assert_eq!(slug("한글"), "");
    }
}
