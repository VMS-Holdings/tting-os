//! 사용자가 적은 글로 만든 할 일의 「정리」 표시 (`meta.tidy`). 모델은 runs 의 `tidy` 가 뒤에서 돌리고, 여기는 표시와 결과 적기를 맡는다.
//! 만드는 트랜잭션에서 같이 적어, 앱이 꺼졌다 켜져도 기다리던 것이 남는다.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::via::Who;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, Transaction, params};
use tting_task_manager_db::{Ms, Store, all, exec, first};

use crate::activity;
use crate::links;
use crate::tasks::{self, ITEM_COLUMNS, Item};

pub(crate) const KEY: &str = "tidy";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Waiting,
    Failed,
    Done,
}

/// 만들 때 함께 온 것. 비우면 원문은 제목과 본문이다.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Ask {
    pub text: Option<String>,
    /// 아직 할 일에 묶이지 않은 첨부의 id
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tidy {
    pub state: State,
    /// 만들 때의 제목 · 본문. 지금 값과 다르면 그 사이 누가 고친 것이라 덮어쓰지 않는다.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// 정리하며 붙인 주소. Watch 가 감시하지 않게 `meta.links` 에서 뺀다.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 사람이 만든 것만 정리한다. AI 와 플러그인이 만든 할 일은 그쪽에서 이미 글을 지었다.
pub(crate) fn wanted(who: &Who) -> bool {
    matches!(who.actor.as_str(), "app" | "remote")
}

/// 제목과 본문에서 원문을 되살린다. 본문이 제목으로 시작하면 본문이 원문 전체다.
fn original(title: &str, body: &str) -> String {
    let body = body.trim();
    if body.is_empty() {
        title.to_string()
    } else if body.starts_with(title) {
        body.to_string()
    } else {
        format!("{title}\n\n{body}")
    }
}

pub(crate) fn mark(ask: Ask, title: &str, body: Option<&str>) -> Tidy {
    let body = body.unwrap_or_default();
    let text = ask.text.as_deref().map(str::trim).unwrap_or_default();
    let text = match text {
        "" => original(title, body),
        t => t.to_string(),
    };
    Tidy {
        title: title.into(),
        body: body.into(),
        text: tting_task_manager_scrub::scrub(&text),
        files: ask.files,
        ..Default::default()
    }
}

pub fn of(item: &Item) -> Option<Tidy> {
    serde_json::from_value(item.meta.get(KEY)?.clone()).ok()
}

/// 화면 · MCP 에 보이는 모양: 끝난 것은 없고, 원문 사본은 보내지 않는다.
pub(crate) fn shown(meta: &mut Value) {
    let Some(m) = meta.as_object_mut() else {
        return;
    };
    let Some(t) = m.remove(KEY) else { return };
    if t["state"] != json!(State::Done) {
        m.insert(
            KEY.into(),
            json!({"state": t["state"], "error": t["error"]}),
        );
    }
}

/// 정리하지 못한 할 일의 제목을 누가 고쳤다. 더 정리할 것이 없다고 본다.
pub(crate) fn taken_over(item: &Item) -> bool {
    of(item).is_some_and(|t| {
        t.state == State::Failed && item.title.as_deref() != Some(t.title.as_str())
    })
}

pub(crate) fn watched(item: &Item, mut found: Vec<String>) -> Vec<String> {
    if let Some(t) = of(item) {
        found.retain(|u| !t.refs.contains(u));
    }
    found
}

fn open(c: &Connection, id: &str) -> AppResult<Option<Item>> {
    first(
        c,
        &format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1 AND invalid_at IS NULL"),
        [id],
        Item::from_row,
    )
}

fn save(tx: &Transaction<'_>, id: &str, t: &Tidy) -> AppResult<()> {
    tasks::set_meta_in(tx, id, KEY, Some(&json!(t)))
}

pub async fn waiting(db: &Store) -> AppResult<Vec<String>> {
    db.read(|c| {
        all(
            c,
            "SELECT id FROM items WHERE kind = 'task' AND invalid_at IS NULL
               AND meta ->> '$.tidy.state' = 'waiting' ORDER BY created_at, seq",
            [],
            |r| r.get(0),
        )
    })
    .await
}

/// 정리한 제목과 본문을 적고 바꾼 칸을 돌려준다. 그 사이 바뀐 칸은 그대로 두고, 더 기다리지 않는 할 일이면 `None`.
pub async fn settle(
    db: &Store,
    id: &str,
    title: String,
    body: String,
) -> AppResult<Option<Vec<&'static str>>> {
    let id = id.to_owned();
    db.write(move |tx| {
        let Some(item) = open(tx, &id)? else {
            return Ok(None);
        };
        let Some(t) = of(&item).filter(|t| t.state == State::Waiting) else {
            return Ok(None);
        };
        let new_title = Some(title).filter(|n| {
            item.title.as_deref() == Some(t.title.as_str()) && *n != t.title && !n.is_empty()
        });
        let new_body =
            Some(body).filter(|n| item.body.as_deref().unwrap_or_default() == t.body && *n != t.body);
        let mut fields = Vec::new();
        fields.extend(new_title.is_some().then_some("title"));
        fields.extend(new_body.is_some().then_some("body"));
        let mine = links::extract(&format!("{}\n{}\n{}", t.title, t.body, t.text));
        let mut refs = links::extract(new_body.as_deref().unwrap_or_default());
        refs.retain(|u| !mine.contains(u));
        exec(
            tx,
            "UPDATE items SET title = COALESCE(?2, title), body = COALESCE(?3, body), updated_at = ?4 WHERE id = ?1",
            params![id, new_title, new_body, Ms::now()],
        )?;
        let done = Tidy {
            state: State::Done,
            refs,
            ..Default::default()
        };
        save(tx, &id, &done)?;
        if !fields.is_empty() {
            let detail = json!({"fields": fields, "tidy": true});
            activity::record_in(tx, &id, "update", &Who::agent(), detail)?;
        }
        Ok(Some(fields))
    })
    .await
}

pub async fn fail(db: &Store, id: &str, why: &str) -> AppResult<()> {
    let (id, why) = (id.to_owned(), why.to_owned());
    db.write(move |tx| {
        let waiting = open(tx, &id)?
            .and_then(|i| of(&i))
            .filter(|t| t.state == State::Waiting);
        let Some(t) = waiting else { return Ok(()) };
        let failed = Tidy {
            state: State::Failed,
            error: Some(why),
            ..t
        };
        save(tx, &id, &failed)
    })
    .await
}

pub(crate) async fn again(db: &Store, id: &str) -> AppResult<Item> {
    let id = id.to_owned();
    db.write(move |tx| {
        let item = tasks::get_in(tx, &id)?;
        match of(&item) {
            Some(t) if t.state == State::Waiting => Ok(item),
            Some(t) if t.state == State::Failed => {
                let t = Tidy {
                    state: State::Waiting,
                    error: None,
                    ..t
                };
                save(tx, &id, &t)?;
                tasks::get_in(tx, &id)
            }
            _ => Err(AppError::conflict(format!(
                "{} has nothing to tidy",
                item.r#ref()
            ))),
        }
    })
    .await
}
