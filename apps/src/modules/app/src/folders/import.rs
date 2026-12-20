//! `folders` 플러그인(0.1.x)이 자기 SQLite 파일에 두던 폴더 자료를 app.sqlite 로 한 번 옮긴다.
//! 원본 파일은 읽기 전용으로만 열고 지우지 않는다.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, OpenFlags, params};
use tting_task_manager_db::{Ms, all, db_err, exec, first, scalar};
use tting_task_manager_runtime::Ctx;

const SOURCE: &str = "plugin:folders";
const PLUGIN_ID: &str = "folders";
const RENAME_TRIES: usize = 50;

struct FolderRow {
    id: String,
    workspace: String,
    project: Option<String>,
    parent_id: Option<String>,
    kind: String,
    name: String,
    emoji: Option<String>,
    archived_at: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

#[derive(Default)]
struct Data {
    kinds: Vec<(String, String, Option<String>, String, i64)>,
    folders: Vec<FolderRow>,
    links: Vec<(String, String)>,
    cells: Vec<(String, String, String, i64, i64)>,
}

/// 옮긴 폴더 수. 옮길 것이 없거나 이미 옮겼으면 `None`. 실패해도 폴더 화면은 뜬다 (다음에 다시 해 본다).
pub(super) async fn from_plugin(ctx: &Arc<Ctx>) -> AppResult<Option<usize>> {
    let file = ctx.paths.plugin_db_file(PLUGIN_ID);
    if !file.is_file() {
        return Ok(None);
    }
    let db = ctx.app_sqlite()?;
    let done: i64 = db
        .read(|c| {
            scalar(
                c,
                "SELECT count(*) FROM window_folder_imports WHERE source = ?1",
                [SOURCE],
            )
        })
        .await?;
    if done > 0 {
        return Ok(None);
    }
    let read = tokio::task::spawn_blocking(move || read_plugin(&file))
        .await
        .map_err(AppError::internal)?;
    let moved = match read {
        Ok(data) => db.write(move |tx| copy_in(tx, &data)).await,
        Err(e) => Err(e),
    };
    match moved {
        Ok(n) => {
            tracing::info!(folders = n, "moved folders plugin data into app.sqlite");
            ctx.events.changed("folders");
            Ok(Some(n))
        }
        Err(e) => {
            tracing::warn!(error = %e, "moving folders plugin data failed");
            Ok(None)
        }
    }
}

fn read_plugin(path: &Path) -> AppResult<Data> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db_err)?;
    let has: i64 = scalar(
        &c,
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'window_folders'",
        [],
    )?;
    if has == 0 {
        return Ok(Data::default());
    }
    Ok(Data {
        kinds: all(
            &c,
            "SELECT id, workspace, name, emoji, sort FROM window_folder_kinds WHERE workspace IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?,
        folders: all(
            &c,
            "SELECT id, workspace, project, parent_id, kind, name, emoji, archived_at, created_at, updated_at FROM window_folders",
            [],
            |r| {
                Ok(FolderRow {
                    id: r.get(0)?,
                    workspace: r.get(1)?,
                    project: r.get(2)?,
                    parent_id: r.get(3)?,
                    kind: r.get(4)?,
                    name: r.get(5)?,
                    emoji: r.get(6)?,
                    archived_at: r.get(7)?,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                })
            },
        )?,
        links: all(
            &c,
            "SELECT task_id, folder_id FROM window_task_folders",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?,
        cells: all(
            &c,
            "SELECT workspace, container, entry, cell_x, cell_y FROM window_icon_cells",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?,
    })
}

/// 위 폴더가 먼저 오게 줄 세운다. 위 폴더가 없는 줄은 맨 위로 본다.
fn parents_first(rows: &[FolderRow]) -> Vec<&FolderRow> {
    let known: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    let mut out: Vec<&FolderRow> = Vec::with_capacity(rows.len());
    let mut placed: Vec<&str> = Vec::new();
    while out.len() < rows.len() {
        let before = out.len();
        for r in rows {
            let ready = r
                .parent_id
                .as_deref()
                .is_none_or(|p| placed.contains(&p) || !known.contains(&p));
            if ready && !placed.contains(&r.id.as_str()) {
                placed.push(&r.id);
                out.push(r);
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

fn insert_folder(
    c: &Connection,
    r: &FolderRow,
    parent: Option<&str>,
    name: &str,
) -> Result<usize, tting_task_manager_db::rusqlite::Error> {
    c.execute(
        "INSERT INTO window_folders (id, workspace, project, parent_id, kind, name, emoji, archived_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![r.id, r.workspace, r.project, parent, r.kind, name, r.emoji, r.archived_at, r.created_at, r.updated_at],
    )
}

fn copy_in(c: &Connection, d: &Data) -> AppResult<usize> {
    for (id, ws, name, emoji, sort) in &d.kinds {
        exec(
            c,
            "INSERT OR IGNORE INTO window_folder_kinds (id, workspace, name, emoji, sort) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, ws, name, emoji, sort],
        )?;
    }
    let mut map: HashMap<&str, String> = HashMap::new();
    let mut added = 0;
    for r in parents_first(&d.folders) {
        let parent = r.parent_id.as_deref().and_then(|p| map.get(p).cloned());
        let same: Option<String> = if r.kind == super::PROJECT {
            first(
                c,
                "SELECT id FROM window_folders WHERE workspace = ?1 AND kind = 'project' AND project IS ?2",
                params![r.workspace, r.project],
                |x| x.get(0),
            )?
        } else {
            first(
                c,
                "SELECT id FROM window_folders WHERE id = ?1",
                [&r.id],
                |x| x.get(0),
            )?
        };
        if let Some(id) = same {
            if r.emoji.is_some() {
                exec(
                    c,
                    "UPDATE window_folders SET emoji = coalesce(emoji, ?2) WHERE id = ?1",
                    params![id, r.emoji],
                )?;
            }
            map.insert(&r.id, id);
            continue;
        }
        let mut done = false;
        for n in 1..=RENAME_TRIES {
            let name = if n == 1 {
                r.name.clone()
            } else {
                format!("{} {n}", r.name)
            };
            match insert_folder(c, r, parent.as_deref(), &name) {
                Ok(_) => {
                    done = true;
                    break;
                }
                Err(tting_task_manager_db::rusqlite::Error::SqliteFailure(f, _))
                    if f.code
                        == tting_task_manager_db::rusqlite::ErrorCode::ConstraintViolation => {}
                Err(e) => return Err(db_err(e)),
            }
        }
        if done {
            added += 1;
            map.insert(&r.id, r.id.clone());
        }
    }
    let mut links = 0;
    for (task, folder) in &d.links {
        let Some(to) = map.get(folder.as_str()) else {
            continue;
        };
        links += exec(
            c,
            "INSERT INTO window_task_folders (task_id, folder_id) SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM items WHERE id = ?1)
             ON CONFLICT (task_id) DO NOTHING",
            params![task, to],
        )?;
    }
    let mapped = |key: &str| match key.strip_prefix("folder:") {
        Some(id) => map.get(id).map(|n| format!("folder:{n}")),
        None => Some(key.to_string()),
    };
    for (ws, container, entry, x, y) in &d.cells {
        let (Some(container), Some(entry)) = (mapped(container), mapped(entry)) else {
            continue;
        };
        exec(
            c,
            "INSERT OR IGNORE INTO window_icon_cells (workspace, container, entry, cell_x, cell_y) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ws, container, entry, x, y],
        )?;
    }
    exec(
        c,
        "INSERT INTO window_folder_imports (source, imported_at, folders, links) VALUES (?1, ?2, ?3, ?4)",
        params![SOURCE, Ms::now(), added as i64, links as i64],
    )?;
    Ok(added)
}
