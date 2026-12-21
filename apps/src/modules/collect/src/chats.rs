//! 이 Mac 의 WhatsApp · 메시지 앱을 읽는다. 앱이 지난 글까지 디스크에 갖고 있어, 물어볼 때마다 읽고 기억에 쌓지 않는다.

use serde_json::{Value, json};
use tting_task_manager_accounts::{client, local};
use tting_task_manager_base::AppResult;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::time::since;
use tting_task_manager_chats::{self as chats, App, Chats, Message, Room, Rooms, Want};
use tting_task_manager_mcp::{ToolOutput, list_limit, str_arg};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_scrub::{hide_codes, scrub};

use crate::messenger::{Ask, ask, local_time};

/// 방 목록에서 보이는 마지막 글의 길이.
const LAST_CHARS: usize = 200;

/// 문자로는 인증번호가 온다. 비밀값과 함께 가린다.
pub(crate) fn shown(text: &str) -> String {
    hide_codes(&scrub(text))
}

fn room_row(r: &Room) -> Value {
    let last = r.last.as_ref();
    json!({
        "id": r.id, "room": r.name, "kind": r.kind, "members": r.members, "unread": r.unread,
        "last_from": last.and_then(|m| m.from.as_deref()),
        "last": last.map(|m| clip_line(&shown(&m.text), LAST_CHARS)),
        "at": last.map(|m| local_time(m.at)),
    })
}

fn message_row(m: &Message) -> Value {
    let mut row = json!({
        "room": m.room_name, "room_id": m.room, "from": m.from, "mine": m.mine,
        "text": shown(&m.text), "at": local_time(m.at),
    });
    if let Some(s) = &m.service {
        row["service"] = json!(s);
    }
    row
}

pub(crate) async fn read(c: &Ctx, app: App, a: &Value) -> AppResult<ToolOutput> {
    let source = app.source();
    if local::account(&c.config(), source).is_none() {
        return Err(client::not_connected(source));
    }
    answer(chats::here().as_ref(), app, a).await
}

pub async fn answer(here: &dyn Chats, app: App, a: &Value) -> AppResult<ToolOutput> {
    let limit = list_limit(a) as usize;
    let text = |k: &str| str_arg(a, k).map(str::to_string);
    if ask(a) == Ask::Rooms {
        let want = Rooms {
            unread_only: a.get("unread_only").and_then(Value::as_bool) == Some(true),
            kind: text("kind"),
            limit,
        };
        let rooms = here.rooms(app, want).await?;
        let unread: usize = rooms.iter().map(|r| r.unread).sum();
        let rows: Vec<Value> = rooms.iter().map(room_row).collect();
        return Ok(ToolOutput::new(
            format!(
                "{} {} chats, {unread} unread messages",
                rows.len(),
                app.name()
            ),
            json!({"rooms": rows}),
        ));
    }
    let want = Want {
        room: text("room"),
        q: text("q"),
        from: text("from"),
        since: since(str_arg(a, "since"))?,
        limit,
    };
    let mut all = here.messages(app, want).await?;
    let mut out = json!({});
    let mut head = format!("{} messages in {}", all.len(), app.name());
    if let Ask::Room(room) = ask(a) {
        all.reverse();
        out["room"] = json!(room);
        head = format!("{room}: {head}");
    }
    out["messages"] = all.iter().map(message_row).collect();
    Ok(ToolOutput::new(head, out))
}
