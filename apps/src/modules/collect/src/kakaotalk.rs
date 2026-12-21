//! 이 컴퓨터의 카카오톡을 기억에 쌓고, 그것을 읽는 MCP 도구 하나를 낸다.
//! 1:1 · 단체 방의 글은 저장하지 않는 것이 규칙이지만 카카오톡은 사용자가 정한 예외다 (2026-12-21, TNG-5547).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Local, Utc};
use serde_json::{Value, json};
use tting_task_manager_accounts::{client, local};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::text::clip_line;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::Store;
use tting_task_manager_kakaotalk::parse::shortened;
use tting_task_manager_kakaotalk::{KakaoTalk, Message, Reach, Room, RoomKind};
use tting_task_manager_mcp::{
    ToolOutput, ToolRegistry, arg, boolean, enumeration, limit_arg, list_limit, str_arg, string,
};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_store::items::{self, Item, NewItem};
use tting_task_manager_store::query::{self, Said};

use crate::env::{Account, CollectEnv, Report};
use crate::{Collector, common};

pub use tting_task_manager_kakaotalk::SOURCE;

const TITLE_CHARS: usize = 80;
/// 같은 글인지 볼 때 견주는 앞부분. 방 목록이 긴 글을 줄여 보여도 여기까지는 같다.
const KEY_CHARS: usize = 16;
/// 안 읽은 방을 찾을 때 훑는 방 수. 방이 수백 개여도 10초 안에 끝난다.
const SCAN: usize = 200;
/// 카카오톡이 광고에 붙이게 한 머리말.
const AD: &str = "(광고)";

pub struct KakaoTalkRooms;

/// 어디서 읽었나. 뒤로 갈수록 온전하다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Via {
    List,
    Notification,
    Room,
}

impl Via {
    fn as_str(self) -> &'static str {
        match self {
            Via::List => "list",
            Via::Notification => "notification",
            Via::Room => "room",
        }
    }

    fn of(i: &Item) -> Self {
        match i.meta_str("via") {
            Some("room") => Via::Room,
            Some("notification") => Via::Notification,
            _ => Via::List,
        }
    }
}

/// 저장할 글 하나.
struct Line<'a> {
    room: &'a str,
    kind: RoomKind,
    from: Option<&'a str>,
    /// 내가 쓴 글인가. 방 목록만 보고는 모를 때가 있다
    mine: Option<bool>,
    text: &'a str,
    at: DateTime<Utc>,
    via: Via,
    /// 같은 분에 같은 말이 되풀이된 차례 (방 안에서 읽을 때만 안다)
    nth: usize,
}

/// 방의 기억 id. 화면에는 방 번호가 없어 이름으로 만든다.
pub fn room_id(name: &str) -> String {
    sha256_hex(name)[..12].to_string()
}

fn key(l: &Line<'_>, minute: i64) -> String {
    let flat = l.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let head: String = flat.trim_end_matches('…').chars().take(KEY_CHARS).collect();
    let id = format!(
        "{}:{minute}:{}",
        room_id(l.room),
        &sha256_hex(head.trim_end())[..10]
    );
    match l.nth {
        0 => id,
        n => format!("{id}:{n}"),
    }
}

/// 부르는 말: 이름 전체, 한글 세 글자 이름이면 성을 뺀 이름도.
fn calls(me: &str) -> Vec<String> {
    let c: Vec<char> = me.trim().chars().collect();
    let hangul = c.iter().all(|c| ('가'..='힣').contains(c));
    let mut out = vec![c.iter().collect::<String>()];
    if hangul && c.len() == 3 {
        out.push(c[1..].iter().collect());
    }
    out.retain(|n| n.chars().count() >= 2);
    out
}

/// 나에게 온 글인가: 1:1 로 받은 글, 여럿이 있는 방에서 나를 부른 글.
fn to_me(l: &Line<'_>, me: Option<&str>) -> bool {
    if l.mine != Some(false) {
        return false;
    }
    match l.kind {
        RoomKind::Direct => true,
        RoomKind::Group | RoomKind::Open => {
            me.is_some_and(|me| calls(me).iter().any(|n| l.text.contains(n)))
        }
        RoomKind::Me => false,
    }
}

struct Saver<'a> {
    store: &'a Store,
    acc: &'a Account,
    /// 로그인한 사람의 이름
    name: Option<String>,
    me: Option<Item>,
}

impl<'a> Saver<'a> {
    async fn new(store: &'a Store, acc: &'a Account) -> AppResult<Self> {
        let label = acc.extra.get("kakaotalk_name").and_then(|v| v.as_str());
        Ok(Self {
            store,
            acc,
            name: label.map(str::to_string),
            me: items::me_person(store).await?,
        })
    }

    async fn save(&self, l: &Line<'_>, rep: &mut Report) -> AppResult<()> {
        if !self.acc.allows(l.at) || l.text.trim().is_empty() {
            return Ok(());
        }
        let minute = l.at.timestamp() / 60;
        let mut id = key(l, minute);
        let mut old = items::find_by_source(self.store, SOURCE, &id).await?;
        // 알림은 보낸 때가 아니라 도착한 때라 1분 늦을 수 있다
        if old.is_none() && l.via == Via::Notification {
            let before = key(l, minute - 1);
            old = items::find_by_source(self.store, SOURCE, &before).await?;
            if old.is_some() {
                id = before;
            }
        }
        if old.as_ref().is_some_and(|o| Via::of(o) >= l.via) {
            rep.bump("seen");
            return Ok(());
        }
        let at = old.as_ref().and_then(|o| o.created_at).unwrap_or(l.at);
        let room = room_id(l.room);
        let day = at.with_timezone(&Local).format("%Y-%m-%d");
        let mut meta = json!({
            "channel_id": room, "channel_name": l.room, "room_kind": l.kind.as_str(),
            "thread_key": format!("{SOURCE}:{room}:{day}"), "via": l.via.as_str(),
        });
        if let Some(f) = l.from {
            meta["from"] = json!({"name": f});
        }
        if l.mine == Some(true) {
            meta["sent"] = json!(true);
        }
        if l.text.trim_start().starts_with(AD) {
            meta["automated"] = json!(true);
        }
        let first = l.text.trim().lines().next().unwrap_or_default();
        let up = items::upsert_item(
            self.store,
            NewItem {
                kind: "message".into(),
                title: Some(clip_line(first, TITLE_CHARS)),
                body: Some(l.text.to_string()),
                source: SOURCE.into(),
                source_id: id,
                account: Some(self.acc.name.clone()),
                meta,
                created_at: Some(at),
                ..Default::default()
            },
        )
        .await?;
        rep.bump(if up.inserted { "inserted" } else { "changed" });
        if let Some(me) = &self.me
            && to_me(l, self.name.as_deref())
        {
            common::mention_person(self.store, &up.item, &me.id, None).await?;
        }
        Ok(())
    }

    /// 방마다 마지막 글. 오늘 글만 분까지 알아 그것만 쌓는다.
    async fn rooms(&self, rooms: &[Room], rep: &mut Report) -> AppResult<()> {
        for r in rooms {
            let (Some(text), Some(at)) = (r.last.as_deref(), r.at.filter(|w| w.minute)) else {
                continue;
            };
            // 안 읽은 글이 있으면 마지막 글은 받은 것이다
            let mine = (r.unread > 0).then_some(false);
            let from = (r.kind == RoomKind::Direct && mine.is_some()).then_some(r.name.as_str());
            let line = Line {
                room: &r.name,
                kind: r.kind,
                from,
                mine,
                text,
                at: at.at,
                via: Via::List,
                nth: 0,
            };
            self.save(&line, rep).await?;
        }
        Ok(())
    }

    async fn messages(
        &self,
        room: &str,
        kind: RoomKind,
        all: &[Message],
        rep: &mut Report,
    ) -> AppResult<()> {
        let mut said: HashMap<(i64, &str), usize> = HashMap::new();
        for m in all {
            let Some(at) = m.at else { continue };
            let n = said.entry((at.timestamp() / 60, &m.text)).or_default();
            let line = Line {
                room,
                kind,
                from: m.from.as_deref(),
                mine: Some(m.mine),
                text: &m.text,
                at,
                via: Via::Room,
                nth: *n,
            };
            *n += 1;
            self.save(&line, rep).await?;
        }
        Ok(())
    }

    async fn notices(
        &self,
        app: &dyn KakaoTalk,
        rooms: &[Room],
        rep: &mut Report,
    ) -> AppResult<()> {
        for n in app.notices().await? {
            let at = n.at.unwrap_or_else(Utc::now);
            // 단체 방 이름이 알림에 없으면 같은 글이 마지막 글인 방을 찾는다
            let named = n.subtitle.as_deref().unwrap_or(&n.title);
            let shows = |r: &&Room| r.last.as_deref().is_some_and(|l| shortened(l, &n.body));
            let room = rooms.iter().find(|r| r.name == named).or_else(|| {
                rooms
                    .iter()
                    .filter(|r| r.kind != RoomKind::Direct)
                    .find(shows)
            });
            let direct = n.subtitle.is_none();
            let line = Line {
                room: room.map_or(named, |r| &r.name),
                kind: room.map_or(
                    if direct {
                        RoomKind::Direct
                    } else {
                        RoomKind::Group
                    },
                    |r| r.kind,
                ),
                from: Some(&n.title),
                mine: Some(false),
                text: &n.body,
                at,
                via: Via::Notification,
                nth: 0,
            };
            self.save(&line, rep).await?;
        }
        Ok(())
    }
}

#[async_trait]
impl Collector for KakaoTalkRooms {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn collect(&self, env: &CollectEnv, acc: &Account, rep: &mut Report) -> AppResult<()> {
        let app = env.kakaotalk.as_ref();
        let acc = with_name(&env.config, acc);
        let s = Saver::new(&env.store, &acc).await?;
        // 화면을 못 읽어도(로그아웃 · 허락 풀림) 남아 있는 알림은 읽는다
        let rooms = app.rooms(Reach::Today, false).await;
        let seen = rooms.as_deref().unwrap_or_default();
        s.notices(app, seen, rep).await?;
        s.rooms(seen, rep).await?;
        rep.add("rooms", seen.len() as i64);
        rooms.map(|_| ())
    }
}

/// 연결한 사람의 이름을 계정에 얹는다.
fn with_name(cfg: &tting_task_manager_config::Config, acc: &Account) -> Account {
    let mut acc = acc.clone();
    let label = cfg
        .connection_of(&acc.name)
        .and_then(|(_, c)| c.identity.as_ref())
        .and_then(|i| i.get("label").cloned());
    if let Some(l) = label {
        acc.extra.insert("kakaotalk_name".into(), l);
    }
    acc
}

fn connected(ctx: &Ctx) -> AppResult<(Account, bool)> {
    let cfg = ctx.config();
    let (name, a) = local::kakaotalk(&cfg).ok_or_else(|| client::not_connected(SOURCE))?;
    let acc = with_name(&cfg, &Account::from_config(name, a));
    Ok((acc, local::opens_rooms(a)))
}

fn local_time(t: DateTime<Utc>) -> String {
    t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()
}

fn room_row(r: &Room) -> Value {
    let at = r.at.map(|w| match w.minute {
        true => local_time(w.at),
        false => w.at.with_timezone(&Local).format("%Y-%m-%d").to_string(),
    });
    json!({
        "room": r.name, "kind": r.kind, "members": r.members, "unread": r.unread,
        "unread_more": r.unread_more, "mentioned": r.mentioned, "muted": r.muted,
        "last": r.last, "at": at,
    })
}

fn message_row(m: &Message) -> Value {
    json!({"from": m.from, "mine": m.mine, "text": m.text, "at": m.at.map(local_time)})
}

fn stored_row(i: &Item) -> Value {
    json!({
        "id": i.id, "room": i.meta_str("channel_name"),
        "from": i.meta.pointer("/from/name"), "mine": i.meta.get("sent").is_some(),
        "text": i.body, "at": i.created_at.map(local_time),
    })
}

/// `2026-12-21` · RFC 3339 · `3h` · `2d`.
fn since(s: Option<&str>) -> AppResult<Option<DateTime<Utc>>> {
    let Some(s) = s.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let bad = || AppError::invalid(format!("since: {s} (use YYYY-MM-DD, RFC 3339, 3h or 2d)"));
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Ok(Some(t.to_utc()));
    }
    if let Ok(d) = s.parse::<chrono::NaiveDate>() {
        let t = d.and_time(chrono::NaiveTime::MIN).and_local_timezone(Local);
        return t.earliest().map(|t| Some(t.to_utc())).ok_or_else(bad);
    }
    let (n, unit) = s.split_at(s.len() - s.chars().next_back().map_or(0, char::len_utf8));
    let n: i64 = n.parse().map_err(|_| bad())?;
    let ago = match unit {
        "h" => Duration::try_hours(n),
        "d" => Duration::try_days(n),
        _ => None,
    };
    Ok(Some(Utc::now() - ago.filter(|_| n >= 0).ok_or_else(bad)?))
}

pub async fn list_rooms(
    store: &Store,
    app: &dyn KakaoTalk,
    acc: &Account,
    unread_only: bool,
    kind: Option<&str>,
    limit: usize,
) -> AppResult<Vec<Room>> {
    let reach = match unread_only || kind.is_some() {
        true => Reach::Latest(SCAN),
        false => Reach::Latest(limit),
    };
    let rooms = app.rooms(reach, true).await?;
    let mut rep = Report::new(acc);
    Saver::new(store, acc)
        .await?
        .rooms(&rooms, &mut rep)
        .await?;
    let want =
        |r: &Room| (!unread_only || r.unread > 0) && kind.is_none_or(|k| k == r.kind.as_str());
    Ok(rooms.into_iter().filter(want).take(limit).collect())
}

/// 방을 열어 읽고 쌓는다. 그 방은 읽음 처리된다.
pub async fn open_room(
    store: &Store,
    app: &dyn KakaoTalk,
    acc: &Account,
    room: &str,
    limit: usize,
) -> AppResult<Vec<Message>> {
    let all = app.read_room(room, limit).await?;
    let kind = match query::said(
        store,
        SOURCE,
        &Said {
            room: Some(room),
            limit: 1,
            ..Default::default()
        },
    )
    .await?
    .first()
    .and_then(|i| i.meta_str("room_kind").map(str::to_string))
    .as_deref()
    {
        Some("direct") => RoomKind::Direct,
        Some("open") => RoomKind::Open,
        Some("me") => RoomKind::Me,
        Some(_) => RoomKind::Group,
        // 상대가 한 사람이고 이름이 방 이름과 같으면 1:1 이다
        None if all
            .iter()
            .all(|m| m.mine || m.from.as_deref() == Some(room)) =>
        {
            RoomKind::Direct
        }
        None => RoomKind::Group,
    };
    let mut rep = Report::new(acc);
    let s = Saver::new(store, acc).await?;
    s.messages(room, kind, &all, &mut rep).await?;
    Ok(all)
}

/// `list_kakaotalk` 이 무엇을 읽을지. 준 인자로 정한다.
#[derive(Debug, PartialEq, Eq)]
enum Ask<'a> {
    Rooms,
    Room(&'a str),
    Collected,
}

fn ask(a: &Value) -> Ask<'_> {
    let has = |k: &str| str_arg(a, k).is_some();
    match str_arg(a, "room") {
        _ if has("q") || has("from") => Ask::Collected,
        Some(room) => Ask::Room(room),
        None if has("since") => Ask::Collected,
        None => Ask::Rooms,
    }
}

async fn read(c: &Ctx, a: &Value) -> AppResult<ToolOutput> {
    let (acc, opens) = connected(c)?;
    let (since, limit) = (since(str_arg(a, "since"))?, list_limit(a));
    let store = c.memory_sqlite()?;
    let app = tting_task_manager_kakaotalk::app();
    let stored = |rows: &[Item]| rows.iter().map(stored_row).collect::<Vec<_>>();
    match ask(a) {
        Ask::Rooms => {
            let unread = a.get("unread_only").and_then(Value::as_bool) == Some(true);
            let kind = str_arg(a, "kind");
            let rooms = list_rooms(store, app.as_ref(), &acc, unread, kind, limit as usize).await?;
            let more: u32 = rooms.iter().map(|r| r.unread).sum();
            Ok(ToolOutput::new(
                format!("{} KakaoTalk rooms, {more} unread messages", rooms.len()),
                json!({"rooms": rooms.iter().map(room_row).collect::<Vec<_>>()}),
            ))
        }
        Ask::Room(room) if opens => {
            let mut all = open_room(store, app.as_ref(), &acc, room, limit as usize).await?;
            all.retain(|m| since.is_none_or(|s| m.at.is_none_or(|t| t >= s)));
            let rows: Vec<Value> = all.iter().map(message_row).collect();
            Ok(ToolOutput::new(
                format!("{room}: {} messages read from the room", all.len()),
                json!({"room": room, "opened": true, "messages": rows}),
            ))
        }
        Ask::Room(room) => {
            let want = Said {
                room: Some(room),
                since,
                limit,
                ..Default::default()
            };
            let mut rows = query::said(store, SOURCE, &want).await?;
            rows.reverse();
            Ok(ToolOutput::new(
                format!(
                    "{room}: {} collected messages. The room was not opened, so some may be missing",
                    rows.len()
                ),
                json!({"room": room, "opened": false, "messages": stored(&rows)}),
            ))
        }
        Ask::Collected => {
            let want = Said {
                q: str_arg(a, "q"),
                room: str_arg(a, "room"),
                from: str_arg(a, "from"),
                since,
                limit,
            };
            let rows = query::said(store, SOURCE, &want).await?;
            Ok(ToolOutput::new(
                format!("{} collected KakaoTalk messages", rows.len()),
                json!({"messages": stored(&rows)}),
            ))
        }
    }
}

/// 읽는 도구. 보내기는 outputs 가 낸다.
pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "list_kakaotalk",
        vec![
            arg("room", string()),
            arg("q", string()),
            arg("from", string()),
            arg("since", string()),
            arg("unread_only", boolean()),
            arg("kind", enumeration(&RoomKind::ALL)),
            limit_arg(),
        ],
        |c, a, _| async move { read(&c, &a).await },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_people_call_me_by() {
        assert_eq!(calls("김알렉"), ["김알렉", "알렉"]);
        assert_eq!(calls("Alex Morgan"), ["Alex Morgan"]);
        assert!(calls("나").is_empty());
    }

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

    #[test]
    fn since_forms() {
        assert_eq!(since(None).unwrap(), None);
        let near = |s: &str, h: i64| {
            let d = Utc::now() - since(Some(s)).unwrap().unwrap();
            (d.num_minutes() - h * 60).abs() <= 1
        };
        assert!(near("3h", 3) && near("2d", 48));
        assert!(since(Some("2026-12-21")).unwrap().is_some());
        for bad in ["어제", "3", "-1d", "d"] {
            assert!(since(Some(bad)).is_err(), "{bad}");
        }
    }
}
