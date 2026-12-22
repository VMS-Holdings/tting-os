//! `/mcp` 와 `/mcp/connect` 가 같이 내는 자료 도구. 설명은 `skills/app-sessions/shared-mcp-tools/SKILL.md`.
//! 자원마다 읽기 하나 · 고치기 하나(`action`)로 묶는다: 서버 하나에 도구가 100개를 넘으면 받지 않는 클라이언트가 있다.

use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::{
    Arg, ToolOutput, ToolRegistry, arg, array_of, boolean, enumeration, integer, limit_arg,
    list_limit, object, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::Rpc;

use crate::{Connect, Forward, count, register_forwards, signed};

/// 첨부 하나의 크기.
const FILE_MAX: u64 = 50 * 1024 * 1024;
/// `files.put` 에 한 번에 싣는 크기.
const CHUNK: usize = 4 * 1024 * 1024;
const SCRUMS: [&str; 2] = ["morning", "evening"];
const PERIODS: [&str; 5] = ["weekly", "monthly", "quarterly", "morning", "evening"];

/// 고치기 도구의 동작 하나: (이름, RPC, 꼭 있어야 하는 인자).
type Act = (&'static str, &'static str, &'static [&'static str]);

/// `action` 하나로 RPC 를 고르는 도구. 나머지 인자는 그대로 넘긴다.
struct Edit {
    tool: &'static str,
    acts: &'static [Act],
    args: Vec<Arg>,
}

const NOTE_ACTS: &[Act] = &[
    ("create", "note.create", &["title"]),
    ("save", "note.save", &["path"]),
    ("move", "note.move", &["path"]),
    ("delete", "note.delete", &["path"]),
    ("restore", "note.restore", &["id"]),
    ("purge", "note.purge", &["id"]),
    ("empty_trash", "note.empty_trash", &[]),
    ("add_image", "note.add_image", &["path", "file"]),
];
const FOLDER_ACTS: &[Act] = &[
    ("create", "folders.create", &["name"]),
    ("update", "folders.update", &["id"]),
    ("move", "folders.move", &["id"]),
    ("archive", "folders.archive", &["id"]),
    ("delete", "folders.delete", &["id"]),
    ("place_task", "folders.place", &["ref"]),
    ("restore_task", "folders.restore_task", &["ref"]),
    ("create_kind", "folders.kind_create", &["name", "emoji"]),
];
const TASK_ACTS: &[Act] = &[
    ("delete", "app.delete", &["ref"]),
    ("merge", "app.merge", &["ref", "merge"]),
    ("undo", "app.undo", &["ref"]),
    ("from_source", "app.to_task", &["source", "key"]),
    ("delete_run", "runs.delete", &["run"]),
    ("undelete_run", "runs.undelete", &["run"]),
];
const FILE_ACTS: &[Act] = &[
    ("attach", "files.attach", &["task", "path"]),
    ("remove", "files.remove", &["id"]),
];
const COMMENT_ACTS: &[Act] = &[
    ("add", "preview.add", &["preview", "body"]),
    ("edit", "preview.edit", &["id", "body"]),
    ("remove", "preview.remove", &["id"]),
    ("send", "preview.send", &["task"]),
];
const PERSON_ACTS: &[Act] = &[
    ("set_group", "app.person_group", &["handle"]),
    ("set_id", "app.person_id", &["handle", "field"]),
];
const WATCH_ACTS: &[Act] = &[
    ("add", "watch.add", &["ref"]),
    ("set", "watch.set", &["ref", "state"]),
    ("check_now", "watch.check_now", &["id"]),
];
const VAULT_ACTS: &[Act] = &[
    ("save", "vault.save", &["name"]),
    ("set_default", "vault.set_default", &["name"]),
    ("delete", "vault.delete", &["name"]),
];
const WORKSPACE_ACTS: &[Act] = &[
    ("create", "workspaces.create", &["name"]),
    ("rename", "workspaces.rename", &["name", "to"]),
    ("delete", "workspaces.delete", &["name"]),
    ("create_project", "projects.create", &["name", "source"]),
    ("rename_project", "projects.rename", &["project", "name"]),
    ("delete_project", "projects.delete", &["project"]),
    ("sync_projects", "projects.sync", &[]),
];
const AUTOMATION_ACTS: [&str; 3] = ["save", "delete", "run_now"];

/// 예약 하나의 종류마다: 목록 · 저장 · 지우기 RPC, 고칠 때 그대로 두는 칸, 새로 만들 때의 값.
struct Automation {
    kind: &'static str,
    list: &'static str,
    save: &'static str,
    delete: &'static str,
    /// 도구의 `text` 가 들어가는 칸
    text: &'static str,
    keep: &'static [&'static str],
}

const AUTOMATIONS: [Automation; 2] = [
    Automation {
        kind: "run",
        list: "schedules.list",
        save: "schedules.save",
        delete: "schedules.delete",
        text: "note",
        keep: &["title", "note", "enabled", "role", "model", "recur"],
    },
    Automation {
        kind: "prompt",
        list: "jobs.list",
        save: "jobs.save",
        delete: "jobs.delete",
        text: "prompt",
        keep: &[
            "title", "prompt", "recur", "model", "effort", "tools", "notify", "enabled",
        ],
    },
];

fn names(acts: &[Act]) -> Vec<&'static str> {
    acts.iter().map(|a| a.0).collect()
}

fn missing(a: &Value, k: &str) -> bool {
    match &a[k] {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(l) => l.is_empty(),
        _ => false,
    }
}

fn need(action: &str, a: &Value, keys: &[&str]) -> AppResult<()> {
    let left: Vec<&str> = keys.iter().copied().filter(|k| missing(a, k)).collect();
    if left.is_empty() {
        return Ok(());
    }
    Err(AppError::invalid(format!(
        "`{action}` needs {}",
        left.join(", ")
    )))
}

/// 고른 동작의 RPC 와, `action` 을 뺀 인자.
fn pick(acts: &[Act], mut a: Value) -> AppResult<(&'static str, &'static str, Value)> {
    let action = require_str(&a, "action")?;
    let (name, method, keys) = acts
        .iter()
        .find(|x| x.0 == action)
        .ok_or_else(|| AppError::invalid(format!("unknown action: {action}")))?;
    need(name, &a, keys)?;
    if let Some(m) = a.as_object_mut() {
        m.remove("action");
    }
    Ok((name, method, a))
}

fn mime_of(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str());
    match ext.map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("txt" | "md" | "log") => "text/plain",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("html" | "htm") => "text/html",
        _ => "application/octet-stream",
    }
}

async fn read_file(path: &str) -> AppResult<(String, &'static str, Vec<u8>)> {
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(AppError::invalid(format!("give an absolute path: {path}")));
    }
    let meta = tokio::fs::metadata(p)
        .await
        .map_err(|_| AppError::invalid(format!("file not found: {path}")))?;
    if !meta.is_file() || meta.len() > FILE_MAX {
        return Err(AppError::invalid(format!(
            "not a file of {} MB or less: {path}",
            FILE_MAX / 1024 / 1024
        )));
    }
    let data = tokio::fs::read(p).await.map_err(AppError::internal)?;
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    Ok((name.into_owned(), mime_of(p), data))
}

/// 파일을 조각으로 올리고 그 id 를 돌려준다.
async fn upload(c: &Connect, path: &str) -> AppResult<Value> {
    let (name, mime, data) = read_file(path).await?;
    let mut id = Value::Null;
    let mut offset = 0;
    loop {
        let part = &data[offset..data.len().min(offset + CHUNK)];
        let f = c
            .rpc
            .call(
                "files.put",
                json!({"id": id, "name": name, "mime": mime, "offset": offset, "data": STANDARD.encode(part)}),
            )
            .await?;
        id = f["id"].clone();
        offset += part.len();
        if offset >= data.len() {
            return Ok(id);
        }
    }
}

/// 도구 인자를 RPC 인자로 바꾼다. 여기 없는 동작은 이름이 같다.
async fn reshape(c: &Connect, method: &str, mut a: Value) -> AppResult<Value> {
    Ok(match method {
        "note.add_image" => {
            let (_, mime, data) = read_file(require_str(&a, "file")?).await?;
            json!({"path": a["path"], "mime": mime, "data": STANDARD.encode(data)})
        }
        "files.attach" => {
            let id = upload(c, require_str(&a, "path")?).await?;
            json!({"task": a["task"], "files": [id]})
        }
        "app.merge" => json!({"keep": a["ref"], "merge": a["merge"]}),
        "app.to_task" => {
            let kind = require_str(&a, "source")?;
            let slot = match kind {
                "memo" => "ref",
                "mail" => "id",
                "note" => "path",
                x => return Err(AppError::invalid(format!("unknown source: {x}"))),
            };
            let mut v = json!({"from": {"kind": kind}, "tasks": a["tasks"].as_array().cloned().unwrap_or_default(), "workspace": a["workspace"]});
            v["from"][slot] = a["key"].take();
            v
        }
        _ => a,
    })
}

fn edits() -> Vec<Edit> {
    vec![
        Edit {
            tool: "manage_task",
            acts: TASK_ACTS,
            args: vec![
                arg("ref", string()),
                arg("run", string()),
                arg("merge", array_of(string())),
                arg("source", enumeration(&["memo", "mail", "note"])),
                arg("key", string()),
                arg("tasks", array_of(object())),
                arg("workspace", string()),
            ],
        },
        Edit {
            tool: "edit_note",
            acts: NOTE_ACTS,
            args: vec![
                arg("path", string()),
                arg("title", string()),
                arg("body", string()),
                arg("icon", string()),
                arg("revision", string()),
                arg("parent", string()),
                arg("before", string()),
                arg("id", string()),
                arg("file", string()),
            ],
        },
        Edit {
            tool: "edit_folder",
            acts: FOLDER_ACTS,
            args: vec![
                arg("id", string()),
                arg("name", string()),
                arg("kind", string()),
                arg("emoji", string()),
                arg("parent_id", string()),
                arg("archived", boolean()),
                arg("ref", string()),
                arg("folder_id", string()),
                arg("workspace", string()),
            ],
        },
        Edit {
            tool: "edit_file",
            acts: FILE_ACTS,
            args: vec![
                arg("task", string()),
                arg("path", string()),
                arg("id", string()),
            ],
        },
        Edit {
            tool: "edit_preview_comment",
            acts: COMMENT_ACTS,
            args: vec![
                arg("preview", string()),
                arg("body", string()),
                arg("quote", string()),
                arg("anchor", string()),
                arg("page", integer()),
                arg("id", string()),
                arg("task", string()),
                arg("ids", array_of(string())),
                arg("to", string()),
                arg("text", string()),
            ],
        },
        Edit {
            tool: "edit_person",
            acts: PERSON_ACTS,
            args: vec![
                arg("handle", string()),
                arg("group", string()),
                arg("field", string()),
                arg("value", string()),
            ],
        },
        Edit {
            tool: "edit_watch",
            acts: WATCH_ACTS,
            args: vec![
                arg("ref", string()),
                arg("url", string()),
                arg("state", string()),
                arg("id", string()),
            ],
        },
        Edit {
            tool: "edit_vault",
            acts: VAULT_ACTS,
            args: vec![arg("name", string()), arg("title", string())],
        },
        Edit {
            tool: "edit_workspace",
            acts: WORKSPACE_ACTS,
            args: vec![
                arg("name", string()),
                arg("to", string()),
                arg("workspace", string()),
                arg("project", string()),
                arg("source", enumeration(&["git", "folder", "empty"])),
                arg("url", string()),
                arg("branch", string()),
                arg("path", string()),
            ],
        },
    ]
}

/// 에이전트에게 주는 「확인할 지식」: 사람이 고를 충돌만. 저절로 저장될 후보는 싣지 않는다.
fn conflicts_only(v: Value) -> Value {
    let conflicts = v
        .get("conflicts")
        .filter(|c| c.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    json!({ "conflicts": conflicts })
}

/// 사람이 고를 충돌 수.
fn pending_summary(v: &Value) -> String {
    format!(
        "{} conflicts to pick",
        v["conflicts"].as_array().map_or(0, Vec::len)
    )
}

fn forwards() -> Vec<Forward> {
    vec![
        ("get_note", "note.get", vec![req("path", string())], |v| {
            v["title"].as_str().unwrap_or_default().into()
        }),
        (
            "get_knowledge",
            "knowledge.node",
            vec![req("key", string())],
            |_| "Knowledge entry".into(),
        ),
        ("list_notices", "notices.list", vec![limit_arg()], |v| {
            format!("{} notices", count(v))
        }),
        (
            "mark_notices_read",
            "notices.read",
            vec![arg("id", string())],
            |_| "Marked as read".into(),
        ),
        (
            "search_market",
            "market.search",
            vec![
                arg("q", string()),
                arg("kind", enumeration(&["AGENT", "SKILL", "WORKFLOW"])),
                arg("category", string()),
                arg("sort", enumeration(&["LATEST", "POPULAR"])),
                arg("cursor", string()),
                limit_arg(),
            ],
            |v| format!("{} items", count(v)),
        ),
        (
            "save_scrum",
            "app.scrum_save",
            vec![
                req("kind", enumeration(&SCRUMS)),
                req("text", string()),
                arg("handle", string()),
            ],
            |_| "Saved the scrum post".into(),
        ),
        (
            "collect_now",
            "memory.collect_now",
            vec![arg("source", string())],
            |v| format!("Collected from {} connections", count(v)),
        ),
        ("back_up_data", "doctor.backup", vec![], |v| {
            format!("Backed up to {}", v["dir"].as_str().unwrap_or_default())
        }),
    ]
}

async fn task_files(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    if missing(a, "task") && missing(a, "session") {
        return Err(AppError::invalid("give `task` or `session`"));
    }
    let mut files = c.rpc.call("files.list", a.clone()).await?["items"].take();
    for f in files.as_array_mut().into_iter().flatten() {
        // 파일이 사라졌으면 경로 없이 보인다
        let at = c.rpc.call("files.path", json!({"id": f["id"]})).await;
        f["path"] = at.map_or(Value::Null, |mut v| v["path"].take());
    }
    let (mut outputs, mut comments) = (json!([]), json!([]));
    if let Some(t) = str_arg(a, "task") {
        let of = json!({"task": t});
        outputs = c.rpc.call("preview.list", of.clone()).await?["items"].take();
        comments = c.rpc.call("preview.comments", of).await?["items"].take();
    }
    let mut made = json!([]);
    if let Some(s) = str_arg(a, "session") {
        let of = json!({"session": s});
        made = c.rpc.call("chat.files", of).await?["items"].take();
    }
    let n = |v: &Value| v.as_array().map_or(0, Vec::len);
    Ok(ToolOutput::new(
        format!(
            "{} attachments · {} made · {} outputs · {} comments",
            n(&files),
            n(&made),
            n(&outputs),
            n(&comments)
        ),
        json!({"files": files, "made": made, "outputs": outputs, "comments": comments}),
    ))
}

async fn mail(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    if let Some(id) = str_arg(a, "id") {
        let v = c.rpc.call("mail.read", json!({"id": id})).await?;
        return Ok(ToolOutput::new(
            v["title"].as_str().unwrap_or_default().to_string(),
            v,
        ));
    }
    let v = match str_arg(a, "box").unwrap_or("received") {
        "received" => {
            let args = json!({"q": a["q"], "limit": list_limit(a)});
            c.rpc.call("mail.received", args).await?
        }
        "written" => c.rpc.call("mail.list", json!({})).await?,
        x => return Err(AppError::invalid(format!("unknown box: {x}"))),
    };
    Ok(ToolOutput::new(format!("{} mails", count(&v)), v))
}

fn automation(kind: &str) -> AppResult<&'static Automation> {
    AUTOMATIONS
        .iter()
        .find(|x| x.kind == kind)
        .ok_or_else(|| AppError::invalid(format!("unknown kind: {kind}")))
}

async fn automations(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    if let Some(id) = str_arg(a, "history") {
        let args = json!({"id": id, "limit": list_limit(a)});
        let v = c.rpc.call("jobs.history", args).await?;
        return Ok(ToolOutput::new(format!("{} results", count(&v)), v));
    }
    let mut out = Map::new();
    for x in &AUTOMATIONS {
        let v = c.rpc.call(x.list, json!({})).await?["items"].take();
        out.insert(x.kind.into(), v);
    }
    let watches = c.rpc.call("watch.list", json!({})).await?["items"].take();
    out.insert("watches".into(), watches);
    let n: usize = out.values().filter_map(Value::as_array).map(Vec::len).sum();
    Ok(ToolOutput::new(format!("{n} automations"), out))
}

/// 고칠 때는 준 칸만 바꾼다. RPC 는 모든 칸을 받으므로 지금 값 위에 덮는다.
async fn edit_automation(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    let x = automation(require_str(a, "kind")?)?;
    let action = require_str(a, "action")?;
    let id = str_arg(a, "id");
    let v = match action {
        "save" => {
            let mut v = match id {
                Some(id) => {
                    let all = c.rpc.call(x.list, json!({})).await?;
                    let now = all["items"].as_array().into_iter().flatten();
                    let now = now
                        .into_iter()
                        .find(|j| j["id"] == id)
                        .ok_or_else(|| AppError::not_found(format!("automation {id}")))?;
                    let mut v = json!({"id": id});
                    for k in x.keep {
                        v[*k] = now[*k].clone();
                    }
                    v
                }
                None => {
                    need("save", a, &["title", "text", "recur"])?;
                    json!({"enabled": true, "notify": true, "tools": "read"})
                }
            };
            for k in x.keep {
                if !a[*k].is_null() {
                    v[*k] = a[*k].clone();
                }
            }
            if !a["text"].is_null() {
                v[x.text] = a["text"].clone();
            }
            c.rpc.call(x.save, v).await?
        }
        "delete" => {
            need("delete", a, &["id"])?;
            c.rpc.call(x.delete, json!({"id": id})).await?
        }
        "run_now" if x.kind == "prompt" => {
            need("run_now", a, &["id"])?;
            c.rpc.call("jobs.run_now", json!({"id": id})).await?
        }
        "run_now" => {
            return Err(AppError::invalid(
                "only `prompt` can run now; start a Run for the task instead",
            ));
        }
        y => return Err(AppError::invalid(format!("unknown action: {y}"))),
    };
    Ok(ToolOutput::new(format!("{action} done"), v))
}

async fn work_summary(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    let period = require_str(a, "period")?;
    let v = if SCRUMS.contains(&period) {
        // `app.scrum` 은 만든 글만 준다. 손으로 고친 글은 오늘 화면과 같은 곳에서 읽는다
        let args = json!({"workspace": a["workspace"]});
        let today = c.rpc.call("app.today", args).await?;
        json!({"text": today["scrum"][period]})
    } else {
        c.rpc.call("app.notes", a.clone()).await?
    };
    let title = v["title"].as_str().unwrap_or("Scrum post").to_string();
    Ok(ToolOutput::new(title, v))
}

async fn market_item(c: &Connect, a: &Value) -> AppResult<ToolOutput> {
    let sku = require_str(a, "sku_id")?;
    let mut v = c.rpc.call("market.detail", json!({"sku_id": sku})).await?;
    let mut runs = c.rpc.call("market.runs", json!({"limit": 200})).await?["items"].take();
    if let Some(l) = runs.as_array_mut() {
        l.retain(|r| r["sku_id"] == sku);
    }
    v["runs"] = runs;
    let name = v["sku"]["name"].as_str().unwrap_or(sku).to_string();
    Ok(ToolOutput::new(name, v))
}

/// 자료 도구를 `reg` 에 더한다. `rpc` 는 앱 서버가 만든 것을 받는다.
pub fn shared_tools(ctx: Arc<Ctx>, rpc: Arc<Rpc>, reg: &mut ToolRegistry) -> AppResult<()> {
    let c = Connect {
        ctx: ctx.clone(),
        rpc,
    };
    let skills = ctx.skills.get();
    register_forwards(&c, &skills, reg, forwards())?;
    for Edit { tool, acts, args } in edits() {
        let mut list = vec![req("action", enumeration(&names(acts)))];
        list.extend(args);
        reg.define_with(&c, &skills, tool, list, move |c, a, _| async move {
            let (name, method, a) = pick(acts, a)?;
            let a = reshape(&c, method, a).await?;
            let v = c.rpc.call(method, signed(a)).await?;
            Ok(ToolOutput::new(format!("{name} done"), v))
        })?;
    }

    reg.define_with(
        &c,
        &skills,
        "list_notes",
        vec![arg("trash", boolean())],
        |c, a, _| async move {
            let trash = a["trash"] == true;
            let method = if trash { "note.trash" } else { "note.tree" };
            let v = c.rpc.call(method, json!({})).await?;
            let what = if trash {
                "deleted pages"
            } else {
                "top-level pages"
            };
            Ok(ToolOutput::new(format!("{} {what}", count(&v)), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_workspaces",
        vec![],
        |c, a, _| async move {
            let mut v = c.rpc.call("projects.list", a).await?;
            // 설정에 workspace 가 없으면 할 일이 들어가는 기본 하나가 있는 것이다 (화면의 `workspaces.list` 와 같다)
            if count(&v) == 0 {
                v["items"] = json!([{"name": v["default"], "projects": []}]);
            }
            Ok(ToolOutput::new(format!("{} workspaces", count(&v)), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_folders",
        vec![arg("workspace", string())],
        |c, a, _| async move {
            let mut v = c.rpc.call("folders.tree", a).await?;
            // 아이콘 자리는 화면에만 쓴다
            if let Some(m) = v.as_object_mut() {
                m.remove("cells");
            }
            let n = v["folders"].as_array().map_or(0, Vec::len);
            Ok(ToolOutput::new(format!("{n} folders"), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_task_files",
        vec![arg("task", string()), arg("session", string())],
        |c, a, _| async move { task_files(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_mail",
        vec![
            arg("box", enumeration(&["received", "written"])),
            arg("q", string()),
            arg("id", string()),
            limit_arg(),
        ],
        |c, a, _| async move { mail(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_automations",
        vec![arg("history", string()), limit_arg()],
        |c, a, _| async move { automations(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "edit_automation",
        vec![
            req("action", enumeration(&AUTOMATION_ACTS)),
            req("kind", enumeration(&["run", "prompt"])),
            arg("id", string()),
            arg("title", string()),
            arg("text", string()),
            arg("recur", object()),
            arg("enabled", boolean()),
            arg("role", string()),
            arg("model", string()),
            arg("effort", string()),
            arg("tools", enumeration(&["none", "read"])),
            arg("notify", boolean()),
        ],
        |c, a, _| async move { edit_automation(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_task_intake",
        vec![arg("account", string())],
        |c, a, _| async move {
            let method = match str_arg(&a, "account") {
                Some(_) => "task_mcp.received",
                None => "task_mcp.list",
            };
            let v = c.rpc.call(method, a).await?;
            Ok(ToolOutput::new(format!("{} entries", count(&v)), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "decide_task_intake",
        vec![
            arg("id", string()),
            arg("task", boolean()),
            arg("sync", string()),
        ],
        |c, a, _| async move {
            let v = match str_arg(&a, "sync") {
                Some(account) => {
                    let args = json!({"account": account});
                    c.rpc.call("task_mcp.sync", args).await?
                }
                None => {
                    need("decide", &a, &["id", "task"])?;
                    c.rpc.call("task_mcp.decide", a).await?
                }
            };
            Ok(ToolOutput::new("Done", v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_pending_knowledge",
        vec![],
        |c, a, _| async move {
            let v = conflicts_only(c.rpc.call("knowledge.pending", signed(a)).await?);
            Ok(ToolOutput::new(pending_summary(&v), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "list_vaults",
        vec![arg("check", boolean())],
        |c, a, _| async move {
            let mut v = c.rpc.call("vault.list", json!({})).await?;
            if a["check"] == true {
                v["check"] = c.rpc.call("vault.check", json!({})).await?;
            }
            Ok(ToolOutput::new(format!("{} vaults", count(&v)), v))
        },
    )?;
    reg.define_with(
        &c,
        &skills,
        "get_work_summary",
        vec![
            req("period", enumeration(&PERIODS)),
            arg("date", string()),
            arg("workspace", string()),
        ],
        |c, a, _| async move { work_summary(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "get_market_item",
        vec![req("sku_id", string())],
        |c, a, _| async move { market_item(&c, &a).await },
    )?;
    reg.define_with(
        &c,
        &skills,
        "run_market_item",
        vec![
            req("sku_id", string()),
            arg("workflow_id", string()),
            req("confirm", boolean()),
        ],
        |c, a, _| async move {
            let v = c.rpc.call("market.run", a).await?;
            let kind = v["kind"].as_str().unwrap_or_default().to_string();
            Ok(ToolOutput::new(kind, v))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_names_what_it_still_needs() {
        let e = pick(NOTE_ACTS, json!({"action": "save", "path": " "})).unwrap_err();
        assert_eq!(e.text(), "`save` needs path");
        let e = pick(TASK_ACTS, json!({"action": "merge", "merge": []})).unwrap_err();
        assert_eq!(e.text(), "`merge` needs ref, merge");
        let e = pick(NOTE_ACTS, json!({"action": "rename"})).unwrap_err();
        assert_eq!(e.text(), "unknown action: rename");
        let (name, method, a) = pick(
            NOTE_ACTS,
            json!({"action": "save", "path": "a", "body": ""}),
        )
        .unwrap();
        assert_eq!((name, method), ("save", "note.save"));
        assert_eq!(a, json!({"path": "a", "body": ""}));
    }

    /// `pairwise.mjs '{"conflicts":["absent","null","empty","one","many"],"candidates":["absent","empty","some"],"extra":["none","present"]}'` 의 15 줄.
    const PENDING_ROWS: [(&str, &str, &str); 15] = [
        ("absent", "absent", "none"),
        ("absent", "empty", "present"),
        ("absent", "some", "none"),
        ("null", "absent", "present"),
        ("null", "empty", "none"),
        ("null", "some", "present"),
        ("empty", "absent", "none"),
        ("empty", "empty", "present"),
        ("empty", "some", "none"),
        ("one", "absent", "none"),
        ("one", "empty", "present"),
        ("one", "some", "none"),
        ("many", "absent", "none"),
        ("many", "empty", "present"),
        ("many", "some", "none"),
    ];

    /// RPC `knowledge.pending` 이 돌려줄 법한 값과, 도구가 돌려줘야 할 충돌 목록.
    fn pending_input(conflicts: &str, candidates: &str, extra: &str) -> (Value, Vec<Value>) {
        let list = |n: usize| -> Vec<Value> {
            (0..n)
                .map(|i| json!({"id": format!("chk_{i}"), "a": {"ref": format!("cand:{i}")}}))
                .collect()
        };
        let mut v = json!({});
        let want = match conflicts {
            "absent" => vec![],
            "null" => {
                v["conflicts"] = Value::Null;
                vec![]
            }
            "empty" => list(0),
            "one" => list(1),
            _ => list(3),
        };
        if !["absent", "null"].contains(&conflicts) {
            v["conflicts"] = json!(want);
        }
        match candidates {
            "empty" => v["candidates"] = json!([]),
            "some" => v["candidates"] = json!([{"id": "k1"}, {"id": "k2"}]),
            _ => {}
        }
        if extra == "present" {
            v["stale"] = json!([{"id": "k3"}]);
        }
        (v, want)
    }

    /// 에이전트가 받는 「확인할 지식」은 충돌만이다 — 후보 · 다른 칸은 싣지 않는다.
    #[test]
    fn the_pending_knowledge_tool_keeps_only_conflicts() {
        for (conflicts, candidates, extra) in PENDING_ROWS {
            let row = format!("{conflicts}/{candidates}/{extra}");
            let (v, want) = pending_input(conflicts, candidates, extra);
            let out = conflicts_only(v);
            assert_eq!(out, json!({"conflicts": want}), "{row}");
            assert_eq!(
                pending_summary(&out),
                format!("{} conflicts to pick", want.len()),
                "{row}"
            );
        }
    }

    /// 불변식: 남는 칸은 `conflicts` 하나이고 충돌은 그대로다. 왕복: 요약의 수가 충돌 수다. 멱등: 두 번 걸러도 같다.
    #[test]
    fn filtering_pending_knowledge_keeps_conflicts_and_settles_at_once() {
        for n in 0..6 {
            for k in 0..4 {
                let conflicts: Vec<Value> = (0..n)
                    .map(|i| json!({"id": format!("chk_{i}"), "verdict": "contradict"}))
                    .collect();
                let v =
                    json!({"conflicts": conflicts, "candidates": vec![json!({}); k], "other": k});
                let once = conflicts_only(v.clone());
                let keys: Vec<&String> = once.as_object().unwrap().keys().collect();
                assert_eq!(keys, ["conflicts"]);
                assert_eq!(once["conflicts"], v["conflicts"]);
                let s = pending_summary(&once);
                let shown: usize = s.split_once(' ').unwrap().0.parse().unwrap();
                assert_eq!(shown, n);
                assert_eq!(pending_summary(&v), s, "거르기 전후 요약이 같다");
                assert_eq!(conflicts_only(once.clone()), once);
            }
        }
    }

    #[test]
    fn required_arguments_are_declared() {
        for e in edits() {
            for (name, _, keys) in e.acts {
                for k in *keys {
                    let known = e.args.iter().any(|a| a.name == *k);
                    assert!(known, "{} {name}: {k}", e.tool);
                }
            }
        }
    }
}
