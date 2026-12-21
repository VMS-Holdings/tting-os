//! 시험용: 정한 대로 답하는 앱과, 앱들이 두는 것과 같은 모양의 합성 저장소.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use async_trait::async_trait;
use plist::{Dictionary, Value};
use tting_task_manager_base::AppResult;
use tting_task_manager_db::rusqlite::{Connection, params};

use crate::db::APPLE_EPOCH;
use crate::{
    App, Chats, Live, Message, Notice, Room, Rooms, State, Want, apple, notices, whatsapp,
};

/// 상태는 정한 대로, 대화는 합성 저장소에서 읽는다.
pub struct Fake {
    pub state: Mutex<HashMap<App, State>>,
    pub notices: Mutex<Vec<Notice>>,
    live: Live,
    _home: tempfile::TempDir,
}

impl Default for Fake {
    fn default() -> Self {
        let home = tempfile::tempdir().expect("temp home");
        write_messages(home.path());
        write_whatsapp(home.path());
        Self {
            state: Mutex::default(),
            notices: Mutex::default(),
            live: Live::at(home.path().to_path_buf()),
            _home: home,
        }
    }
}

impl Fake {
    pub fn set(&self, app: App, state: State) {
        self.state.lock().unwrap().insert(app, state);
    }

    fn now(&self, app: App) -> State {
        let state = self.state.lock().unwrap();
        *state.get(&app).unwrap_or(&State::Ready)
    }
}

#[async_trait]
impl Chats for Fake {
    async fn state(&self, app: App) -> State {
        self.now(app)
    }
    async fn accounts(&self, app: App) -> AppResult<Vec<String>> {
        self.now(app).check(app)?;
        self.live.accounts(app).await
    }
    async fn rooms(&self, app: App, want: Rooms) -> AppResult<Vec<Room>> {
        self.now(app).check(app)?;
        self.live.rooms(app, want).await
    }
    async fn messages(&self, app: App, want: Want) -> AppResult<Vec<Message>> {
        self.now(app).check(app)?;
        self.live.messages(app, want).await
    }
    async fn notices(&self, app: App) -> AppResult<Vec<Notice>> {
        self.now(app).check(app)?;
        Ok(self.notices.lock().unwrap().clone())
    }
}

fn create(p: &Path, sql: &str) -> Connection {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let c = Connection::open(p).unwrap();
    c.execute_batch(sql).unwrap();
    c
}

/// 메시지 앱의 저장소와 연락처. 글마다 1분 간격이고 첫 글은 2026-12-21 00:00 UTC 다.
pub fn write_messages(home: &Path) {
    const START: i64 = 1_797_811_200;
    let c = create(
        &home.join(apple::DB),
        "CREATE TABLE handle(ROWID INTEGER PRIMARY KEY, id TEXT);
         CREATE TABLE chat(ROWID INTEGER PRIMARY KEY, chat_identifier TEXT, display_name TEXT, style INTEGER, account_login TEXT);
         CREATE TABLE chat_handle_join(chat_id INTEGER, handle_id INTEGER);
         CREATE TABLE message(ROWID INTEGER PRIMARY KEY, text TEXT, attributedBody BLOB, handle_id INTEGER, is_from_me INTEGER,
             is_read INTEGER, date INTEGER, service TEXT, cache_has_attachments INTEGER, item_type INTEGER, associated_message_type INTEGER);
         CREATE TABLE chat_message_join(chat_id INTEGER, message_id INTEGER, message_date INTEGER);
         CREATE TABLE attachment(ROWID INTEGER PRIMARY KEY, mime_type TEXT, transfer_name TEXT);
         CREATE TABLE message_attachment_join(message_id INTEGER, attachment_id INTEGER);
         INSERT INTO handle VALUES (1, '+821055501234'), (2, 'leo@example.com'), (3, '15881234');
         INSERT INTO chat VALUES (1, '+821055501234', NULL, 45, 'E:alex@example.com'), (2, '+821055501234', '', 45, 'P:+821055500000'),
             (3, 'chat100', 'Weekend trip', 43, 'E:alex@example.com'), (4, '15881234', NULL, 45, 'P:+821055500000'),
             (5, 'chat200', NULL, 43, 'E:alex@example.com');
         INSERT INTO chat_handle_join VALUES (1, 1), (2, 1), (3, 1), (3, 2), (4, 3), (5, 1), (5, 2);
         INSERT INTO attachment VALUES (1, 'image/heic', 'IMG_1.HEIC'), (2, 'application/pdf', 'tickets.pdf');",
    );
    // 실제 앱처럼 본문은 대개 `attributedBody` 에만 있다
    let archived = |s: &str| {
        let mut b = b"\x04\x0bstreamtyped\x81\xe8\x03\x84\x01@\x84\x84\x84\x12NSAttributedString\x00\x84\x84\x08NSObject\x00\x85\x92\x84\x84\x84\x08NSString\x01\x94\x84\x01+".to_vec();
        match u8::try_from(s.len()) {
            Ok(n) if n < 0x80 => b.push(n),
            _ => {
                b.push(0x81);
                b.extend(u16::try_from(s.len()).unwrap().to_le_bytes());
            }
        }
        b.extend(s.as_bytes());
        b.extend(b"\x86\x84\x02iI");
        b
    };
    struct M(
        i64,
        &'static str,
        i64,
        bool,
        bool,
        &'static str,
        i64,
        i64,
        Option<i64>,
    );
    let all = [
        M(2, "점심 먹자", 1, false, true, "SMS", 0, 0, None),
        M(
            1,
            "좋아. 12시에 보자",
            0,
            true,
            true,
            "iMessage",
            0,
            0,
            None,
        ),
        M(
            1,
            "Loved “좋아. 12시에 보자”",
            1,
            false,
            true,
            "iMessage",
            0,
            2000,
            None,
        ),
        M(3, "", 0, true, true, "iMessage", 1, 0, None),
        M(
            3,
            "\u{fffc}Here are the tickets",
            2,
            false,
            false,
            "iMessage",
            0,
            0,
            Some(2),
        ),
        M(
            4,
            "[Acme Bank] 인증번호 482913 을 입력해 주세요",
            3,
            false,
            false,
            "SMS",
            0,
            0,
            None,
        ),
        M(5, "\u{fffc}", 1, false, false, "iMessage", 0, 0, Some(1)),
    ];
    for (i, M(chat, text, handle, mine, read, service, item, tapback, file)) in
        all.into_iter().enumerate()
    {
        let id = i as i64 + 1;
        let date = (START - APPLE_EPOCH + i as i64 * 60) * 1_000_000_000;
        let body = (!text.is_empty()).then(|| archived(text));
        c.execute(
            "INSERT INTO message VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                body,
                handle,
                mine,
                read,
                date,
                service,
                file.is_some(),
                item,
                tapback
            ],
        )
        .unwrap();
        c.execute(
            "INSERT INTO chat_message_join VALUES (?1, ?2, ?3)",
            params![chat, id, date],
        )
        .unwrap();
        if let Some(f) = file {
            c.execute(
                "INSERT INTO message_attachment_join VALUES (?1, ?2)",
                params![id, f],
            )
            .unwrap();
        }
    }
    create(
        &home.join(apple::CONTACTS).join("Sources/A1/AddressBook-v22.abcddb"),
        "CREATE TABLE ZABCDRECORD(Z_PK INTEGER PRIMARY KEY, ZFIRSTNAME TEXT, ZLASTNAME TEXT, ZNICKNAME TEXT, ZORGANIZATION TEXT);
         CREATE TABLE ZABCDPHONENUMBER(ZOWNER INTEGER, ZFULLNUMBER TEXT);
         CREATE TABLE ZABCDEMAILADDRESS(ZOWNER INTEGER, ZADDRESS TEXT);
         INSERT INTO ZABCDRECORD VALUES (1, '민지', '박', NULL, NULL), (2, 'Leo', 'Kim', NULL, 'Acme');
         INSERT INTO ZABCDPHONENUMBER VALUES (1, '010-5550-1234');
         INSERT INTO ZABCDEMAILADDRESS VALUES (2, 'Leo@example.com');",
    );
}

/// WhatsApp 의 저장소. 글마다 1분 간격이고 첫 글은 2026-12-21 00:00 UTC 다.
pub fn write_whatsapp(home: &Path) {
    let file = whatsapp::chats_file(home);
    create(
        &file,
        "CREATE TABLE ZWACHATSESSION(Z_PK INTEGER PRIMARY KEY, ZCONTACTJID TEXT, ZPARTNERNAME TEXT, ZUNREADCOUNT INTEGER,
             ZREMOVED INTEGER, ZSESSIONTYPE INTEGER, ZLASTMESSAGEDATE REAL);
         CREATE TABLE ZWAGROUPMEMBER(Z_PK INTEGER PRIMARY KEY, ZCHATSESSION INTEGER, ZMEMBERJID TEXT, ZCONTACTNAME TEXT, ZISACTIVE INTEGER);
         CREATE TABLE ZWAPROFILEPUSHNAME(ZJID TEXT, ZPUSHNAME TEXT);
         CREATE TABLE ZWAMEDIAITEM(Z_PK INTEGER PRIMARY KEY, ZTITLE TEXT, ZVCARDNAME TEXT);
         CREATE TABLE ZWAMESSAGE(Z_PK INTEGER PRIMARY KEY, ZCHATSESSION INTEGER, ZISFROMME INTEGER, ZMESSAGEDATE REAL, ZTEXT TEXT,
             ZMESSAGETYPE INTEGER, ZFROMJID TEXT, ZGROUPMEMBER INTEGER, ZMEDIAITEM INTEGER);
         INSERT INTO ZWACHATSESSION VALUES (1, '14155550100@s.whatsapp.net', 'Mina Park', 1, 0, 0, 819504180.0),
             (2, '120363000000000001@g.us', 'Launch crew', 2, 0, 1, 819504240.0), (3, 'status@broadcast', NULL, 9, 0, 3, 819504300.0),
             (4, '120363000000000002@newsletter', 'News', 4, 0, 5, 819504300.0), (5, '14155550199@s.whatsapp.net', NULL, 0, 0, 0, 819504000.0);
         INSERT INTO ZWAGROUPMEMBER VALUES (1, 2, '777@lid', NULL, 1), (2, 2, '14155550100@s.whatsapp.net', 'Mina', 1), (3, 2, '1@lid', NULL, 0);
         INSERT INTO ZWAPROFILEPUSHNAME VALUES ('777@lid', 'leo'), ('14155550199@s.whatsapp.net', 'Sam');
         INSERT INTO ZWAMEDIAITEM VALUES (1, 'plan.pdf', NULL);
         INSERT INTO ZWAMESSAGE VALUES (1, 5, 0, 819504000.0, 'hello', 0, '14155550199@s.whatsapp.net', NULL, NULL),
             (2, 1, 1, 819504060.0, 'Can you send the quote?', 0, NULL, NULL, NULL),
             (3, 2, 0, 819504120.0, NULL, 6, NULL, NULL, NULL),
             (4, 1, 0, 819504180.0, NULL, 8, '14155550100@s.whatsapp.net', NULL, 1),
             (5, 2, 0, 819504240.0, 'The review moved to 4 pm', 0, '120363000000000001@g.us', 1, NULL),
             (6, 3, 0, 819504300.0, 'a status', 0, NULL, NULL, NULL);",
    );
    create(
        &file.with_file_name("ContactsV2.sqlite"),
        "CREATE TABLE ZWAADDRESSBOOKCONTACT(ZWHATSAPPID TEXT, ZLID TEXT, ZFULLNAME TEXT, ZBUSINESSNAME TEXT);
         INSERT INTO ZWAADDRESSBOOKCONTACT VALUES ('14155550123@s.whatsapp.net', '777', 'Leo Kim', NULL);",
    );
}

/// 알림 센터의 기록. (번들 id, 알림)
pub fn write_notices(home: &Path, all: &[(&str, Notice)]) {
    let c = create(
        &notices::path(home),
        "CREATE TABLE app(app_id INTEGER PRIMARY KEY, identifier TEXT UNIQUE);
         CREATE TABLE record(rec_id INTEGER PRIMARY KEY, app_id INTEGER, data BLOB);",
    );
    for (bundle, n) in all {
        let mut req = Dictionary::new();
        let mut put = |k: &str, v: &str| req.insert(k.into(), Value::String(v.into()));
        put("iden", &n.id);
        put("titl", &n.title);
        put("body", &n.body);
        if let Some(s) = &n.subtitle {
            put("subt", s);
        }
        let mut root = Dictionary::new();
        root.insert("req".into(), Value::Dictionary(req));
        if let Some(at) = n.at {
            root.insert(
                "date".into(),
                Value::Real((at.timestamp() - APPLE_EPOCH) as f64),
            );
        }
        let mut data = Vec::new();
        Value::Dictionary(root).to_writer_binary(&mut data).unwrap();
        c.execute(
            "INSERT OR IGNORE INTO app(identifier) VALUES (?1)",
            [bundle],
        )
        .unwrap();
        c.execute(
            "INSERT INTO record(app_id, data) SELECT app_id, ?2 FROM app WHERE identifier = ?1",
            params![bundle, data],
        )
        .unwrap();
    }
}
