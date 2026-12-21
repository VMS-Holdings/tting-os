//! 이 컴퓨터에 깔린 메신저(카카오톡 · Teams · LINE · WhatsApp · 메시지)를 읽는 MCP 도구. 바깥 에이전트의 도구 수에 한도가 있어 앱마다 내지 않고 `app` 으로 고른다.
//! 보내는 도구는 outputs 가 낸다.

use std::sync::Arc;

use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chats::App;
use tting_task_manager_mcp::{
    ToolRegistry, arg, boolean, enumeration, limit_arg, req, require_str, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_store::items::Item;

use crate::{chats, kakaotalk, line, teams};

pub const APPS: [&str; 5] = [
    kakaotalk::SOURCE,
    teams::SOURCE,
    line::SOURCE,
    App::Whatsapp.source(),
    App::AppleMessages.source(),
];
/// 앱들의 방 종류. 앱에 없는 종류는 걸리는 방이 없다.
const KINDS: [&str; 6] = ["direct", "group", "open", "meeting", "channel", "me"];

/// 무엇을 읽을지. 준 인자로 정한다.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ask<'a> {
    Rooms,
    Room(&'a str),
    Collected,
}

pub(crate) fn ask(a: &Value) -> Ask<'_> {
    let has = |k: &str| str_arg(a, k).is_some();
    match str_arg(a, "room") {
        _ if has("q") || has("from") => Ask::Collected,
        Some(room) => Ask::Room(room),
        None if has("since") => Ask::Collected,
        None => Ask::Rooms,
    }
}

pub(crate) fn local_time(t: DateTime<Utc>) -> String {
    t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()
}

/// 모아 둔 글.
pub(crate) fn stored(rows: &[Item]) -> Vec<Value> {
    let row = |i: &Item| {
        json!({
            "id": i.id, "room": i.meta_str("channel_name"),
            "from": i.meta.pointer("/from/name"), "mine": i.meta.get("sent").is_some(),
            "text": i.body, "at": i.created_at.map(local_time),
        })
    };
    rows.iter().map(row).collect()
}

pub fn tools(ctx: &Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        ctx,
        &skills,
        "list_messenger",
        vec![
            req("app", enumeration(&APPS)),
            arg("room", string()),
            arg("q", string()),
            arg("from", string()),
            arg("since", string()),
            arg("unread_only", boolean()),
            arg("kind", enumeration(&KINDS)),
            limit_arg(),
        ],
        |c, a, _| async move {
            match require_str(&a, "app")? {
                kakaotalk::SOURCE => kakaotalk::read(&c, &a).await,
                teams::SOURCE => teams::read(&c, &a).await,
                line::SOURCE => line::read(&c, &a).await,
                other => match App::of(other) {
                    Some(app) => chats::read(&c, app, &a).await,
                    None => Err(AppError::invalid(format!("app: {other}"))),
                },
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_read_follows_the_arguments() {
        for (a, want) in [
            (json!({}), Ask::Rooms),
            (json!({"unread_only": true, "kind": "group"}), Ask::Rooms),
            (json!({"room": "민지"}), Ask::Room("민지")),
            (json!({"room": "민지", "since": "3h"}), Ask::Room("민지")),
            (json!({"room": "민지", "q": "회의"}), Ask::Collected),
            (json!({"from": "민지"}), Ask::Collected),
            (json!({"since": "2026-12-21"}), Ask::Collected),
        ] {
            assert_eq!(ask(&a), want, "{a}");
        }
    }
}
