//! Teams 앱이 디스크에 둔 대화 저장소에서 계정 · 대화 · 메시지를 읽는다. Microsoft 가 알린 형식이 아니라 모양이 다른 레코드는 건너뛴다.
//! 데이터베이스 이름은 `Teams:<맡은 일>:react-web-client:<테넌트>:<사용자>:<언어>` 다. 언어를 바꾸면 새로 생겨 같은 글이 둘일 수 있다.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::DateTime;
use serde_json::Value;
use tting_task_manager_base::{AppError, AppResult};

use crate::idb::{Db, Store};
use crate::{Account, Message, Room, RoomKind, Snapshot, State, html};

/// Teams 웹 앱의 주소. 앞은 회사 · 학교, `live` 는 개인 계정이다.
const HOSTS: [&str; 7] = [
    "teams.microsoft.com",
    "teams.cloud.microsoft",
    "teams.live.com",
    "teams.microsoft.us",
    "gov.teams.microsoft.us",
    "dod.teams.microsoft.us",
    "teams.microsoftonline.cn",
];
/// (데이터베이스가 맡은 일, 저장소). 저장소는 `replychains-2` 처럼 번호가 붙은 것도 있다.
const CHATS: (&str, &str) = ("conversation-manager", "conversations");
const THREADS: (&str, &str) = ("replychain-manager", "replychains");
const PROFILES: (&str, &str) = ("profiles", "profiles");
/// 「나와의 채팅」. `48:` 로 시작하는 나머지는 통화 기록 같은 목록이다.
const NOTES: &str = "48:notes";
/// 앱이 로그인한 사람을 적어 두는 파일.
const SETTINGS: &str = "app_settings.json";
const BOT: &str = "28:";

/// 저장소 폴더마다 파일의 크기와 고친 시각. 같으면 다시 읽지 않는다.
pub type Stamp = Vec<(PathBuf, u64, Option<SystemTime>)>;

fn failed(e: std::io::Error) -> AppError {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => State::NoPermission.check().unwrap_err(),
        std::io::ErrorKind::NotFound => State::NotInstalled.check().unwrap_err(),
        _ => AppError::unavailable(format!("Teams storage: {e}")),
    }
}

/// 대화 저장소 폴더들. Teams 를 한 번도 켜지 않았으면 비어 있다.
fn folders(root: &Path) -> AppResult<Vec<PathBuf>> {
    let mut out = Vec::new();
    for profile in fs::read_dir(root.join("EBWebView")).map_err(failed)? {
        let dir = profile.map_err(failed)?.path().join("IndexedDB");
        let here = HOSTS
            .iter()
            .map(|h| dir.join(format!("https_{h}_0.indexeddb.leveldb")));
        out.extend(here.filter(|d| d.is_dir()));
    }
    out.sort();
    Ok(out)
}

pub fn stamp(root: &Path) -> AppResult<Stamp> {
    let mut out = Stamp::new();
    let mut add = |p: PathBuf| {
        if let Ok(m) = fs::metadata(&p) {
            out.push((p, m.len(), m.modified().ok()));
        }
    };
    add(root.join(SETTINGS));
    for d in folders(root)? {
        for f in fs::read_dir(&d).map_err(failed)?.flatten() {
            add(f.path());
        }
    }
    out.sort();
    Ok(out)
}

/// 비교할 수 있게 다듬은 사용자 번호. 개인 계정은 같은 번호를 GUID 와 16진수 두 모양으로 쓴다.
fn plain_id(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c != '-').collect();
    s.trim_start_matches('0').to_ascii_lowercase()
}

/// 앱에 로그인해 있는 사람들. 파일이 없거나 모양이 다르면 모른다(`None`).
fn signed_in(root: &Path) -> Option<Vec<String>> {
    let v: Value = serde_json::from_slice(&fs::read(root.join(SETTINGS)).ok()?).ok()?;
    let users = v.get("active_users")?.as_array()?;
    Some(
        users
            .iter()
            .filter_map(|u| u.str("id"))
            .map(plain_id)
            .collect(),
    )
}

trait Peek {
    fn str(&self, key: &str) -> Option<&str>;
    fn num(&self, key: &str) -> Option<i64>;
    fn on(&self, key: &str) -> bool;
}

impl Peek for Value {
    fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// 수이거나 수로 된 글.
    fn num(&self, key: &str) -> Option<i64> {
        let v = self.get(key)?;
        v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
    }

    fn on(&self, key: &str) -> bool {
        match self.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
            _ => false,
        }
    }
}

/// 목록이거나, 목록을 담은 JSON 글.
fn list(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Object(o)) => o.values().cloned().collect(),
        Some(Value::String(s)) => serde_json::from_str(s).unwrap_or_default(),
        _ => vec![],
    }
}

/// 계정 하나의 레코드.
#[derive(Default)]
struct Raw {
    chats: HashMap<String, Value>,
    threads: Vec<Value>,
    profiles: Vec<Value>,
}

/// 저장소가 `want` 이거나 번호가 붙은 `want` 인가.
fn is_store(name: &str, want: &str) -> bool {
    name.strip_prefix(want).is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix('-')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
    })
}

type Found = Vec<(String, &'static str, Store)>;

/// (계정, 맡은 일, 저장소).
fn stores(db: &Db) -> Found {
    let mut out = Found::new();
    for (database, store, id) in db.stores() {
        let parts: Vec<&str> = database.split(':').collect();
        let [_, does, _, tenant, user @ .., _] = &parts[..] else {
            continue;
        };
        let of = [CHATS, THREADS, PROFILES].into_iter();
        if let Some((does, _)) = of
            .into_iter()
            .find(|w| w.0 == *does && is_store(store, w.1))
        {
            out.push((format!("{tenant}:{}", user.join(":")), does, id));
        }
    }
    out
}

/// 로그인한 계정의 것만.
fn keep_signed_in(root: &Path, found: &mut Found) {
    let Some(users) = signed_in(root) else {
        return;
    };
    let is_in = |account: &str| {
        let user = plain_id(account.split_once(':').map_or("", |(_, u)| u));
        !user.is_empty() && users.iter().any(|u| u.contains(&user))
    };
    // 로그인한 사람이 있는데 아무도 맞지 않으면 우리가 모르는 모양이다. 모두 남긴다
    if users.is_empty() || found.iter().any(|f| is_in(&f.0)) {
        found.retain(|f| is_in(&f.0));
    }
}

/// 로그인한 사람이 있는가. 이름만 읽어 빠르다.
pub fn has_account(root: &Path) -> AppResult<bool> {
    for d in folders(root)? {
        let mut found = stores(&Db::open(&d).map_err(failed)?);
        keep_signed_in(root, &mut found);
        if found.iter().any(|f| f.1 == CHATS.0) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn read(root: &Path) -> AppResult<Snapshot> {
    let mut raw: BTreeMap<String, Raw> = BTreeMap::new();
    for d in folders(root)? {
        let db = Db::open(&d).map_err(failed)?;
        let mut found = stores(&db);
        keep_signed_in(root, &mut found);
        let ids: Vec<Store> = found.iter().map(|f| f.2).collect();
        let mut rows = db.rows(&ids).map_err(failed)?;
        for (account, does, id) in found {
            let r = raw.entry(account).or_default();
            let rows = rows.remove(&id).unwrap_or_default();
            if does == CHATS.0 {
                for v in rows {
                    let Some(id) = v.str("id").map(str::to_string) else {
                        continue;
                    };
                    let at = |v: &Value| {
                        (
                            v.num("lastMessageTimeUtc"),
                            v.str("clientUpdateTime").map(str::to_string),
                        )
                    };
                    if r.chats.get(&id).is_none_or(|had| at(had) <= at(&v)) {
                        r.chats.insert(id, v);
                    }
                }
            } else if does == THREADS.0 {
                r.threads.extend(rows);
            } else {
                r.profiles.extend(rows);
            }
        }
    }
    let mut out = Snapshot::default();
    for (id, r) in raw {
        account(id, &r, &mut out);
    }
    out.rooms.sort_by_key(|r| std::cmp::Reverse(r.at));
    out.messages
        .sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    Ok(out)
}

/// 계정의 사람들: MRI(`8:orgid:…`) → 이름.
struct People<'a> {
    names: HashMap<&'a str, &'a str>,
    /// 내 MRI
    me: Option<&'a str>,
}

impl<'a> People<'a> {
    fn new(user: &str, r: &'a Raw) -> (Self, Option<&'a Value>) {
        let user = plain_id(user);
        let is_me = |mri: &str| {
            let tail = mri.rsplit([':', '.']).next().unwrap_or_default();
            !user.is_empty() && plain_id(tail) == user
        };
        let names = r.profiles.iter();
        let names = names.filter_map(|p| Some((p.str("mri")?, p.str("displayName")?)));
        let mine = r.profiles.iter().find(|p| p.str("mri").is_some_and(is_me));
        // 프로필에 없으면 내가 보낸 글에서 찾는다
        let sent = || {
            let all = r
                .threads
                .iter()
                .flat_map(|t| t.get("messageMap")?.as_object());
            let mut all = all.flat_map(|m| m.values());
            all.find(|m| m.on("isSentByCurrentUser"))?.str("creator")
        };
        let me = mine.and_then(|p| p.str("mri")).or_else(sent);
        let people = Self {
            names: names.collect(),
            me,
        };
        (people, mine)
    }

    fn message(&self, room: &str, thread: Option<&str>, m: &Value) -> Option<Message> {
        // 앱 안 레코드는 `messageType`, 대화의 마지막 글은 `messagetype` 으로 적는다
        let either = |a: &str, b: &str| m.str(a).or_else(|| m.str(b));
        let kind = either("messageType", "messagetype")
            .unwrap_or("text")
            .to_ascii_lowercase();
        if !kind.starts_with("text") && !kind.starts_with("richtext") {
            return None; // 통화 · 사람이 들어오고 나간 기록
        }
        // 아직 서버에 닿지 않은 글은 id 가 음수다
        let id = m
            .str("id")
            .filter(|i| i.parse::<i64>().is_ok_and(|n| n > 0))?;
        let props = m.get("properties").unwrap_or(&Value::Null);
        if props.num("deletetime").is_some_and(|t| t > 0) {
            return None;
        }
        let at = m
            .num("originalArrivalTime")
            .or_else(|| m.num("clientArrivalTime"));
        let at = at
            .or_else(|| id.parse().ok())
            .and_then(DateTime::from_timestamp_millis)?;
        let from_id = m.str("creator").or_else(|| m.str("from"));
        let from_id = from_id.map(|f| f.rsplit('/').next().unwrap_or(f));
        let content = m.str("content").unwrap_or_default();
        let mut text = match kind.as_str() {
            "text" => content.to_string(),
            _ => html::text(content),
        };
        for f in list(props.get("files")) {
            if let Some(name) = f.str("fileName").or_else(|| f.str("title")) {
                text.push_str(&format!("\n[file] {name}"));
            }
        }
        if text.is_empty() && !list(props.get("cards")).is_empty() {
            text = "[card]".into();
        }
        let text = text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        let mine = m.on("isSentByCurrentUser") || (from_id.is_some() && from_id == self.me);
        let called = |v: &Value| {
            let all = v
                .str("mentionType")
                .is_some_and(|t| t.eq_ignore_ascii_case("everyone"));
            all || (self.me.is_some() && v.str("mri") == self.me)
        };
        let name = either("imDisplayName", "imdisplayname");
        let name = name.or_else(|| self.names.get(from_id?).copied());
        Some(Message {
            id: id.to_string(),
            room: room.to_string(),
            from: name.map(str::to_string),
            from_id: from_id.map(str::to_string),
            mine,
            text,
            at,
            version: m.num("version").unwrap_or_default(),
            reply_to: thread.filter(|t| *t != id).map(str::to_string),
            mentions_me: !mine && list(props.get("mentions")).iter().any(called),
            bot: from_id.is_some_and(|f| f.starts_with(BOT)),
        })
    }
}

fn kind_of(id: &str, chat: &Value, members: usize) -> Option<RoomKind> {
    let props = chat.get("threadProperties").unwrap_or(&Value::Null);
    let thread = props
        .str("threadType")
        .unwrap_or_default()
        .to_ascii_lowercase();
    Some(if id == NOTES {
        RoomKind::Me
    } else if id.starts_with("48:") {
        return None;
    } else if id.ends_with("@thread.tacv2") || matches!(thread.as_str(), "space" | "topic") {
        RoomKind::Channel
    } else if id.starts_with("19:meeting_") || thread == "meeting" {
        RoomKind::Meeting
    } else if !id.starts_with("19:")
        || id.ends_with("@unq.gbl.spaces")
        || props.on("uniquerosterthread")
        || (members == 2 && props.str("topic").is_none())
    {
        RoomKind::Direct
    } else {
        RoomKind::Group
    })
}

fn topic(chat: &Value) -> Option<String> {
    let props = chat.get("threadProperties")?;
    let t = props
        .str("topic")
        .or_else(|| props.str("spaceThreadTopic"))?;
    Some(html::entities(t))
}

fn name_of(chat: &Value, kind: RoomKind, r: &Raw, people: &People<'_>) -> Option<String> {
    if let Some(t) = topic(chat) {
        let team = chat
            .str("teamId")
            .and_then(|id| r.chats.get(id))
            .and_then(|c| {
                let props = c.get("threadProperties")?;
                props.str("spaceThreadTopic").or_else(|| props.str("topic"))
            });
        return Some(
            match team.filter(|team| kind == RoomKind::Channel && *team != t) {
                Some(team) => format!("{team} / {t}"),
                None => t,
            },
        );
    }
    if let Some(title) = chat.get("chatTitle") {
        let short = title
            .str("shortTitle")
            .filter(|_| !title.on("hasUnknownUserInShortTitle"));
        if let Some(t) = short.or_else(|| title.str("longTitle")) {
            return Some(t.to_string());
        }
    }
    let members = list(chat.get("members"));
    let ids = members
        .iter()
        .filter_map(|m| m.str("id"))
        .filter(|id| Some(*id) != people.me);
    let names: Vec<&str> = ids.filter_map(|id| people.names.get(id).copied()).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn account(id: String, r: &Raw, out: &mut Snapshot) {
    let user = id.split_once(':').map_or("", |(_, u)| u);
    let (people, me) = People::new(user, r);
    // 같은 글이 여러 저장소에 있으면 나중 판이 옳다
    let mut said: HashMap<(&str, String), Message> = HashMap::new();
    for t in &r.threads {
        let Some(room) = t.str("conversationId") else {
            continue;
        };
        let all = t.get("messageMap").and_then(Value::as_object);
        for m in all.into_iter().flat_map(|m| m.values()) {
            if let Some(m) = people.message(room, t.str("replyChainId"), m) {
                let had = said.get(&(room, m.id.clone()));
                if had.is_none_or(|had| had.version <= m.version) {
                    said.insert((room, m.id.clone()), m);
                }
            }
        }
    }
    let mut by_room: HashMap<&str, Vec<&Message>> = HashMap::new();
    for ((room, _), m) in &said {
        by_room.entry(room).or_default().push(m);
    }
    for (room, chat) in &r.chats {
        let members = list(chat.get("members")).len();
        let Some(kind) = kind_of(room, chat, members) else {
            continue;
        };
        let here = by_room.remove(room.as_str()).unwrap_or_default();
        let newest = here.iter().max_by_key(|m| m.at).map(|m| (*m).clone());
        let last = newest.or_else(|| people.message(room, None, chat.get("lastMessage")?));
        if last.is_none() && kind != RoomKind::Me {
            continue; // 한 번도 말하지 않은 방
        }
        // `<읽은 마지막 글의 시각>;<읽은 때>;<…>`
        let read = chat
            .get("properties")
            .and_then(|p| p.str("consumptionhorizon"));
        let read = read.and_then(|h| h.split(';').next()?.parse::<i64>().ok());
        let unread = |m: &&&Message| match read {
            Some(t) => !m.mine && m.at.timestamp_millis() > t,
            None => !m.mine && kind != RoomKind::Channel,
        };
        out.rooms.push(Room {
            id: room.clone(),
            account: id.clone(),
            name: name_of(chat, kind, r, &people).unwrap_or_else(|| room.clone()),
            kind,
            members: (members > 0).then_some(members),
            unread: here.iter().filter(unread).count(),
            mentioned: here.iter().filter(unread).any(|m| m.mentions_me),
            at: last.as_ref().map(|m| m.at),
            last_from: last.as_ref().and_then(|m| m.from.clone()),
            last: last.map(|m| m.text),
            draft: chat
                .get("properties")
                .is_some_and(|p| p.on("hasMessageDraft")),
        });
    }
    out.messages.extend(said.into_values());
    let of = |k: &str| me.and_then(|p| p.str(k)).map(str::to_string);
    out.accounts.push(Account {
        name: of("displayName")
            .or_else(|| of("email"))
            .unwrap_or_else(|| user.to_string()),
        email: of("email").or_else(|| of("userPrincipalName").filter(|u| u.contains('@'))),
        org: of("tenantName"),
        id,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::disk::Idb;
    use serde_json::json;

    const TENANT: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
    const USER: &str = "00000000-0000-0000-01ab-0123456789ab";
    const ME: &str = "8:live:.cid.1ab0123456789ab";
    const MINA: &str = "8:live:.cid.77";
    const T: i64 = 1_797_843_600_000;

    fn said(id: i64, by: &str, name: &str, html: &str, more: Value) -> Value {
        let mut m = json!({
            "id": id.to_string(), "messageType": "RichText/Html", "creator": by, "imDisplayName": name,
            "content": html, "originalArrivalTime": id, "version": id.to_string(),
            "isSentByCurrentUser": by == ME, "properties": {"mentions": "[]", "files": "[]"},
        });
        for (k, v) in more.as_object().unwrap() {
            m[k] = v.clone();
        }
        m
    }

    fn thread(w: &mut Idb, s: Store, room: &str, all: &[Value]) {
        let first = all[0].str("id").unwrap().to_string();
        let map: serde_json::Map<String, Value> = all
            .iter()
            .map(|m| (format!("k{}", m.str("id").unwrap()), m.clone()))
            .collect();
        let row = json!({"conversationId": room, "replyChainId": first, "messageMap": map});
        w.put(s, &format!("{room}/{first}"), &row);
    }

    fn db(does: &str, locale: &str) -> String {
        format!("Teams:{does}:react-web-client:{TENANT}:{USER}:{locale}")
    }

    /// 개인 계정으로 로그인한 Teams 의 저장소.
    fn teams(root: &Path) -> Idb {
        let mut w = Idb::default();
        let people = w.store(&db(PROFILES.0, "en-us"), PROFILES.1);
        w.put(
            people,
            "me",
            &json!({"mri": ME, "displayName": "Alex Morgan", "email": "alex@example.com"}),
        );
        w.put(
            people,
            "mina",
            &json!({"mri": MINA, "displayName": "Mina Park"}),
        );
        let chats = w.store(&db(CHATS.0, "en-us"), CHATS.1);
        let threads = w.store(&db(THREADS.0, "en-us"), THREADS.1);
        w.put(chats, NOTES, &json!({
            "id": NOTES, "threadProperties": {"threadType": "streamofnotes"}, "members": [{"id": ME}],
            "chatTitle": {"shortTitle": "Alex Morgan (You)"}, "lastMessageTimeUtc": 0,
        }));
        w.put(
            chats,
            "calls",
            &json!({"id": "48:calllogs", "lastMessageTimeUtc": T}),
        );
        w.put(
            chats,
            "dm",
            &json!({
                "id": "19:uni01_a@thread.v2", "threadProperties": {"threadType": "chat"},
                "members": [{"id": ME}, {"id": MINA}],
                "properties": {"consumptionhorizon": format!("{};{};1", T + 1, T + 5)},
            }),
        );
        thread(
            &mut w,
            threads,
            "19:uni01_a@thread.v2",
            &[said(
                T + 1,
                ME,
                "Alex Morgan",
                "<p>3시에 볼까요?</p>",
                json!({}),
            )],
        );
        thread(
            &mut w,
            threads,
            "19:uni01_a@thread.v2",
            &[said(
                T + 2,
                MINA,
                "Mina Park",
                "<p>좋아요 &amp; 갈게요</p>",
                json!({}),
            )],
        );
        w.put(chats, "team", &json!({
            "id": "19:team@thread.tacv2", "teamId": "19:team@thread.tacv2",
            "threadProperties": {"threadType": "space", "topic": "General", "spaceThreadTopic": "Design"},
        }));
        w.put(
            chats,
            "channel",
            &json!({
                "id": "19:launch@thread.tacv2", "teamId": "19:team@thread.tacv2",
                "threadProperties": {"threadType": "topic", "topic": "Launch &amp; ads"},
                "properties": {"consumptionhorizon": "0;0;0"},
            }),
        );
        let call = json!({"properties": {"mentions": json!([{"mri": ME, "mentionType": "person"}]).to_string(),
            "files": json!([{"fileName": "plan.pdf"}]).to_string()}});
        thread(
            &mut w,
            threads,
            "19:launch@thread.tacv2",
            &[
                said(T + 3, MINA, "Mina Park", "<p>확인해 주세요</p>", json!({})),
                said(T + 4, MINA, "Mina Park", "<p>여기요</p>", call),
                said(
                    T + 5,
                    MINA,
                    "Mina Park",
                    "",
                    json!({"properties": {"deletetime": T + 6}}),
                ),
                said(
                    T + 6,
                    MINA,
                    "Mina Park",
                    "<x/>",
                    json!({"messageType": "ThreadActivity/AddMember"}),
                ),
                said(
                    T + 7,
                    MINA,
                    "Mina Park",
                    "<p>보내는 중</p>",
                    json!({"id": "-1"}),
                ),
            ],
        );
        w.put(
            chats,
            "empty",
            &json!({"id": "19:never@thread.v2", "members": [{"id": ME}, {"id": MINA}]}),
        );
        save(&w, root);
        fs::write(
            root.join(SETTINGS),
            json!({"active_users": [{"id": "01ab0123456789ab"}]}).to_string(),
        )
        .unwrap();
        w
    }

    fn save(w: &Idb, root: &Path) {
        w.save(
            &root.join(
                "EBWebView/WV2Profile_tfl/IndexedDB/https_teams.live.com_0.indexeddb.leveldb",
            ),
            true,
        );
    }

    #[test]
    fn rooms_and_messages_of_the_signed_in_account() {
        let dir = tempfile::tempdir().unwrap();
        teams(dir.path());
        let s = read(dir.path()).unwrap();
        assert!(has_account(dir.path()).unwrap());
        let me = &s.accounts[0];
        assert_eq!(
            (s.accounts.len(), me.name.as_str(), me.email.as_deref()),
            (1, "Alex Morgan", Some("alex@example.com"))
        );
        let rooms: Vec<(&str, RoomKind, usize, bool)> = s
            .rooms
            .iter()
            .map(|r| (r.name.as_str(), r.kind, r.unread, r.mentioned))
            .collect();
        assert_eq!(
            rooms,
            [
                ("Design / Launch & ads", RoomKind::Channel, 2, true),
                ("Mina Park", RoomKind::Direct, 1, false),
                ("Alex Morgan (You)", RoomKind::Me, 0, false),
            ]
        );
        let all: Vec<(&str, bool, Option<&str>)> = s
            .messages
            .iter()
            .map(|m| (m.text.as_str(), m.mine, m.reply_to.as_deref()))
            .collect();
        let first = (T + 3).to_string();
        assert_eq!(
            all,
            [
                ("3시에 볼까요?", true, None),
                ("좋아요 & 갈게요", false, None),
                ("확인해 주세요", false, None),
                ("여기요\n[file] plan.pdf", false, Some(first.as_str())),
            ]
        );
        assert_eq!(s.room("Mina Park").unwrap().id, "19:uni01_a@thread.v2");
        assert_eq!(s.room(NOTES).unwrap().kind, RoomKind::Me);
        assert_eq!(
            s.room("Nobody").unwrap_err().key(),
            Some("server.error.teams_no_room")
        );
    }

    /// 앱의 언어를 바꾸면 데이터베이스가 새로 생기고 옛것이 남는다.
    #[test]
    fn the_same_message_in_two_languages_is_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = teams(dir.path());
        let threads = w.store(&db(THREADS.0, "ko-kr"), "replychains-2");
        let edited = said(
            T + 2,
            MINA,
            "Mina Park",
            "<p>못 가요</p>",
            json!({"version": (T + 9).to_string()}),
        );
        thread(&mut w, threads, "19:uni01_a@thread.v2", &[edited]);
        save(&w, dir.path());
        let s = read(dir.path()).unwrap();
        let dm: Vec<&str> = s
            .messages_in("19:uni01_a@thread.v2")
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(dm, ["3시에 볼까요?", "못 가요"]);
        assert_eq!(s.accounts.len(), 1);
    }

    #[test]
    fn a_signed_out_account_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        teams(dir.path());
        for (users, there) in [
            (json!([]), false),
            (
                json!([{"id": "01ab0123456789ab"}, {"id": "someone-else"}]),
                true,
            ),
            (json!([{"id": "a-shape-we-do-not-know"}]), true),
        ] {
            fs::write(
                dir.path().join(SETTINGS),
                json!({"active_users": users}).to_string(),
            )
            .unwrap();
            assert_eq!(has_account(dir.path()).unwrap(), there, "{users}");
            assert_eq!(
                !read(dir.path()).unwrap().accounts.is_empty(),
                there,
                "{users}"
            );
        }
        fs::remove_file(dir.path().join(SETTINGS)).unwrap();
        assert!(has_account(dir.path()).unwrap(), "모르면 읽는다");
        let none = read(&dir.path().join("nope")).unwrap_err();
        assert_eq!(none.key(), Some(crate::NOT_INSTALLED));
    }
}
