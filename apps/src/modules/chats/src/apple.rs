//! 메시지 앱의 `chat.db`: 이 Mac 이 받은 문자 · iMessage · RCS. 문자는 iPhone 에서 「문자 메시지 전달」을 켠 경우에만 온다.
//! Apple 이 알린 형식이 아니다. 여러 해 그대로인 칸만 쓴다.

use std::collections::HashMap;
use std::path::Path;

use tting_task_manager_db::rusqlite::{Connection, Result, Row, params};

use crate::contacts::{Contacts, same_phone};
use crate::{App, Message, Room, RoomKind, Rooms, Want, db, typed};
use tting_task_manager_base::AppResult;

const APP: App = App::AppleMessages;
pub const DB: &str = "Library/Messages/chat.db";
pub const CONTACTS: &str = "Library/Application Support/AddressBook";
/// `chat.style` 의 여럿이 있는 대화.
const GROUP: i64 = 43;
/// 붙인 파일 · 사진이 들어갈 자리.
const OBJECT: char = '\u{fffc}';
/// 앱이 만든 카드가 들어갈 자리.
const BALLOON: char = '\u{fffd}';
/// 나온 해마다 나노초와 초가 섞여 있다.
const NANO: f64 = 1e9;

/// 한 사람과의 iMessage 와 문자는 `chat` 이 따로지만 화면에는 한 방이다.
struct Chat {
    rows: Vec<i64>,
    id: String,
    name: String,
    kind: RoomKind,
    members: usize,
    unread: usize,
}

pub struct Db {
    c: Connection,
    names: Contacts,
}

fn labels(c: &Connection, message: i64) -> Result<Vec<String>> {
    let sql = "SELECT COALESCE(a.mime_type, ''), COALESCE(a.transfer_name, '')
         FROM message_attachment_join j JOIN attachment a ON a.ROWID = j.attachment_id
         WHERE j.message_id = ?1 ORDER BY a.ROWID";
    let mut q = c.prepare_cached(sql)?;
    let rows = q.query_map([message], |r| {
        let (mime, name): (String, String) = (r.get(0)?, r.get(1)?);
        Ok(match mime.split('/').next() {
            Some("image") => "[image]".into(),
            Some("video") => "[video]".into(),
            Some("audio") => "[audio]".into(),
            _ => format!("[file] {name}").trim_end().to_string(),
        })
    })?;
    rows.collect()
}

/// 붙인 것의 자리에 이름을 넣는다. 자리가 모자라면 뒤에 붙인다.
fn with_labels(text: &str, labels: Vec<String>) -> String {
    let mut left = labels.into_iter();
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            OBJECT => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&left.next().unwrap_or_default());
                out.push('\n');
            }
            BALLOON => out.push_str("[app]"),
            ch => out.push(ch),
        }
    }
    for l in left {
        out = format!("{}\n{l}", out.trim_end());
    }
    out.trim().to_string()
}

impl Db {
    pub fn open(home: &Path) -> AppResult<Self> {
        let c = db::open(&home.join(DB)).map_err(|e| APP.changed(e))?;
        Ok(Self {
            c,
            names: Contacts::read(&home.join(CONTACTS)),
        })
    }

    /// 로그인한 계정: `E:alex@example.com` · `P:+821012345678`.
    pub fn accounts(&self) -> AppResult<Vec<String>> {
        let sql = "SELECT account_login FROM chat WHERE account_login LIKE 'E:_%' OR account_login LIKE 'P:_%'
             GROUP BY 1 ORDER BY COUNT(*) DESC";
        let all = db::all(&self.c, sql, |r| r.get::<_, String>(0)).map_err(|e| APP.changed(e))?;
        Ok(all.iter().map(|a| a[2..].to_string()).collect())
    }

    fn chats(&self) -> Result<Vec<Chat>> {
        let mut people: HashMap<i64, Vec<String>> = HashMap::new();
        let sql =
            "SELECT j.chat_id, h.id FROM chat_handle_join j JOIN handle h ON h.ROWID = j.handle_id";
        for (chat, id) in db::all(&self.c, sql, |r| Ok((r.get(0)?, r.get(1)?)))? {
            people.entry(chat).or_default().push(id);
        }
        let sql = "SELECT j.chat_id, COUNT(*) FROM message m JOIN chat_message_join j ON j.message_id = m.ROWID
             WHERE m.is_read = 0 AND m.is_from_me = 0 AND m.item_type = 0
               AND COALESCE(m.associated_message_type, 0) = 0 GROUP BY 1";
        let unread: HashMap<i64, i64> = db::all(&self.c, sql, |r| Ok((r.get(0)?, r.get(1)?)))?
            .into_iter()
            .collect();
        let sql = "SELECT c.ROWID, c.chat_identifier, COALESCE(c.display_name, ''), c.style, MAX(j.message_date) AS at
             FROM chat c JOIN chat_message_join j ON j.chat_id = c.ROWID
             WHERE c.chat_identifier IS NOT NULL GROUP BY c.ROWID ORDER BY at DESC";
        let row = |r: &Row<'_>| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?));
        let mut out: Vec<Chat> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for (row, id, given, style) in db::all::<(i64, String, String, i64)>(&self.c, sql, row)? {
            let more = *unread.get(&row).unwrap_or(&0) as usize;
            if let Some(i) = at.get(&id) {
                out[*i].rows.push(row);
                out[*i].unread += more;
                continue;
            }
            let with = people.remove(&row).unwrap_or_default();
            let kind = if style == GROUP {
                RoomKind::Group
            } else {
                RoomKind::Direct
            };
            let name = match kind {
                _ if !given.trim().is_empty() => given.trim().to_string(),
                RoomKind::Direct => self.names.name_or(&id).to_string(),
                RoomKind::Group => {
                    let all: Vec<&str> = with.iter().map(|p| self.names.name_or(p)).collect();
                    all.join(", ")
                }
            };
            at.insert(id.clone(), out.len());
            out.push(Chat {
                rows: vec![row],
                name: if name.is_empty() { id.clone() } else { name },
                id,
                kind,
                // 나를 더한다
                members: with.len() + 1,
                unread: more,
            });
        }
        Ok(out)
    }

    fn pick<'a>(&self, all: &'a [Chat], want: &str) -> AppResult<&'a Chat> {
        let found = crate::pick(APP, all, want, |c| &c.id, |c| &c.name);
        // 번호는 적는 법이 여러 가지다
        let phone = || {
            all.iter()
                .find(|c| c.kind == RoomKind::Direct && same_phone(&c.id, want))
        };
        match found {
            Err(e) if e.code() == "not_found" => phone().ok_or(e),
            r => r,
        }
    }

    pub fn rooms(&self, want: &Rooms) -> AppResult<Vec<Room>> {
        let chats = self.chats().map_err(|e| APP.changed(e))?;
        let mut out = Vec::new();
        for c in &chats {
            let mut r = Room {
                id: c.id.clone(),
                name: c.name.clone(),
                kind: c.kind,
                members: (c.kind == RoomKind::Group).then_some(c.members),
                unread: c.unread,
                last: None,
            };
            if !want.fits(&r) {
                continue;
            }
            let one = Want {
                limit: 1,
                ..Default::default()
            };
            r.last = self.find(&chats, Some(c), &one)?.pop();
            out.push(r);
            if out.len() >= want.limit {
                break;
            }
        }
        Ok(out)
    }

    pub fn messages(&self, want: &Want) -> AppResult<Vec<Message>> {
        let chats = self.chats().map_err(|e| APP.changed(e))?;
        let room = want.room.as_deref();
        let room = room.map(|r| self.pick(&chats, r)).transpose()?;
        self.find(&chats, room, want)
    }

    fn find(&self, chats: &[Chat], room: Option<&Chat>, want: &Want) -> AppResult<Vec<Message>> {
        self.scan(chats, room, want).map_err(|e| APP.changed(e))
    }

    /// 최근 것부터 하나씩 풀어 본다. 본문이 `attributedBody` 에만 있어 SQL 로는 찾을 수 없다.
    fn scan(&self, chats: &[Chat], room: Option<&Chat>, want: &Want) -> Result<Vec<Message>> {
        let rooms: HashMap<i64, &Chat> = match room {
            Some(c) => c.rows.iter().map(|r| (*r, c)).collect(),
            None => chats
                .iter()
                .flat_map(|c| c.rows.iter().map(move |r| (*r, c)))
                .collect(),
        };
        let only = room.map_or(String::new(), |c| {
            let ids: Vec<String> = c.rows.iter().map(i64::to_string).collect();
            format!("AND j.chat_id IN ({})", ids.join(", "))
        });
        // 2000 번대는 남의 글에 단 반응이고 3000 번대는 그것을 거둔 것이다
        let sql = format!(
            "SELECT m.ROWID, j.chat_id, m.text, m.attributedBody, h.id, m.is_from_me, m.date, m.service, m.cache_has_attachments
             FROM chat_message_join j JOIN message m ON m.ROWID = j.message_id LEFT JOIN handle h ON h.ROWID = m.handle_id
             WHERE m.item_type = 0 AND COALESCE(m.associated_message_type, 0) NOT BETWEEN 2000 AND 3999 {only}
             ORDER BY j.message_date DESC, m.ROWID DESC"
        );
        let mut q = self.c.prepare(&sql)?;
        let mut rows = q.query(params![])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            if out.len() >= want.limit {
                break;
            }
            let date: i64 = r.get(6)?;
            let secs = match date.abs() {
                d if d as f64 > NANO * 1000.0 => date as f64 / NANO,
                _ => date as f64,
            };
            let Some(at) = db::apple_time(secs) else {
                continue;
            };
            if want.since.is_some_and(|s| at < s) {
                break;
            }
            let chat: i64 = r.get(1)?;
            let Some(c) = rooms.get(&chat) else { continue };
            if let Some(m) = self.message(r, c, at)?
                && want.fits(&m)
            {
                out.push(m);
            }
        }
        Ok(out)
    }

    /// 거둔 글처럼 보일 것이 없으면 `None`.
    fn message(
        &self,
        r: &Row<'_>,
        c: &Chat,
        at: chrono::DateTime<chrono::Utc>,
    ) -> Result<Option<Message>> {
        let id: i64 = r.get(0)?;
        let plain: Option<String> = r.get(2)?;
        let text = match plain.filter(|t| !t.is_empty()) {
            Some(t) => t,
            None => {
                let body: Option<Vec<u8>> = r.get(3)?;
                body.and_then(|b| typed::text(&b)).unwrap_or_default()
            }
        };
        let files = match r.get::<_, Option<bool>>(8)? {
            Some(true) => labels(&self.c, id)?,
            _ => vec![],
        };
        let text = with_labels(&text, files);
        if text.is_empty() {
            return Ok(None);
        }
        let mine: bool = r.get(5)?;
        let from: Option<String> = r.get(4)?;
        let from = from.map_or_else(|| c.name.clone(), |f| self.names.name_or(&f).to_string());
        Ok(Some(Message {
            id: id.to_string(),
            room: c.id.clone(),
            room_name: c.name.clone(),
            from: (!mine).then_some(from),
            mine,
            text,
            at,
            service: r.get(7)?,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachments_are_named_where_they_were_put() {
        let l = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            with_labels("\u{fffc}photo below", l(&["[image]"])),
            "[image]\nphoto below"
        );
        assert_eq!(
            with_labels("\u{fffc}", l(&["[image]", "[file] a.pdf"])),
            "[image]\n[file] a.pdf"
        );
        assert_eq!(with_labels("\u{fffd}", vec![]), "[app]");
        assert_eq!(with_labels("hi", vec![]), "hi");
    }
}
