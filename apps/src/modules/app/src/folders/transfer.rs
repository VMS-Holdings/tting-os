//! 할 일 폴더 내보내기와 가져오기. 아이콘 자리는 화면에서만 뜻이 있어 내지 않는다.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Ms, RowExt, all, exec, first, scalar};
use tting_task_manager_transfer::{
    Kind, Mode, Outcome, Page, PageBuilder, newer, resolve, set_alias,
};

use super::{DEFAULT_KIND, PROJECT, clean_name, run};
use crate::tasks;

const KIND_EMOJI: &str = "📁";

/// 부모가 먼저 오게 낸다.
pub fn page(c: &Connection, after: Option<&str>, budget: usize) -> AppResult<Page> {
    let mut at: i64 = after.and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut out = PageBuilder::new(Kind::Folder, budget);
    let rows = all(
        c,
        "WITH RECURSIVE t (id, depth) AS (
           SELECT id, 0 FROM window_folders WHERE parent_id IS NULL
           UNION ALL SELECT f.id, t.depth + 1 FROM window_folders f JOIN t ON f.parent_id = t.id)
         SELECT f.id, f.workspace, f.project, f.parent_id, f.name, f.emoji, f.archived_at, f.created_at, f.updated_at,
                k.id AS kind, k.name AS kind_name, k.emoji AS kind_emoji, k.workspace IS NULL AS preset
         FROM t JOIN window_folders f ON f.id = t.id JOIN window_folder_kinds k ON k.id = f.kind
         ORDER BY t.depth, f.id LIMIT -1 OFFSET ?1",
        [at],
        |r| {
            let preset: bool = r.get("preset")?;
            let kind: String = r.get(if preset { "kind" } else { "kind_name" })?;
            let emoji: Option<String> = r.get("kind_emoji")?;
            Ok(json!({
                "id": r.get::<_, String>("id")?, "name": r.get::<_, String>("name")?, "kind": kind,
                "kind_emoji": emoji.filter(|_| !preset), "emoji": r.get::<_, Option<String>>("emoji")?,
                "parent": r.get::<_, Option<String>>("parent_id")?, "workspace": r.get::<_, String>("workspace")?,
                "project": r.get::<_, Option<String>>("project")?, "archived_at": r.time_opt("archived_at")?,
                "created_at": r.time("created_at")?, "updated_at": r.time("updated_at")?,
            }))
        },
    )?;
    for mut v in rows {
        let tasks: Vec<String> = all(
            c,
            "SELECT t.task_id FROM window_task_folders t JOIN items i ON i.id = t.task_id
             WHERE t.folder_id = ?1 AND i.invalid_at IS NULL ORDER BY t.task_id",
            [v["id"].as_str()],
            |r| r.get(0),
        )?;
        v["tasks"] = json!(tasks);
        at += 1;
        if !out.push(v) {
            return Ok(out.finish(Some(at.to_string())));
        }
    }
    Ok(out.finish(None))
}

/// 어떤 순서로 와도 부모를 먼저 넣는다.
pub fn parents_first(list: Vec<Value>) -> Vec<Value> {
    fn visit(i: usize, up: &[Option<usize>], seen: &mut HashSet<usize>, out: &mut Vec<usize>) {
        if seen.insert(i) {
            if let Some(p) = up[i] {
                visit(p, up, seen, out);
            }
            out.push(i);
        }
    }
    let at: HashMap<&str, usize> = list
        .iter()
        .enumerate()
        .filter_map(|(i, v)| Some((v["id"].as_str()?, i)))
        .collect();
    let up: Vec<Option<usize>> = list
        .iter()
        .map(|v| at.get(v["parent"].as_str()?).copied())
        .collect();
    let (mut seen, mut order) = (HashSet::new(), Vec::new());
    for i in 0..list.len() {
        visit(i, &up, &mut seen, &mut order);
    }
    order.into_iter().map(|i| list[i].clone()).collect()
}

#[derive(Deserialize)]
struct In {
    id: String,
    name: String,
    kind: Option<String>,
    kind_emoji: Option<String>,
    emoji: Option<String>,
    parent: Option<String>,
    workspace: Option<String>,
    project: Option<String>,
    archived_at: Option<DateTime<Utc>>,
    #[serde(default)]
    tasks: Vec<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

/// 견주고 쓰는 칸.
#[derive(PartialEq)]
struct Here {
    name: String,
    kind: String,
    emoji: Option<String>,
    parent: Option<String>,
    project: Option<String>,
    archived: bool,
}

/// 처음부터 있는 종류의 id, 또는 직접 만든 종류의 이름.
fn kind_id(c: &Connection, ws: &str, kind: &str, emoji: Option<&str>) -> AppResult<String> {
    let found = first(
        c,
        "SELECT id FROM window_folder_kinds WHERE (id = ?1 AND workspace IS NULL) OR (name = ?1 AND workspace = ?2)",
        [kind, ws],
        |r| r.get(0),
    )?;
    match found {
        Some(id) => Ok(id),
        None => super::create_kind(c, ws, kind, emoji.unwrap_or(KIND_EMOJI)),
    }
}

/// `workspace` 는 레코드에 없을 때 넣을 곳.
pub fn import(tx: &Transaction<'_>, v: &Value, mode: Mode, workspace: &str) -> AppResult<Outcome> {
    let f: In = serde_json::from_value(tting_task_manager_scrub::scrub_value(v))?;
    let ws = f.workspace.as_deref().unwrap_or(workspace);
    tasks::check_workspace_name(ws)?;
    let project = f.project.as_deref().filter(|p| !p.is_empty());
    let kind = f.kind.as_deref().unwrap_or(DEFAULT_KIND);
    let of_project = kind == PROJECT;
    if of_project && project.is_none() {
        return Err(AppError::invalid("a project folder needs `project`"));
    }
    // 부모가 기간 밖이라 오지 않았으면 맨 위에 둔다
    let parent = f.parent.as_deref().map(|p| resolve(tx, Kind::Folder, p));
    let parent: Option<String> = match parent.transpose()? {
        Some(p) => first(
            tx,
            "SELECT id FROM window_folders WHERE id = ?1 AND workspace = ?2",
            [p.as_str(), ws],
            |r| r.get(0),
        )?,
        None => None,
    };
    let want = Here {
        name: clean_name(&f.name)?,
        kind: kind_id(tx, ws, kind, f.kind_emoji.as_deref())?,
        emoji: f.emoji.filter(|e| !e.trim().is_empty()),
        parent,
        project: project.map(str::to_string),
        archived: f.archived_at.is_some(),
    };
    let mut id = resolve(tx, Kind::Folder, &f.id)?;
    let mut ours = here(tx, &id)?;
    if ours.is_none()
        && let Some(twin) = twin(tx, ws, &want)?
    {
        set_alias(tx, Kind::Folder, &f.id, &twin)?;
        ours = here(tx, &twin)?;
        id = twin;
    }
    let outcome = match &ours {
        None => Outcome::Created,
        // project 폴더는 설정의 project 를 따른다
        Some(_) if of_project => Outcome::Unchanged,
        Some((o, _)) if *o == want => Outcome::Unchanged,
        Some((_, at)) => newer(mode, f.updated_at, Some(*at)).unwrap_or(Outcome::Updated),
    };
    let at = f.updated_at.or(f.created_at).unwrap_or_else(Utc::now);
    if matches!(outcome, Outcome::Created | Outcome::Updated) {
        run(
            tx,
            "INSERT INTO window_folders (id, workspace, project, parent_id, kind, name, emoji, archived_at, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT (id) DO UPDATE SET project = excluded.project, parent_id = excluded.parent_id, kind = excluded.kind,
               name = excluded.name, emoji = excluded.emoji, archived_at = excluded.archived_at, updated_at = excluded.updated_at",
            params![
                id, ws, want.project, want.parent, want.kind, want.name, want.emoji, f.archived_at.map(Ms),
                Ms(f.created_at.unwrap_or(at)), Ms(at),
            ],
        )?;
    }
    let mut placed = 0;
    for t in &f.tasks {
        placed += place(tx, t, &id, want.project.as_deref(), mode)?;
    }
    Ok(match outcome {
        Outcome::Unchanged if placed > 0 => Outcome::Updated,
        o => o,
    })
}

fn here(c: &Connection, id: &str) -> AppResult<Option<(Here, DateTime<Utc>)>> {
    first(
        c,
        "SELECT name, kind, emoji, parent_id, project, archived_at IS NOT NULL AS archived, updated_at
         FROM window_folders WHERE id = ?1",
        [id],
        |r| {
            let h = Here {
                name: r.get("name")?,
                kind: r.get("kind")?,
                emoji: r.get("emoji")?,
                parent: r.get("parent_id")?,
                project: r.get("project")?,
                archived: r.get("archived")?,
            };
            Ok((h, r.time("updated_at")?))
        },
    )
}

/// 같은 자리의 같은 이름, project 폴더면 같은 project.
fn twin(c: &Connection, ws: &str, f: &Here) -> AppResult<Option<String>> {
    if f.kind == PROJECT {
        return first(
            c,
            "SELECT id FROM window_folders WHERE workspace = ?1 AND kind = ?2 AND project = ?3",
            params![ws, PROJECT, f.project],
            |r| r.get(0),
        );
    }
    first(
        c,
        "SELECT id FROM window_folders WHERE workspace = ?1 AND project IS ?2 AND parent_id IS ?3 AND name = ?4",
        params![ws, f.project, f.parent, f.name],
        |r| r.get(0),
    )
}

/// 이미 다른 폴더에 든 할 일은 `overwrite` 일 때만 옮긴다. 옮겼으면 1.
fn place(
    tx: &Transaction<'_>,
    task: &str,
    folder: &str,
    project: Option<&str>,
    mode: Mode,
) -> AppResult<usize> {
    let id = resolve(tx, Kind::Task, task)?;
    let known: bool = scalar(
        tx,
        "SELECT EXISTS (SELECT 1 FROM items WHERE id = ?1)",
        [&id],
    )?;
    if !known {
        return Ok(0);
    }
    let sql = match mode {
        Mode::Overwrite => {
            "INSERT INTO window_task_folders (task_id, folder_id) VALUES (?1, ?2)
             ON CONFLICT (task_id) DO UPDATE SET folder_id = excluded.folder_id WHERE folder_id <> excluded.folder_id"
        }
        _ => {
            "INSERT INTO window_task_folders (task_id, folder_id) VALUES (?1, ?2) ON CONFLICT DO NOTHING"
        }
    };
    let placed = exec(tx, sql, [id.as_str(), folder])?;
    if placed > 0 {
        let moved = exec(
            tx,
            "UPDATE items SET project = ?2 WHERE id = ?1 AND project IS NOT ?2",
            params![id, project],
        )?;
        if moved > 0 {
            tasks::touched(tx, &id)?;
        }
    }
    Ok(placed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parent_comes_before_its_children() {
        let list = |ids: &[(&str, &str)]| -> Vec<Value> {
            let one = |(id, p): &(&str, &str)| json!({"id": id, "parent": p});
            ids.iter().map(one).collect()
        };
        let ids = |v: Vec<Value>| -> Vec<String> {
            let id = |x: &Value| x["id"].as_str().unwrap().to_string();
            v.iter().map(id).collect()
        };
        let mixed = list(&[("c", "b"), ("a", ""), ("b", "a"), ("x", "gone")]);
        assert_eq!(ids(parents_first(mixed)), ["a", "b", "c", "x"]);
        // 잘못 만든 자료가 맴돌아도 끝난다
        let ring = list(&[("a", "b"), ("b", "a")]);
        assert_eq!(parents_first(ring).len(), 2);
    }
}
