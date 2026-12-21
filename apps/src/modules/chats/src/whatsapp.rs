//! WhatsApp 앱이 두는 `ChatStorage.sqlite`. 암호화되어 있지 않다. Meta 가 알린 형식이 아니라 바뀔 수 있다.

use std::collections::HashMap;
use std::path::Path;

use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::{Connection, Result, Row, params};

use crate::contacts::same_phone;
use crate::{App, Message, Room, RoomKind, Rooms, Want, db};

const APP: App = App::Whatsapp;
const DIR: &str = "Library/Group Containers/group.net.whatsapp.WhatsApp.shared";

pub fn chats_file(home: &Path) -> std::path::PathBuf {
    home.join(DIR).join("ChatStorage.sqlite")
}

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
    /// 계정(JID) → 이름
    names: HashMap<String, String>,
}

/// 저장한 이름이 없으면 번호.
fn number(jid: &str) -> String {
    match jid.split_once('@') {
        Some((n, "s.whatsapp.net")) => format!("+{n}"),
        _ => jid.to_string(),
    }
}

fn some(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// 글이 아닌 것의 이름. `title` 은 사진의 설명이나 파일 이름이다.
fn shown(kind: i64, text: Option<String>, title: Option<String>) -> String {
    let label = match kind {
        0 | 7 => return text.or(title).unwrap_or_default(),
        1 => "[image]",
        2 => "[video]",
        3 => "[audio]",
        4 => "[contact]",
        5 => "[location]",
        8 => "[file]",
        11 => "[gif]",
        15 => "[sticker]",
        _ => return text.or(title).unwrap_or_else(|| "[other]".into()),
    };
    let more = text.or(title).unwrap_or_default();
    format!("{label} {more}").trim_end().to_string()
}

fn names(c: &Connection, dir: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let pushed =
        "SELECT ZJID, ZPUSHNAME FROM ZWAPROFILEPUSHNAME WHERE ZJID IS NOT NULL AND ZPUSHNAME <> ''";
    match db::all(c, pushed, |r| Ok((r.get(0)?, r.get(1)?))) {
        Ok(all) => out.extend(all),
        Err(e) => tracing::debug!(error = %e, "WhatsApp profile names not read"),
    }
    // 내가 저장한 이름이 상대가 정한 이름보다 먼저다
    let saved = "SELECT ZWHATSAPPID, ZLID, COALESCE(NULLIF(ZFULLNAME, ''), ZBUSINESSNAME) FROM ZWAADDRESSBOOKCONTACT";
    let file = dir.join("ContactsV2.sqlite");
    let read = db::open(&file).map_err(|e| e.to_string()).and_then(|c| {
        db::all(&c, saved, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|e| e.to_string())
    });
    let saved: Vec<(Option<String>, Option<String>, Option<String>)> = match read {
        Ok(all) => all,
        Err(e) => {
            tracing::debug!(error = %e, "WhatsApp contacts not read");
            vec![]
        }
    };
    for (jid, lid, name) in saved {
        let Some(name) = some(name) else { continue };
        for id in [some(jid), some(lid)].into_iter().flatten() {
            if !id.contains('@') {
                out.insert(format!("{id}@lid"), name.clone());
            }
            out.insert(id, name.clone());
        }
    }
    out
}

impl Db {
    pub fn open(home: &Path) -> AppResult<Self> {
        let c = db::open(&chats_file(home)).map_err(|e| APP.changed(e))?;
        let names = names(&c, &home.join(DIR));
        Ok(Self { c, names })
    }

    fn name(&self, jid: &str) -> String {
        self.names.get(jid).cloned().unwrap_or_else(|| number(jid))
    }

    /// 소식(status)과 채널(newsletter)은 대화가 아니다.
    fn chats(&self) -> Result<Vec<Chat>> {
        let sql =
            "SELECT ZCHATSESSION, COUNT(*) FROM ZWAGROUPMEMBER WHERE ZISACTIVE = 1 GROUP BY 1";
        let members: HashMap<Option<i64>, i64> =
            db::all(&self.c, sql, |r| Ok((r.get(0)?, r.get(1)?)))?
                .into_iter()
                .collect();
        let sql = "SELECT Z_PK, ZCONTACTJID, ZPARTNERNAME, COALESCE(ZUNREADCOUNT, 0) FROM ZWACHATSESSION
             WHERE ZCONTACTJID IS NOT NULL AND COALESCE(ZREMOVED, 0) = 0 AND COALESCE(ZSESSIONTYPE, 0) <> 3
               AND ZCONTACTJID NOT LIKE '%@newsletter' AND ZCONTACTJID NOT LIKE '%@status' AND ZCONTACTJID <> 'status@broadcast'
             ORDER BY ZLASTMESSAGEDATE DESC";
        let row = |r: &Row<'_>| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?));
        let mut out: Vec<Chat> = Vec::new();
        for (row, id, name, unread) in
            db::all::<(i64, String, Option<String>, i64)>(&self.c, sql, row)?
        {
            let unread = unread.max(0) as usize;
            if let Some(had) = out.iter_mut().find(|c| c.id == id) {
                had.rows.push(row);
                had.unread += unread;
                continue;
            }
            let group = id.ends_with("@g.us");
            out.push(Chat {
                rows: vec![row],
                name: some(name).unwrap_or_else(|| self.name(&id)),
                kind: if group {
                    RoomKind::Group
                } else {
                    RoomKind::Direct
                },
                members: *members.get(&Some(row)).unwrap_or(&0) as usize,
                unread,
                id,
            });
        }
        Ok(out)
    }

    fn pick<'a>(&self, all: &'a [Chat], want: &str) -> AppResult<&'a Chat> {
        let phone = |c: &&Chat| {
            let n = c.id.strip_suffix("@s.whatsapp.net");
            n.is_some_and(|n| same_phone(n, want))
        };
        match crate::pick(APP, all, want, |c| &c.id, |c| &c.name) {
            Err(e) if e.code() == "not_found" => all.iter().find(phone).ok_or(e),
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
                members: (c.members > 0).then_some(c.members),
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
            format!("AND m.ZCHATSESSION IN ({})", ids.join(", "))
        });
        // 6 · 10 은 앱이 적은 안내, 14 는 지우거나 단 반응이다
        let sql = format!(
            "SELECT m.Z_PK, m.ZCHATSESSION, COALESCE(m.ZISFROMME, 0), m.ZMESSAGEDATE, m.ZTEXT, COALESCE(m.ZMESSAGETYPE, 0),
                    COALESCE(g.ZMEMBERJID, m.ZFROMJID), g.ZCONTACTNAME, COALESCE(NULLIF(i.ZTITLE, ''), i.ZVCARDNAME)
             FROM ZWAMESSAGE m LEFT JOIN ZWAGROUPMEMBER g ON g.Z_PK = m.ZGROUPMEMBER
                  LEFT JOIN ZWAMEDIAITEM i ON i.Z_PK = m.ZMEDIAITEM
             WHERE COALESCE(m.ZMESSAGETYPE, 0) NOT IN (6, 10, 14) AND m.ZMESSAGEDATE IS NOT NULL {only}
             ORDER BY m.ZMESSAGEDATE DESC, m.Z_PK DESC"
        );
        let mut q = self.c.prepare(&sql)?;
        let mut rows = q.query(params![])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            if out.len() >= want.limit {
                break;
            }
            let Some(at) = db::apple_time(r.get(3)?) else {
                continue;
            };
            if want.since.is_some_and(|s| at < s) {
                break;
            }
            let Some(chat) = r.get::<_, Option<i64>>(1)? else {
                continue;
            };
            let Some(c) = rooms.get(&chat) else { continue };
            let mine = r.get::<_, i64>(2)? != 0;
            let text = shown(r.get(5)?, some(r.get(4)?), some(r.get(8)?));
            if text.is_empty() {
                continue;
            }
            let m = Message {
                id: r.get::<_, i64>(0)?.to_string(),
                room: c.id.clone(),
                room_name: c.name.clone(),
                from: match mine {
                    true => None,
                    false => Some(self.from(c, r.get(6)?, some(r.get(7)?))),
                },
                mine,
                text,
                at,
                service: None,
            };
            if want.fits(&m) {
                out.push(m);
            }
        }
        Ok(out)
    }

    fn from(&self, c: &Chat, jid: Option<String>, given: Option<String>) -> String {
        match (c.kind, jid) {
            (RoomKind::Direct, _) => c.name.clone(),
            (_, Some(jid)) => {
                let known = self.names.get(&jid).cloned();
                known.or(given).unwrap_or_else(|| number(&jid))
            }
            (_, None) => given.unwrap_or_else(|| c.name.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_text_is_named() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(shown(0, s("hi"), None), "hi");
        assert_eq!(shown(1, None, s("at the beach")), "[image] at the beach");
        assert_eq!(shown(8, None, s("quote.pdf")), "[file] quote.pdf");
        assert_eq!(shown(3, None, None), "[audio]");
        assert_eq!(shown(46, None, None), "[other]");
        assert_eq!(shown(0, None, None), "");
    }

    #[test]
    fn a_person_without_a_name_is_a_number() {
        assert_eq!(number("821012345678@s.whatsapp.net"), "+821012345678");
        assert_eq!(number("1234@lid"), "1234@lid");
    }
}
