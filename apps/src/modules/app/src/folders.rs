//! Explorer 폴더 화면의 자료: 폴더 · 폴더 종류 · 할 일이 든 폴더 · 아이콘 자리 (`window_*` 표).
//! 할 일은 `items` 의 행 그대로이고, 폴더 안 할 일의 `items.project` 는 그 폴더의 project 와 같게 둔다.

mod import;
pub mod transfer;

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tting_task_manager_base::refs::parse_ref;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{self, Connection, params};
use tting_task_manager_db::{all, db_err, exec, first, scalar};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

use crate::actions::workspace_or_default;
use crate::activity::{self, Via};
use crate::tasks::{self, Patch};

pub const PROJECT: &str = "project";
const DEFAULT_KIND: &str = "folder";
pub const DESKTOP: &str = "desktop";
const NAME_MAX: usize = 120;
const SCOPE: &str = "folders";

fn bad(key: &'static str, text: &str) -> AppError {
    AppError::invalid(text).with_key(key, Map::new())
}

fn not_found(id: &str) -> AppError {
    AppError::not_found(format!("folder {id}"))
        .with_key("server.error.folder_not_found", Map::new())
}

fn clean_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > NAME_MAX {
        return Err(bad("server.error.folder_name", "folder name"));
    }
    Ok(n.to_string())
}

/// 같은 자리에 같은 이름이 있으면 `folder_duplicate`.
fn run(c: &Connection, sql: &str, p: impl rusqlite::Params) -> AppResult<usize> {
    c.execute(sql, p).map_err(|e| match e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            bad(
                "server.error.folder_duplicate",
                "a folder with this name is already here",
            )
        }
        other => db_err(other),
    })
}

#[derive(Debug, Clone)]
pub struct Folder {
    pub workspace: String,
    pub project: Option<String>,
    pub parent_id: Option<String>,
    pub kind: String,
    pub archived: bool,
}

pub fn folder(c: &Connection, id: &str) -> AppResult<Folder> {
    first(
        c,
        "SELECT workspace, project, parent_id, kind, archived_at IS NOT NULL FROM window_folders WHERE id = ?1",
        [id],
        |r| {
            Ok(Folder {
                workspace: r.get(0)?,
                project: r.get(1)?,
                parent_id: r.get(2)?,
                kind: r.get(3)?,
                archived: r.get(4)?,
            })
        },
    )?
    .ok_or_else(|| not_found(id))
}

pub fn tree(c: &Connection, ws: &str) -> AppResult<Value> {
    let kinds = all(
        c,
        "SELECT id, name, emoji, workspace IS NULL FROM window_folder_kinds WHERE workspace IS NULL OR workspace = ?1 ORDER BY sort, name",
        [ws],
        |r| {
            Ok(
                json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, Option<String>>(1)?, "emoji": r.get::<_, String>(2)?, "preset": r.get::<_, bool>(3)?}),
            )
        },
    )?;
    let folders = all(
        c,
        "SELECT id, project, parent_id, kind, name, emoji, archived_at, created_at, updated_at FROM window_folders WHERE workspace = ?1 ORDER BY name",
        [ws],
        |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?, "project": r.get::<_, Option<String>>(1)?,
                "parent_id": r.get::<_, Option<String>>(2)?, "kind": r.get::<_, String>(3)?,
                "name": r.get::<_, String>(4)?, "emoji": r.get::<_, Option<String>>(5)?,
                "archived_at": r.get::<_, Option<i64>>(6)?, "created_at": r.get::<_, i64>(7)?,
                "updated_at": r.get::<_, i64>(8)?,
            }))
        },
    )?;
    let links = all(
        c,
        "SELECT t.task_id, t.folder_id FROM window_task_folders t JOIN window_folders f ON f.id = t.folder_id WHERE f.workspace = ?1",
        [ws],
        |r| Ok(json!({"task_id": r.get::<_, String>(0)?, "folder_id": r.get::<_, String>(1)?})),
    )?;
    let cells = all(
        c,
        "SELECT container, entry, cell_x, cell_y FROM window_icon_cells WHERE workspace = ?1",
        [ws],
        |r| {
            Ok(
                json!({"container": r.get::<_, String>(0)?, "entry": r.get::<_, String>(1)?, "x": r.get::<_, i64>(2)?, "y": r.get::<_, i64>(3)?}),
            )
        },
    )?;
    Ok(json!({"workspace": ws, "kinds": kinds, "folders": folders, "links": links, "cells": cells}))
}

/// 설정의 project 마다 맨 위에 project 폴더 하나. 없어진 project 의 폴더는 보관하고, 다시 생기면 되살린다.
pub fn sync_projects(c: &Connection, ws: &str, projects: &[(String, String)]) -> AppResult<()> {
    let existing: Vec<(String, String, bool, String)> = all(
        c,
        "SELECT id, ifnull(project, ''), archived_at IS NOT NULL, name FROM window_folders WHERE workspace = ?1 AND kind = 'project'",
        [ws],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    for (pref, name) in projects {
        match existing.iter().find(|(_, p, _, _)| p == pref) {
            Some((id, _, archived, old)) if *archived || old != name => {
                run(
                    c,
                    "UPDATE window_folders SET archived_at = NULL, name = ?2 WHERE id = ?1",
                    params![id, name],
                )?;
            }
            Some(_) => {}
            None => {
                run(
                    c,
                    "INSERT INTO window_folders (id, workspace, project, parent_id, kind, name) VALUES (?1, ?2, ?3, NULL, 'project', ?4)",
                    params![tting_task_manager_base::ids::new_id(), ws, pref, name],
                )?;
            }
        }
    }
    for (id, p, archived, _) in &existing {
        if !archived && !projects.iter().any(|(r, _)| r == p) {
            exec(
                c,
                "UPDATE window_folders SET archived_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?1",
                [id],
            )?;
        }
    }
    Ok(())
}

fn kind_exists(c: &Connection, ws: &str, kind: &str) -> AppResult<bool> {
    let n: i64 = scalar(
        c,
        "SELECT count(*) FROM window_folder_kinds WHERE id = ?1 AND (workspace IS NULL OR workspace = ?2)",
        params![kind, ws],
    )?;
    Ok(n > 0)
}

fn check_kind(c: &Connection, ws: &str, kind: &str) -> AppResult<()> {
    if kind == PROJECT || !kind_exists(c, ws, kind)? {
        return Err(bad("server.error.folder_kind", "folder kind"));
    }
    Ok(())
}

pub fn create_folder(
    c: &Connection,
    ws: &str,
    parent: Option<&str>,
    kind: &str,
    name: &str,
    emoji: Option<&str>,
) -> AppResult<String> {
    check_kind(c, ws, kind)?;
    let project = match parent {
        Some(p) => {
            let f = folder(c, p)?;
            if f.workspace != ws || f.archived {
                return Err(bad("server.error.folder_parent", "parent folder"));
            }
            f.project
        }
        None => None,
    };
    let id = tting_task_manager_base::ids::new_id();
    run(
        c,
        "INSERT INTO window_folders (id, workspace, project, parent_id, kind, name, emoji) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            ws,
            project,
            parent,
            kind,
            clean_name(name)?,
            emoji.filter(|e| !e.trim().is_empty())
        ],
    )?;
    Ok(id)
}

pub struct FolderPatch<'a> {
    pub name: Option<&'a str>,
    /// `Some(None)` 은 종류의 이모지로 돌린다.
    pub emoji: Option<Option<&'a str>>,
    pub kind: Option<&'a str>,
}

pub fn update_folder(c: &Connection, id: &str, p: &FolderPatch) -> AppResult<()> {
    let f = folder(c, id)?;
    if f.kind == PROJECT && (p.name.is_some() || p.kind.is_some()) {
        return Err(bad("server.error.folder_project_fixed", "project folder"));
    }
    if let Some(k) = p.kind {
        check_kind(c, &f.workspace, k)?;
    }
    let name = p.name.map(clean_name).transpose()?;
    run(
        c,
        "UPDATE window_folders SET name = coalesce(?2, name), kind = coalesce(?3, kind),
           emoji = CASE WHEN ?4 THEN ?5 ELSE emoji END,
           updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?1",
        params![
            id,
            name,
            p.kind,
            p.emoji.is_some(),
            p.emoji.flatten().filter(|e| !e.trim().is_empty())
        ],
    )?;
    Ok(())
}

/// 폴더와 그 아래 모든 폴더.
fn subtree(c: &Connection, id: &str) -> AppResult<Vec<String>> {
    all(
        c,
        "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION ALL SELECT f.id FROM window_folders f JOIN sub ON f.parent_id = sub.id)
         SELECT id FROM sub",
        [id],
        |r| r.get(0),
    )
}

fn tasks_in(c: &Connection, ids: &[String]) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    for x in ids {
        out.extend(all(
            c,
            "SELECT task_id FROM window_task_folders WHERE folder_id = ?1",
            [x],
            |r| r.get::<_, String>(0),
        )?);
    }
    Ok(out)
}

#[derive(Debug)]
pub struct Moved {
    pub project: Option<String>,
    /// `items.project` 가 폴더를 따라가야 하는 할 일.
    pub tasks: Vec<String>,
}

pub fn move_folder(c: &Connection, id: &str, parent: Option<&str>) -> AppResult<Moved> {
    let f = folder(c, id)?;
    if f.kind == PROJECT {
        return Err(bad(
            "server.error.folder_project_top",
            "project folders stay at the top",
        ));
    }
    let ids = subtree(c, id)?;
    let project = match parent {
        Some(p) => {
            let to = folder(c, p)?;
            if ids.iter().any(|x| x == p) {
                return Err(bad(
                    "server.error.folder_into_self",
                    "a folder cannot go into itself",
                ));
            }
            if to.workspace != f.workspace || to.archived {
                return Err(bad("server.error.folder_parent", "parent folder"));
            }
            to.project
        }
        None => None,
    };
    run(
        c,
        "UPDATE window_folders SET parent_id = ?2, updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?1",
        params![id, parent],
    )?;
    let mut tasks = Vec::new();
    if project != f.project {
        for x in &ids {
            run(
                c,
                "UPDATE window_folders SET project = ?2 WHERE id = ?1",
                params![x, project],
            )?;
        }
        tasks = tasks_in(c, &ids)?;
    }
    exec(
        c,
        "DELETE FROM window_icon_cells WHERE entry = ?1 AND container != ?2",
        params![
            format!("folder:{id}"),
            parent.map_or(DESKTOP.to_string(), |p| format!("folder:{p}"))
        ],
    )?;
    Ok(Moved { project, tasks })
}

/// `None` 은 workspace 맨 위. 할 일이 가져야 하는 project 를 돌려준다.
pub fn place_task(
    c: &Connection,
    task: &str,
    ws: &str,
    to: Option<&str>,
) -> AppResult<Option<String>> {
    let Some(f) = to else {
        unlink(c, task)?;
        return Ok(None);
    };
    let dest = folder(c, f)?;
    if dest.archived || dest.workspace != ws {
        return Err(bad("server.error.folder_parent", "parent folder"));
    }
    exec(
        c,
        "INSERT INTO window_task_folders (task_id, folder_id) VALUES (?1, ?2)
         ON CONFLICT (task_id) DO UPDATE SET folder_id = excluded.folder_id",
        params![task, f],
    )?;
    exec(
        c,
        "DELETE FROM window_icon_cells WHERE entry = ?1 AND container != ?2",
        params![format!("task:{task}"), format!("folder:{f}")],
    )?;
    Ok(dest.project)
}

pub fn unlink(c: &Connection, task: &str) -> AppResult<()> {
    exec(
        c,
        "DELETE FROM window_task_folders WHERE task_id = ?1",
        [task],
    )?;
    exec(
        c,
        "DELETE FROM window_icon_cells WHERE entry = ?1",
        [format!("task:{task}")],
    )?;
    Ok(())
}

/// 되돌린 할 일은 있던 폴더로 간다. 그 폴더가 보관됐으면 project 맨 위로.
pub fn restore_task(c: &Connection, task: &str) -> AppResult<()> {
    let live: Option<bool> = first(
        c,
        "SELECT f.archived_at IS NULL FROM window_task_folders t JOIN window_folders f ON f.id = t.folder_id WHERE t.task_id = ?1",
        [task],
        |r| r.get(0),
    )?;
    if live == Some(false) {
        unlink(c, task)?;
    }
    Ok(())
}

pub fn set_archived(c: &Connection, id: &str, archived: bool) -> AppResult<()> {
    let f = folder(c, id)?;
    if f.kind == PROJECT {
        return Err(bad("server.error.folder_project_fixed", "project folder"));
    }
    let parent_ok = match &f.parent_id {
        Some(p) => folder(c, p).map(|x| !x.archived).unwrap_or(false),
        None => true,
    };
    let parent = if archived || parent_ok {
        f.parent_id.clone()
    } else {
        project_top(c, &f)?
    };
    run(
        c,
        "UPDATE window_folders SET archived_at = CASE WHEN ?2 THEN CAST(unixepoch('subsec') * 1000 AS INTEGER) END,
           parent_id = ?3, updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?1",
        params![id, archived, parent],
    )?;
    Ok(())
}

fn project_top(c: &Connection, f: &Folder) -> AppResult<Option<String>> {
    let Some(p) = &f.project else { return Ok(None) };
    first(
        c,
        "SELECT id FROM window_folders WHERE workspace = ?1 AND kind = 'project' AND project = ?2 AND archived_at IS NULL",
        params![f.workspace, p],
        |r| r.get(0),
    )
}

/// 보관한 폴더나 빈 폴더만 지운다. 아래 폴더와 할 일 연결도 함께 지운다 (할 일은 남는다).
pub fn delete_folder(c: &Connection, id: &str) -> AppResult<()> {
    let f = folder(c, id)?;
    if f.kind == PROJECT {
        return Err(bad("server.error.folder_project_fixed", "project folder"));
    }
    let ids = subtree(c, id)?;
    if !f.archived && (ids.len() > 1 || !tasks_in(c, &ids)?.is_empty()) {
        return Err(bad("server.error.folder_not_empty", "folder is not empty"));
    }
    for x in ids.iter().rev() {
        exec(
            c,
            "DELETE FROM window_icon_cells WHERE entry = ?1 OR container = ?1",
            [format!("folder:{x}")],
        )?;
        exec(c, "DELETE FROM window_folders WHERE id = ?1", [x])?;
    }
    Ok(())
}

/// 아이콘을 칸에 둔다. 그 칸에 있던 것은 자리를 잃고 첫 빈칸으로 간다.
pub fn set_cell(
    c: &Connection,
    ws: &str,
    container: &str,
    entry: &str,
    x: i64,
    y: i64,
) -> AppResult<()> {
    if x < 0 || y < 0 || entry.is_empty() {
        return Err(AppError::invalid("cell"));
    }
    exec(
        c,
        "DELETE FROM window_icon_cells WHERE workspace = ?1 AND container = ?2 AND cell_x = ?3 AND cell_y = ?4 AND entry != ?5",
        params![ws, container, x, y, entry],
    )?;
    exec(
        c,
        "INSERT INTO window_icon_cells (workspace, container, entry, cell_x, cell_y) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (workspace, container, entry) DO UPDATE SET cell_x = excluded.cell_x, cell_y = excluded.cell_y",
        params![ws, container, entry, x, y],
    )?;
    Ok(())
}

pub fn create_kind(c: &Connection, ws: &str, name: &str, emoji: &str) -> AppResult<String> {
    if emoji.trim().is_empty() {
        return Err(AppError::invalid("emoji"));
    }
    let id = tting_task_manager_base::ids::new_id();
    exec(
        c,
        "INSERT INTO window_folder_kinds (id, workspace, name, emoji, sort) VALUES (?1, ?2, ?3, ?4, 100)",
        params![id, ws, clean_name(name)?, emoji.trim()],
    )?;
    Ok(id)
}

#[derive(Deserialize, Default)]
struct WsArgs {
    workspace: Option<String>,
}

#[derive(Deserialize)]
struct CreateArgs {
    workspace: Option<String>,
    parent_id: Option<String>,
    kind: Option<String>,
    name: String,
    emoji: Option<String>,
}

#[derive(Deserialize)]
struct UpdateArgs {
    id: String,
    name: Option<String>,
    /// `null` 은 종류의 이모지로 돌린다. 키가 없으면 그대로.
    #[serde(default, deserialize_with = "some")]
    emoji: Option<Option<String>>,
    kind: Option<String>,
}

fn some<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct MoveArgs {
    id: String,
    parent_id: Option<String>,
    #[serde(default, rename = "_via")]
    via: Via,
}

#[derive(Deserialize)]
struct ArchiveArgs {
    id: String,
    archived: Option<bool>,
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

#[derive(Deserialize)]
struct PlaceArgs {
    #[serde(rename = "ref")]
    r: String,
    folder_id: Option<String>,
    #[serde(default, rename = "_via")]
    via: Via,
}

#[derive(Deserialize)]
struct TaskArgs {
    #[serde(rename = "ref")]
    r: String,
}

#[derive(Deserialize)]
struct CellArgs {
    workspace: Option<String>,
    container: Option<String>,
    entry: String,
    x: i64,
    y: i64,
}

#[derive(Deserialize)]
struct KindArgs {
    workspace: Option<String>,
    name: String,
    emoji: String,
}

fn text(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

fn workspace_projects(ctx: &Ctx, ws: &str) -> Vec<(String, String)> {
    ctx.config()
        .workspaces
        .iter()
        .filter(|w| w.name == ws)
        .flat_map(|w| {
            w.projects
                .iter()
                .map(|p| (format!("{}/{}", w.name, p.name), p.name.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// 이름으로 찾을 폴더 하나 (보관한 폴더와 그 아래는 뺀다).
#[derive(Debug, Clone, PartialEq)]
pub struct NamedFolder {
    /// 아직 폴더를 만들지 않은 project 는 `None` (폴더 화면을 처음 열 때 맨 위에 생긴다)
    pub id: Option<String>,
    pub name: String,
    pub project: bool,
    /// 맨 위부터 바로 위 폴더까지의 이름
    pub trail: Vec<String>,
}

pub async fn named(ctx: &Ctx, workspace: Option<String>) -> AppResult<Vec<NamedFolder>> {
    let ws = workspace_or_default(ctx, workspace);
    let projects = workspace_projects(ctx, &ws);
    ctx.app_sqlite()?
        .read(move |c| named_in(c, &ws, &projects))
        .await
}

fn named_in(
    c: &Connection,
    ws: &str,
    projects: &[(String, String)],
) -> AppResult<Vec<NamedFolder>> {
    struct Row {
        id: String,
        parent: Option<String>,
        name: String,
        project: Option<String>,
    }
    let rows = all(
        c,
        "SELECT id, parent_id, name, CASE WHEN kind = ?2 THEN project END FROM window_folders
         WHERE workspace = ?1 AND archived_at IS NULL ORDER BY name",
        [ws, PROJECT],
        |r| {
            Ok(Row {
                id: r.get(0)?,
                parent: r.get(1)?,
                name: r.get(2)?,
                project: r.get(3)?,
            })
        },
    )?;
    let by: HashMap<&str, &Row> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let trail = |r: &Row| -> Option<Vec<String>> {
        let mut out = Vec::new();
        let mut at = r.parent.as_deref();
        while let Some(id) = at {
            let up = by.get(id).filter(|_| out.len() <= rows.len())?;
            out.insert(0, up.name.clone());
            at = up.parent.as_deref();
        }
        Some(out)
    };
    let mut out: Vec<NamedFolder> = rows
        .iter()
        .filter_map(|r| {
            Some(NamedFolder {
                id: Some(r.id.clone()),
                name: r.name.clone(),
                project: r.project.is_some(),
                trail: trail(r)?,
            })
        })
        .collect();
    for (key, name) in projects {
        if !rows.iter().any(|r| r.project.as_ref() == Some(key)) {
            out.push(NamedFolder {
                id: None,
                name: name.clone(),
                project: true,
                trail: Vec::new(),
            });
        }
    }
    Ok(out)
}

/// 폴더를 따라 `items.project` 를 맞춘다.
async fn retag(ctx: &Ctx, tasks: &[String], project: Option<&str>, via: &Via) -> AppResult<()> {
    let pool = ctx.app_sqlite()?;
    let patch = Patch {
        project: Some(project.unwrap_or_default().to_string()),
        ..Default::default()
    };
    for id in tasks {
        tasks::update(pool, id, &patch).await?;
        activity::record(
            pool,
            id,
            "update",
            &via.who(),
            json!({"fields": ["project"]}),
        )
        .await?;
    }
    if !tasks.is_empty() {
        ctx.events.changed("tasks");
    }
    Ok(())
}

async fn tree_of(ctx: &Arc<Ctx>, workspace: Option<String>) -> AppResult<Value> {
    let ws = workspace_or_default(ctx, workspace);
    let imported = import::from_plugin(ctx).await?;
    let projects = workspace_projects(ctx, &ws);
    let mut out = ctx
        .app_sqlite()?
        .write(move |tx| {
            sync_projects(tx, &ws, &projects)?;
            let mut v = tree(tx, &ws)?;
            let gone: Vec<String> = all(
                tx,
                "SELECT i.id FROM window_task_folders t JOIN items i ON i.id = t.task_id WHERE i.invalid_at IS NOT NULL",
                [],
                |r| r.get(0),
            )?;
            if let Some(links) = v["links"].as_array_mut() {
                links.retain(|l| !gone.iter().any(|id| l["task_id"] == id.as_str()));
            }
            Ok(v)
        })
        .await?;
    if let Some(n) = imported {
        out["imported"] = json!(n);
    }
    Ok(out)
}

pub(crate) fn rpc(ctx: &Arc<Ctx>, r: &mut Rpc) {
    r.handle(ctx, "folders.tree", |c, a: WsArgs| async move {
        tree_of(&c, a.workspace).await
    });
    r.handle(ctx, "folders.create", |c, a: CreateArgs| async move {
        let ws = workspace_or_default(&c, a.workspace.clone());
        let id = c
            .app_sqlite()?
            .write(move |tx| {
                create_folder(
                    tx,
                    &ws,
                    text(&a.parent_id),
                    text(&a.kind).unwrap_or(DEFAULT_KIND),
                    &a.name,
                    text(&a.emoji),
                )
            })
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"id": id}))
    });
    r.handle(ctx, "folders.update", |c, a: UpdateArgs| async move {
        c.app_sqlite()?
            .write(move |tx| {
                let p = FolderPatch {
                    name: a.name.as_deref(),
                    emoji: a.emoji.as_ref().map(|e| text(e)),
                    kind: text(&a.kind),
                };
                update_folder(tx, &a.id, &p)
            })
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true}))
    });
    r.handle(ctx, "folders.move", |c, a: MoveArgs| async move {
        let (id, parent) = (a.id.clone(), a.parent_id.clone());
        let moved = c
            .app_sqlite()?
            .write(move |tx| move_folder(tx, &id, text(&parent)))
            .await?;
        retag(&c, &moved.tasks, moved.project.as_deref(), &a.via).await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true, "retagged": moved.tasks.len()}))
    });
    r.handle(ctx, "folders.archive", |c, a: ArchiveArgs| async move {
        c.app_sqlite()?
            .write(move |tx| set_archived(tx, &a.id, a.archived.unwrap_or(true)))
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true}))
    });
    r.handle(ctx, "folders.delete", |c, a: IdArgs| async move {
        c.app_sqlite()?
            .write(move |tx| {
                // 지운 할 일만 든 폴더는 빈 폴더다
                for f in subtree(tx, &a.id)? {
                    exec(
                        tx,
                        "DELETE FROM window_task_folders WHERE folder_id = ?1
                               AND task_id IN (SELECT id FROM items WHERE invalid_at IS NOT NULL)",
                        [f],
                    )?;
                }
                delete_folder(tx, &a.id)
            })
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true}))
    });
    r.handle(ctx, "folders.place", |c, a: PlaceArgs| async move {
        let pool = c.app_sqlite()?;
        let task = tasks::get(pool, &parse_ref(&a.r)?).await?;
        let (id, ws, to) = (task.id.clone(), task.workspace.clone(), a.folder_id.clone());
        let project = pool
            .write(move |tx| place_task(tx, &id, &ws, text(&to)))
            .await?;
        if project != task.project {
            retag(
                &c,
                std::slice::from_ref(&task.id),
                project.as_deref(),
                &a.via,
            )
            .await?;
        }
        c.events.changed(SCOPE);
        Ok(json!({"ok": true, "project": project}))
    });
    r.handle(ctx, "folders.restore_task", |c, a: TaskArgs| async move {
        let id = parse_ref(&a.r)?;
        c.app_sqlite()?
            .write(move |tx| restore_task(tx, &id))
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true}))
    });
    r.handle(ctx, "folders.cell", |c, a: CellArgs| async move {
        let ws = workspace_or_default(&c, a.workspace.clone());
        c.app_sqlite()?
            .write(move |tx| {
                set_cell(
                    tx,
                    &ws,
                    text(&a.container).unwrap_or(DESKTOP),
                    &a.entry,
                    a.x,
                    a.y,
                )
            })
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"ok": true}))
    });
    r.handle(ctx, "folders.kind_create", |c, a: KindArgs| async move {
        let ws = workspace_or_default(&c, a.workspace.clone());
        let id = c
            .app_sqlite()?
            .write(move |tx| create_kind(tx, &ws, &a.name, &a.emoji))
            .await?;
        c.events.changed(SCOPE);
        Ok(json!({"id": id}))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "PRAGMA foreign_keys = ON; CREATE TABLE items (id TEXT PRIMARY KEY) STRICT;",
        )
        .unwrap();
        c.execute_batch(include_str!(
            "../../../../db/sqlite/app/0009_window_folders.sql"
        ))
        .unwrap();
        for t in ["t1", "t2"] {
            c.execute("INSERT INTO items (id) VALUES (?1)", [t])
                .unwrap();
        }
        c
    }

    fn projects() -> Vec<(String, String)> {
        vec![
            ("acme/web".into(), "web".into()),
            ("acme/api".into(), "api".into()),
        ]
    }

    fn project_folder(c: &Connection, p: &str) -> String {
        c.query_row(
            "SELECT id FROM window_folders WHERE kind = 'project' AND project = ?1",
            [p],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn key(e: AppError) -> &'static str {
        e.key().unwrap_or("")
    }

    #[test]
    fn projects_follow_settings() {
        let c = db();
        sync_projects(&c, "acme", &projects()).unwrap();
        sync_projects(&c, "acme", &projects()).unwrap();
        let t = tree(&c, "acme").unwrap();
        assert_eq!(t["folders"].as_array().unwrap().len(), 2);
        assert_eq!(t["kinds"].as_array().unwrap().len(), 6);
        sync_projects(&c, "acme", &projects()[..1]).unwrap();
        assert!(
            folder(&c, &project_folder(&c, "acme/api"))
                .unwrap()
                .archived
        );
        sync_projects(&c, "acme", &projects()).unwrap();
        assert!(
            !folder(&c, &project_folder(&c, "acme/api"))
                .unwrap()
                .archived,
            "돌아온 project 는 되살린다"
        );
        let web = project_folder(&c, "acme/web");
        assert_eq!(
            key(create_folder(&c, "acme", Some(&web), PROJECT, "x", None).unwrap_err()),
            "server.error.folder_kind"
        );
        let rename = FolderPatch {
            name: Some("y"),
            emoji: None,
            kind: None,
        };
        assert_eq!(
            key(update_folder(&c, &web, &rename).unwrap_err()),
            "server.error.folder_project_fixed"
        );
        let emoji = FolderPatch {
            name: None,
            emoji: Some(Some("🧪")),
            kind: None,
        };
        update_folder(&c, &web, &emoji).unwrap();
        assert_eq!(
            key(move_folder(&c, &web, None).unwrap_err()),
            "server.error.folder_project_top"
        );
        assert!(set_archived(&c, &web, true).is_err());
        assert!(delete_folder(&c, &web).is_err());
    }

    #[test]
    fn moving_carries_the_project_and_refuses_cycles() {
        let c = db();
        sync_projects(&c, "acme", &projects()).unwrap();
        let (web, api) = (
            project_folder(&c, "acme/web"),
            project_folder(&c, "acme/api"),
        );
        let epic = create_folder(&c, "acme", Some(&web), "epic", "Login", None).unwrap();
        let story = create_folder(&c, "acme", Some(&epic), "story", "Sign in", Some("🐞")).unwrap();
        assert_eq!(
            folder(&c, &story).unwrap().project.as_deref(),
            Some("acme/web")
        );
        assert_eq!(
            place_task(&c, "t1", "acme", Some(&story))
                .unwrap()
                .as_deref(),
            Some("acme/web")
        );
        assert_eq!(
            key(create_folder(&c, "acme", Some(&web), "epic", "Login", None).unwrap_err()),
            "server.error.folder_duplicate"
        );
        assert_eq!(
            key(move_folder(&c, &epic, Some(&story)).unwrap_err()),
            "server.error.folder_into_self"
        );
        assert!(move_folder(&c, &epic, Some(&epic)).is_err());
        let moved = move_folder(&c, &epic, Some(&api)).unwrap();
        assert_eq!(moved.project.as_deref(), Some("acme/api"));
        assert_eq!(moved.tasks, vec!["t1".to_string()]);
        assert_eq!(
            folder(&c, &story).unwrap().project.as_deref(),
            Some("acme/api")
        );
        assert!(
            move_folder(&c, &epic, Some(&api)).unwrap().tasks.is_empty(),
            "같은 project 면 할 일은 그대로"
        );
        assert_eq!(
            key(place_task(&c, "t2", "other", Some(&story)).unwrap_err()),
            "server.error.folder_parent"
        );
        assert_eq!(place_task(&c, "t1", "acme", None).unwrap(), None);
        assert!(
            tree(&c, "acme").unwrap()["links"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn archive_restore_and_delete() {
        let c = db();
        sync_projects(&c, "acme", &projects()).unwrap();
        let web = project_folder(&c, "acme/web");
        let epic = create_folder(&c, "acme", Some(&web), "epic", "E", None).unwrap();
        let story = create_folder(&c, "acme", Some(&epic), "story", "S", None).unwrap();
        place_task(&c, "t1", "acme", Some(&story)).unwrap();
        assert_eq!(
            key(delete_folder(&c, &epic).unwrap_err()),
            "server.error.folder_not_empty"
        );
        set_archived(&c, &epic, true).unwrap();
        set_archived(&c, &story, true).unwrap();
        restore_task(&c, "t1").unwrap();
        assert!(
            tree(&c, "acme").unwrap()["links"]
                .as_array()
                .unwrap()
                .is_empty(),
            "보관한 폴더의 할 일은 project 맨 위로"
        );
        set_archived(&c, &story, false).unwrap();
        assert_eq!(
            folder(&c, &story).unwrap().parent_id.as_deref(),
            Some(web.as_str()),
            "위 폴더가 보관돼 있으면 project 맨 위로"
        );
        delete_folder(&c, &epic).unwrap();
        assert!(folder(&c, &epic).is_err());
        let empty = create_folder(&c, "acme", None, "folder", "Empty", None).unwrap();
        delete_folder(&c, &empty).unwrap();
    }

    #[test]
    fn deleting_a_task_drops_its_link() {
        let c = db();
        let f = create_folder(&c, "acme", None, "folder", "F", None).unwrap();
        place_task(&c, "t1", "acme", Some(&f)).unwrap();
        c.execute("DELETE FROM items WHERE id = 't1'", []).unwrap();
        assert!(
            tree(&c, "acme").unwrap()["links"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn cells_swap_out_the_previous_icon() {
        let c = db();
        set_cell(&c, "acme", DESKTOP, "task:a", 0, 0).unwrap();
        set_cell(&c, "acme", DESKTOP, "task:b", 0, 0).unwrap();
        let t = tree(&c, "acme").unwrap();
        let cells = t["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0]["entry"], "task:b");
        assert!(set_cell(&c, "acme", DESKTOP, "task:b", -1, 0).is_err());
    }

    #[test]
    fn custom_kinds_belong_to_one_workspace() {
        let c = db();
        let k = create_kind(&c, "acme", "Auth bugs", "🐞").unwrap();
        let f = create_folder(&c, "acme", None, &k, "Tokens", None).unwrap();
        assert_eq!(folder(&c, &f).unwrap().kind, k);
        assert!(create_folder(&c, "other", None, &k, "x", None).is_err());
        assert!(create_kind(&c, "acme", " ", "🐞").is_err());
        assert_eq!(
            key(create_folder(&c, "acme", None, "folder", "  ", None).unwrap_err()),
            "server.error.folder_name"
        );
    }
}
