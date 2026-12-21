//! 「할 일로」: 받은 메모 · 메일 · 노트 페이지에서 할 일을 만든다 (`app.to_task`).
//! 만든 할 일은 `meta.origin = { kind, key, title, … }` 으로 원문을 가리키고, 노트는 그 페이지 활동 기록에도 남긴다.

use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::refs::parse_ref;
use tting_task_manager_base::time::parse_day;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Json, all};
use tting_task_manager_runtime::Ctx;

use crate::actions::{assignee_handle, workspace_or_default};
use crate::activity::{self, Via};
use crate::tasks::{self, ITEM_COLUMNS, Item, NewTask};
use crate::{board, memos, tidy};

/// 한 번에 만드는 할 일 수 (노트의 줄마다 하나씩).
const MAX_TASKS: usize = 50;
const MADE_LIMIT: i64 = 50;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum From {
    Memo {
        #[serde(rename = "ref")]
        r: String,
    },
    Mail {
        id: String,
    },
    Note {
        path: String,
    },
}

#[derive(Deserialize, Default, Clone)]
pub(crate) struct Draft {
    title: String,
    body: Option<String>,
    assignee: Option<String>,
    due: Option<String>,
    project: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ToTaskArgs {
    from: From,
    /// 비우면 원문 제목으로 하나 만든다.
    #[serde(default)]
    tasks: Vec<Draft>,
    workspace: Option<String>,
    #[serde(default, rename = "_via")]
    via: Via,
}

#[derive(Deserialize)]
pub(crate) struct MadeFromArgs {
    kind: String,
    key: String,
}

/// 원문에서 읽은 것: 할 일에 남길 `origin`, 내용을 주지 않았을 때 쓸 제목 · 본문 · 링크.
struct Source {
    origin: Value,
    title: String,
    body: Option<String>,
    url: Option<String>,
    memo: Option<String>,
}

fn sender(from: &Value) -> Option<String> {
    let email = from["email"].as_str().filter(|e| !e.is_empty());
    match (from["name"].as_str().filter(|n| !n.is_empty()), email) {
        (Some(n), Some(e)) => Some(format!("{n} <{e}>")),
        (n, e) => n.or(e).map(str::to_string),
    }
}

async fn read_source(ctx: &Ctx, from: &From) -> AppResult<Source> {
    match from {
        From::Memo { r } => {
            let m = tasks::resolve(ctx.app_sqlite()?, r).await?;
            if m.kind != "note" || memos::context_of(&m).is_some() {
                return Err(AppError::invalid(format!("{r} is not an inbox memo")));
            }
            let title = m.title.clone().unwrap_or_default();
            Ok(Source {
                origin: json!({"kind": "memo", "title": title}),
                title,
                body: m.body,
                url: None,
                memo: Some(m.id),
            })
        }
        From::Mail { id } => {
            let m = tting_task_manager_outputs::received_mail(ctx, id).await?;
            let title = m["title"].as_str().unwrap_or_default().to_string();
            let url = m["url"].as_str().filter(|u| u.starts_with("http"));
            Ok(Source {
                origin: json!({
                    "kind": "mail", "key": id, "title": title,
                    "from": sender(&m["meta"]["from"]), "url": url,
                }),
                title,
                body: m["body"].as_str().map(str::to_string),
                url: url.map(str::to_string),
                memo: None,
            })
        }
        From::Note { path } => {
            let title = tting_task_manager_note::page_title(ctx, path)?;
            Ok(Source {
                origin: json!({"kind": "note", "key": path, "title": title}),
                title,
                body: None,
                url: None,
                memo: None,
            })
        }
    }
}

/// `{ items }` — 만든 할 일. 하나라도 틀리면 아무것도 만들지 않는다.
pub(crate) async fn to_task(ctx: &Ctx, a: ToTaskArgs) -> AppResult<Value> {
    if a.tasks.len() > MAX_TASKS {
        return Err(AppError::invalid(format!(
            "at most {MAX_TASKS} tasks at once"
        )));
    }
    let who = a.via.who();
    let pool = ctx.app_sqlite()?;
    let src = read_source(ctx, &a.from).await?;
    let workspace = workspace_or_default(ctx, a.workspace);
    let drafts = if a.tasks.is_empty() {
        vec![Draft {
            title: src.title.clone(),
            ..Default::default()
        }]
    } else {
        a.tasks
    };
    let mut new = Vec::with_capacity(drafts.len());
    for d in drafts {
        let mut meta = json!({"origin": src.origin});
        if let Some(h) = d.assignee.as_deref() {
            let handle = assignee_handle(ctx, h)?;
            if !handle.is_empty() {
                meta["assignee"] = json!(handle);
            }
        }
        let due = d.due.as_deref().filter(|s| !s.is_empty());
        new.push(NewTask {
            title: d.title,
            body: d.body.or_else(|| src.body.clone()),
            url: src.url.clone(),
            workspace: Some(workspace.clone()),
            project: d.project.filter(|p| !p.is_empty()),
            due: due.map(parse_day).transpose()?,
            meta: Some(meta),
            tidy: tidy::wanted(&who).then(Default::default),
            ..Default::default()
        });
    }
    let made: Vec<Item> = pool
        .write(move |tx| new.into_iter().map(|t| tasks::insert(tx, t)).collect())
        .await?;
    let detail = json!({"origin": {"kind": src.origin["kind"], "title": src.origin["title"]}});
    for it in &made {
        activity::record(pool, &it.id, "create", &who, detail.clone()).await?;
    }
    if let Some(memo) = &src.memo {
        tasks::delete(pool, memo).await?;
        ctx.events.changed("memos");
    }
    if let From::Note { path } = &a.from {
        let links: Vec<(String, String)> = made
            .iter()
            .map(|i| (i.r#ref(), i.title.clone().unwrap_or_default()))
            .collect();
        tting_task_manager_note::made_tasks(ctx, &who, path, &links).await;
        ctx.events.changed("note");
    }
    ctx.events.changed("tasks");
    let items: Vec<Value> = made.iter().map(Item::to_json).collect();
    Ok(json!({"items": items}))
}

/// 그 노트 페이지 · 메일에서 만든 할 일 (새것부터, 지운 것은 뺀다).
pub(crate) async fn made_from(ctx: &Ctx, a: MadeFromArgs) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let items: Vec<Item> = match a.kind.as_str() {
        "note" => {
            let refs = tting_task_manager_note::task_refs(ctx, &a.key).await?;
            let ids: Vec<String> = refs.iter().filter_map(|r| parse_ref(r).ok()).collect();
            let order = ids.clone();
            let mut found: Vec<Item> = pool
                .read(move |c| {
                    all(
                        c,
                        &format!(
                            "SELECT {ITEM_COLUMNS} FROM items
                             WHERE kind = 'task' AND invalid_at IS NULL
                               AND id IN (SELECT value FROM json_each(?1))"
                        ),
                        [Json(&ids)],
                        Item::from_row,
                    )
                })
                .await?;
            found.sort_by_key(|i| order.iter().position(|id| *id == i.id));
            found
        }
        "mail" => {
            pool.read(move |c| {
                all(
                    c,
                    &format!(
                        "SELECT {ITEM_COLUMNS} FROM items
                         WHERE kind = 'task' AND invalid_at IS NULL
                           AND meta ->> '$.origin.kind' = 'mail' AND meta ->> '$.origin.key' = ?1
                         ORDER BY created_at DESC, seq DESC LIMIT ?2"
                    ),
                    params![a.key, MADE_LIMIT],
                    Item::from_row,
                )
            })
            .await?
        }
        other => {
            return Err(AppError::invalid(format!(
                "kind must be note|mail: {other}"
            )));
        }
    };
    let cards: Vec<Value> = items.iter().map(|i| board::card(i, None)).collect();
    Ok(json!({"items": cards}))
}

/// 할 일 상세에 붙이는 원문. 노트는 지금 경로로 고치고, 페이지가 없어졌으면 `gone`.
pub(crate) async fn origin_of(ctx: &Ctx, item_ref: &str, meta: &Value) -> Value {
    let Some(o) = meta.get("origin").filter(|o| o.is_object()) else {
        return Value::Null;
    };
    let mut o = o.clone();
    if o["kind"] == "note" {
        match tting_task_manager_note::page_of_task(ctx, item_ref).await {
            Ok(Some(path)) => o["key"] = json!(path),
            _ => o["gone"] = json!(true),
        }
    }
    o
}
