//! 이 컴퓨터의 Teams 를 기억에 쌓고 읽는다.
//! 1:1 · 단체 대화의 글은 저장하지 않는 것이 규칙이지만, 카카오톡처럼 Teams 도 예외다 (2026-12-21, TNG-5584).

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::Local;
use serde_json::{Value, json};
use tting_task_manager_accounts::{client, local};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::time::since;
use tting_task_manager_db::Store;
use tting_task_manager_mcp::{ToolOutput, list_limit, str_arg};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_store::items::{self, NewItem};
use tting_task_manager_store::query::{self, Said};
use tting_task_manager_teams::{Message, Room, RoomKind, Snapshot, Teams};

use crate::env::{Account, CollectEnv, Report};
use crate::messenger::{Ask, ask, local_time, stored};
use crate::{Collector, common};

pub use tting_task_manager_teams::SOURCE;

const TITLE_CHARS: usize = 80;
/// 방 목록에서 보이는 마지막 글의 길이.
const LAST_CHARS: usize = 200;

pub struct TeamsChats;

#[async_trait]
impl Collector for TeamsChats {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let now = env.teams.read().await?;
        rep.add("rooms", now.rooms.len() as i64);
        save(&env.store, acc, &now, rep).await
    }
}

/// 나에게 온 글인가: 1:1 로 받은 글, 여럿이 있는 곳에서 나를 부른 글.
fn to_me(m: &Message, r: &Room) -> bool {
    !m.mine && (r.kind == RoomKind::Direct || m.mentions_me)
}

/// 채널은 원글마다, 나머지 대화는 날마다 한 묶음이다.
fn thread_of(m: &Message, r: &Room) -> String {
    let part = match r.kind {
        RoomKind::Channel => m.reply_to.as_ref().unwrap_or(&m.id).clone(),
        _ => m.at.with_timezone(&Local).format("%Y-%m-%d").to_string(),
    };
    format!("{SOURCE}:{}:{part}", r.id)
}

fn item_of(m: &Message, r: &Room, account: &str, id: String) -> NewItem {
    let mut meta = json!({
        "channel_id": r.id, "channel_name": r.name, "room_kind": r.kind.as_str(),
        "thread_key": thread_of(m, r), "version": m.version,
    });
    if m.mine {
        meta["sent"] = json!(true);
    } else if let Some(f) = &m.from {
        meta["from"] = json!({"name": f, "id": m.from_id});
    }
    if m.bot {
        meta["automated"] = json!(true);
    }
    let first = m.text.lines().next().unwrap_or_default();
    NewItem {
        kind: "message".into(),
        title: Some(clip_line(first, TITLE_CHARS)),
        body: Some(m.text.clone()),
        source: SOURCE.into(),
        source_id: id,
        account: Some(account.to_string()),
        meta,
        created_at: Some(m.at),
        ..Default::default()
    }
}

/// 새 글과 고친 글만 저장한다.
async fn save(store: &Store, acc: &Account, now: &Snapshot, rep: &mut Report) -> AppResult<()> {
    let had = query::versions(store, SOURCE).await?;
    let me = items::me_person(store).await?;
    let rooms: HashMap<&str, &Room> = now.rooms.iter().map(|r| (r.id.as_str(), r)).collect();
    for m in now.messages.iter().filter(|m| acc.allows(m.at)) {
        let Some(r) = rooms.get(m.room.as_str()) else {
            continue;
        };
        let id = format!("{}:{}", r.id, m.id);
        if had.get(&id).is_some_and(|v| *v >= m.version) {
            rep.bump("seen");
            continue;
        }
        let up = items::upsert_item(store, item_of(m, r, &acc.name, id)).await?;
        rep.bump(if up.inserted { "inserted" } else { "changed" });
        if let Some(me) = me.as_ref().filter(|_| to_me(m, r)) {
            common::mention_person(store, &up.item, &me.id, None).await?;
        }
    }
    Ok(())
}

fn room_row(r: &Room, now: &Snapshot) -> Value {
    let mut row = json!({
        "id": r.id, "room": r.name, "kind": r.kind, "members": r.members, "unread": r.unread,
        "mentioned": r.mentioned, "last_from": r.last_from,
        "last": r.last.as_deref().map(|l| clip_line(l, LAST_CHARS)), "at": r.at.map(local_time),
    });
    // 로그인한 계정이 여럿일 때만 어느 계정의 대화인지 적는다
    if now.accounts.len() > 1
        && let Some(a) = now.accounts.iter().find(|a| a.id == r.account)
    {
        row["account"] = json!(a.org.as_ref().or(a.email.as_ref()).unwrap_or(&a.name));
    }
    row
}

pub(crate) async fn read(c: &Ctx, a: &Value) -> AppResult<ToolOutput> {
    let cfg = c.config();
    let (name, acc) = local::account(&cfg, SOURCE).ok_or_else(|| client::not_connected(SOURCE))?;
    let app = tting_task_manager_teams::app();
    answer(
        c.memory_sqlite()?,
        app.as_ref(),
        &Account::from_config(name, acc),
        a,
    )
    .await
}

/// 지금 있는 글을 먼저 저장하고 답한다. Teams 가 치운 옛 글도 저장해 둔 것에서 나온다.
pub async fn answer(
    store: &Store,
    app: &dyn Teams,
    acc: &Account,
    a: &Value,
) -> AppResult<ToolOutput> {
    let (since, limit) = (since(str_arg(a, "since"))?, list_limit(a));
    let now = app.read().await?;
    save(store, acc, &now, &mut Report::new(acc)).await?;
    // 이름이 같은 방이 여럿이면 id 를 달라고 한다. 지금 없는 방은 저장해 둔 이름으로 찾는다
    let room = str_arg(a, "room").map(|r| (r, now.room(r)));
    let (place, unknown) = match room {
        Some((_, Ok(r))) => (Some(r.id.as_str()), None),
        Some((r, Err(e))) if e.code() == "not_found" => (Some(r), Some(e)),
        Some((_, Err(e))) => return Err(e),
        None => (None, None),
    };
    let want = Said {
        q: str_arg(a, "q"),
        room: place,
        from: str_arg(a, "from"),
        since,
        limit,
    };
    match ask(a) {
        Ask::Rooms => {
            let unread = a.get("unread_only").and_then(Value::as_bool) == Some(true);
            let kind = str_arg(a, "kind");
            let fits =
                |r: &&Room| (!unread || r.unread > 0) && kind.is_none_or(|k| k == r.kind.as_str());
            let rooms: Vec<&Room> = now.rooms.iter().filter(fits).take(limit as usize).collect();
            let more: usize = rooms.iter().map(|r| r.unread).sum();
            let rows: Vec<Value> = rooms.iter().map(|r| room_row(r, &now)).collect();
            Ok(ToolOutput::new(
                format!("{} Teams chats, {more} unread messages", rows.len()),
                json!({"rooms": rows}),
            ))
        }
        Ask::Room(room) => {
            let mut rows = query::said(store, SOURCE, &want).await?;
            if let Some(e) = unknown.filter(|_| rows.is_empty()) {
                return Err(e);
            }
            rows.reverse();
            Ok(ToolOutput::new(
                format!("{room}: {} Teams messages", rows.len()),
                json!({"room": room, "messages": stored(&rows)}),
            ))
        }
        Ask::Collected => {
            let rows = query::said(store, SOURCE, &want).await?;
            Ok(ToolOutput::new(
                format!("{} Teams messages", rows.len()),
                json!({"messages": stored(&rows)}),
            ))
        }
    }
}
