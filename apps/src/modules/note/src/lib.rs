//! Note: `~/.tting/note/` 페이지 트리와 그 활동 기록(app DB `note_activity`)의 유일한 주인.
//! vault 밖에 두고, 예전 vault `note/` 는 처음 열 때 옮겨 온다.

mod activity;
mod from_vault;
mod pages;
pub mod transfer;

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

pub use pages::{NoteDoc, Page, PageNode, TrashItem, note_doc, note_stamps};

/// Note 뿌리. 이 프로세스에서 처음 부를 때 예전 vault `note/` 를 옮겨 온다.
pub fn root(ctx: &Ctx) -> PathBuf {
    from_vault::once(ctx);
    ctx.paths.note_root()
}

/// 페이지 제목. 없는 페이지면 오류.
pub fn page_title(ctx: &Ctx, path: &str) -> tting_task_manager_base::AppResult<String> {
    let a = pages::PathArgs {
        path: path.to_string(),
        via: Default::default(),
    };
    Ok(pages::get(ctx, a)?.title)
}

/// 이 페이지에서 만든 할 일 `(ref, 제목)` 을 페이지 활동 기록에 남긴다.
pub async fn made_tasks(
    ctx: &Ctx,
    who: &tting_task_manager_base::via::Who,
    path: &str,
    tasks: &[(String, String)],
) {
    let ops = tasks
        .iter()
        .map(|(r, title)| activity::add(path, "task", json!({"ref": r, "title": title})))
        .collect();
    activity::record(ctx, who, ops).await;
}

/// 이 페이지에서 만든 할 일의 ref (새것부터).
pub async fn task_refs(ctx: &Ctx, path: &str) -> tting_task_manager_base::AppResult<Vec<String>> {
    let path = path.to_string();
    ctx.app_sqlite()?
        .read(move |c| activity::task_refs_in(c, &path))
        .await
}

/// 그 할 일을 만든 페이지의 지금 경로. 휴지통에 있거나 지워졌으면 `None`.
pub async fn page_of_task(
    ctx: &Ctx,
    task_ref: &str,
) -> tting_task_manager_base::AppResult<Option<String>> {
    let r = task_ref.to_string();
    let path = ctx
        .app_sqlite()?
        .read(move |c| activity::page_of_task_in(c, &r))
        .await?;
    Ok(path.filter(|p| !p.starts_with(pages::TRASH_DIR) && page_title(ctx, p).is_ok()))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "note.tree",
        |c, _: NoArgs| async move { pages::tree(&c) },
    );
    r.handle(&ctx, "note.get", |c, a: pages::PathArgs| async move {
        pages::get(&c, a)
    });
    r.handle(&ctx, "note.create", |c, a: pages::CreateArgs| async move {
        let who = a.via.who();
        let parent = a.parent.clone().filter(|p| !p.is_empty());
        let p = pages::create(&c, a)?;
        let op = activity::add(&p.path, "create", json!({"parent": parent}));
        activity::record(&c, &who, vec![op]).await;
        Ok(p)
    });
    r.handle(&ctx, "note.save", |c, a: pages::SaveArgs| async move {
        let (who, path) = (a.via.who(), a.path.clone());
        let fields: Vec<&str> = [
            ("title", a.title.is_some()),
            ("icon", a.icon.is_some()),
            ("body", a.body.is_some()),
        ]
        .into_iter()
        .filter_map(|(k, on)| on.then_some(k))
        .collect();
        let v = pages::save(&c, a)?;
        let op = activity::add(&path, "save", json!({"fields": fields}));
        activity::record(&c, &who, vec![op]).await;
        Ok(v)
    });
    r.handle(&ctx, "note.move", |c, a: pages::MoveArgs| async move {
        let (who, from) = (a.via.who(), a.path.clone());
        let v = pages::move_page(&c, a)?;
        let to = v["path"].as_str().unwrap_or_default().to_string();
        let ops = vec![
            activity::rekey(&from, &to),
            activity::add(&to, "move", json!({"from": from, "to": to})),
        ];
        activity::record(&c, &who, ops).await;
        Ok(v)
    });
    r.handle(&ctx, "note.delete", |c, a: pages::PathArgs| async move {
        let (who, path) = (a.via.who(), a.path.clone());
        let v = pages::delete(&c, a)?;
        if let Some(id) = v["id"].as_str() {
            let to = activity::trash_path(id);
            let ops = vec![
                activity::rekey(&path, &to),
                activity::add(&to, "delete", json!({"path": path})),
            ];
            activity::record(&c, &who, ops).await;
        }
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "note.trash", |c, _: NoArgs| async move {
        pages::trash(&c)
    });
    r.handle(&ctx, "note.restore", |c, a: pages::TrashArgs| async move {
        let (who, from) = (a.via.who(), activity::trash_path(&a.id));
        let v = pages::restore(&c, a)?;
        let to = v["path"].as_str().unwrap_or_default().to_string();
        let ops = vec![
            activity::rekey(&from, &to),
            activity::add(&to, "restore", json!({"to_top": v["to_top"]})),
        ];
        activity::record(&c, &who, ops).await;
        Ok(v)
    });
    r.handle(&ctx, "note.purge", |c, a: pages::TrashArgs| async move {
        let (who, path) = (a.via.who(), activity::trash_path(&a.id));
        let v = pages::purge(&c, a)?;
        let op = activity::add(&path, "purge", json!({}));
        activity::record(&c, &who, vec![op]).await;
        Ok(v)
    });
    r.handle(
        &ctx,
        "note.empty_trash",
        |c, a: pages::TreeArgs| async move {
            let who = a.via.who();
            let v = pages::empty_trash(&c)?;
            let ops = v["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|id| activity::add(&activity::trash_path(id), "purge", json!({})))
                .collect();
            activity::record(&c, &who, ops).await;
            Ok(json!({"removed": v["removed"]}))
        },
    );
    r.handle(
        &ctx,
        "note.add_image",
        |c, a: pages::AddImageArgs| async move {
            let (who, path) = (a.via.who(), a.path.clone());
            let v = pages::add_image(&c, a)?;
            let op = activity::add(&path, "save", json!({"fields": ["image"]}));
            activity::record(&c, &who, vec![op]).await;
            Ok(v)
        },
    );
    r.handle(&ctx, "note.activity", |c, a: pages::PathArgs| async move {
        let items = activity::list(&c, &a.path).await?;
        Ok(json!({"path": a.path, "items": items}))
    });
    r.handle(&ctx, "note.image", |c, a: pages::ImageArgs| async move {
        pages::image(&c, a)
    });
    r
}
