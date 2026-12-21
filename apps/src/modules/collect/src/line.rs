//! 이 Mac 에 온 LINE 알림을 기억에 쌓고 읽는다. LINE 의 대화는 암호화되어 있고 화면의 글자도 읽을 수 없다.
//! 1:1 · 단체 대화의 글은 저장하지 않는 것이 규칙이지만, 알림은 누르거나 지우면 사라져 쌓아 두어야 읽을 수 있다 (2026-12-21, TNG-5601).

use async_trait::async_trait;
use chrono::{Local, Utc};
use serde_json::{Value, json};
use tting_task_manager_accounts::{client, local};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::time::since;
use tting_task_manager_chats::{self as chats, App, Chats, Notice, RoomKind};
use tting_task_manager_db::Store;
use tting_task_manager_mcp::{ToolOutput, list_limit, str_arg};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_store::items::{self, Item, NewItem};
use tting_task_manager_store::query::{self, Said};

use crate::Collector;
use crate::chats::shown;
use crate::env::{Account, CollectEnv, Report};
use crate::messenger::{Ask, ask, local_time, stored};

pub const SOURCE: &str = App::Line.source();
const TITLE_CHARS: usize = 80;
const LAST_CHARS: usize = 200;
/// 방 목록을 만들 때 훑는 글 수.
const SCAN: i64 = 1000;

pub struct LineNotices;

#[async_trait]
impl Collector for LineNotices {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        save(&env.store, env.chats.as_ref(), acc, rep).await
    }
}

/// 부제가 있으면 단체 방의 이름이고 제목은 보낸 사람이다. 없으면 제목이 상대다.
fn item_of(n: &Notice, account: &str) -> NewItem {
    let when = n.at.map(|t| t.timestamp()).unwrap_or_default();
    let id = sha256_hex(format!("{}|{when}|{}|{}", n.id, n.title, n.body))[..20].to_string();
    let at = n.at.unwrap_or_else(Utc::now);
    let (room, kind) = match &n.subtitle {
        Some(s) => (s, RoomKind::Group),
        None => (&n.title, RoomKind::Direct),
    };
    let room_id = &sha256_hex(room)[..12];
    let day = at.with_timezone(&Local).format("%Y-%m-%d");
    let text = shown(&n.body);
    NewItem {
        kind: "message".into(),
        title: Some(clip_line(
            text.lines().next().unwrap_or_default(),
            TITLE_CHARS,
        )),
        body: Some(text),
        source: SOURCE.into(),
        source_id: id,
        account: Some(account.to_string()),
        meta: json!({
            "channel_id": room_id, "channel_name": room, "room_kind": kind.as_str(),
            "thread_key": format!("{SOURCE}:{room_id}:{day}"), "from": {"name": n.title},
        }),
        created_at: Some(at),
        ..Default::default()
    }
}

async fn save(store: &Store, app: &dyn Chats, acc: &Account, rep: &mut Report) -> AppResult<()> {
    for n in app.notices(App::Line).await? {
        let item = item_of(&n, &acc.name);
        if !item.created_at.is_some_and(|t| acc.allows(t)) {
            continue;
        }
        let had = items::find_by_source(store, SOURCE, &item.source_id).await?;
        if had.is_some() {
            rep.bump("seen");
            continue;
        }
        items::upsert_item(store, item).await?;
        rep.bump("inserted");
    }
    Ok(())
}

pub(crate) async fn read(c: &Ctx, a: &Value) -> AppResult<ToolOutput> {
    let cfg = c.config();
    let (name, acc) = local::account(&cfg, SOURCE).ok_or_else(|| client::not_connected(SOURCE))?;
    let acc = Account::from_config(name, acc);
    answer(c.memory_sqlite()?, chats::here().as_ref(), &acc, a).await
}

/// 지금 남아 있는 알림을 먼저 쌓고 답한다.
pub async fn answer(
    store: &Store,
    app: &dyn Chats,
    acc: &Account,
    a: &Value,
) -> AppResult<ToolOutput> {
    let (since, limit) = (since(str_arg(a, "since"))?, list_limit(a));
    save(store, app, acc, &mut Report::new(acc)).await?;
    let mut want = Said {
        q: str_arg(a, "q"),
        room: str_arg(a, "room"),
        from: str_arg(a, "from"),
        since,
        limit,
    };
    match ask(a) {
        Ask::Rooms => {
            want.limit = SCAN;
            let all = query::said(store, SOURCE, &want).await?;
            let kind = str_arg(a, "kind");
            let rows: Vec<Value> = rooms(&all)
                .into_iter()
                .filter(|i| kind.is_none_or(|k| i.meta_str("room_kind") == Some(k)))
                .take(limit as usize)
                .map(room_row)
                .collect();
            Ok(ToolOutput::new(
                format!("{} LINE chats with collected notifications", rows.len()),
                json!({"rooms": rows}),
            ))
        }
        Ask::Room(room) => {
            let mut rows = query::said(store, SOURCE, &want).await?;
            rows.reverse();
            Ok(ToolOutput::new(
                format!(
                    "{room}: {} LINE messages from notifications. Some may be missing",
                    rows.len()
                ),
                json!({"room": room, "messages": stored(&rows)}),
            ))
        }
        Ask::Collected => {
            let rows = query::said(store, SOURCE, &want).await?;
            Ok(ToolOutput::new(
                format!("{} LINE messages from notifications", rows.len()),
                json!({"messages": stored(&rows)}),
            ))
        }
    }
}

/// 방마다 마지막 글. `all` 은 최근 것부터다.
fn rooms(all: &[Item]) -> Vec<&Item> {
    let mut seen = std::collections::HashSet::new();
    all.iter()
        .filter(|i| seen.insert(i.meta_str("channel_id")))
        .collect()
}

fn room_row(i: &Item) -> Value {
    json!({
        "id": i.meta_str("channel_id"), "room": i.meta_str("channel_name"), "kind": i.meta_str("room_kind"),
        "last_from": i.meta.pointer("/from/name"), "last": i.body.as_deref().map(|b| clip_line(b, LAST_CHARS)),
        "at": i.created_at.map(local_time),
    })
}
