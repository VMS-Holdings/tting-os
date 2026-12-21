//! macOS 알림 기록에 남아 있는 카카오톡 메시지. 전체 디스크 접근 허락이 있어야 열린다.
//! Apple 이 정해 알린 형식이 아니다. 모양이 다르면 그 줄만 건너뛴다.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use plist::Value;
use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, OpenFlags};

use crate::BUNDLE_ID;

const DB: &str = "Library/Group Containers/group.com.apple.usernoted/db2/db";
/// 2001-01-01 (CFAbsoluteTime 의 0) 의 유닉스 초.
const CF_EPOCH: f64 = 978_307_200.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice {
    pub room_id: i64,
    pub message_id: i64,
    /// 1:1 은 상대 이름, 단체 방은 보낸 사람
    pub title: String,
    /// 단체 방의 이름. 없을 수 있다
    pub subtitle: Option<String>,
    pub body: String,
    pub at: Option<DateTime<Utc>>,
}

pub fn path() -> PathBuf {
    tting_task_manager_platform::user_home().join(DB)
}

pub fn readable(p: &Path) -> bool {
    std::fs::File::open(p).is_ok()
}

fn seconds(v: &Value) -> Option<f64> {
    match v {
        Value::Real(f) => Some(*f),
        Value::Integer(i) => i.as_signed().map(|n| n as f64),
        Value::Date(d) => {
            let t: DateTime<Utc> = std::time::SystemTime::from(*d).into();
            Some(t.timestamp() as f64 - CF_EPOCH)
        }
        _ => None,
    }
}

/// `iden` 이 `<방>_<글>` 인 것만 메시지다.
pub fn parse(data: &[u8]) -> Option<Notice> {
    let root = Value::from_reader(std::io::Cursor::new(data)).ok()?;
    let root = root.as_dictionary()?;
    let req = root.get("req")?.as_dictionary()?;
    let s = |k: &str| req.get(k).and_then(Value::as_string).map(str::trim);
    let (room, message) = s("iden")?.split_once('_')?;
    let at = root.get("date").and_then(seconds).filter(|t| *t > 0.0);
    Some(Notice {
        room_id: room.parse().ok()?,
        message_id: message.parse().ok()?,
        title: s("titl").unwrap_or_default().to_string(),
        subtitle: s("subt").filter(|t| !t.is_empty()).map(str::to_string),
        body: s("body").filter(|t| !t.is_empty())?.to_string(),
        at: at.and_then(|t| DateTime::from_timestamp((t + CF_EPOCH) as i64, 0)),
    })
}

pub fn read(p: &Path) -> AppResult<Vec<Notice>> {
    if !readable(p) {
        return Ok(vec![]);
    }
    let err = |e| AppError::unavailable(format!("notification records: {e}"));
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let c = Connection::open_with_flags(p, flags).map_err(err)?;
    let mut q = c
        .prepare(
            "SELECT r.data FROM record r JOIN app a ON r.app_id = a.app_id
             WHERE lower(a.identifier) = ?1 AND r.data IS NOT NULL ORDER BY r.rec_id",
        )
        .map_err(err)?;
    let rows = q
        .query_map([BUNDLE_ID.to_lowercase()], |r| r.get::<_, Vec<u8>>(0))
        .map_err(err)?;
    Ok(rows.filter_map(|d| parse(&d.ok()?)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use plist::Dictionary;

    fn payload(req: &[(&str, &str)], date: f64) -> Vec<u8> {
        let mut r = Dictionary::new();
        for (k, v) in req {
            r.insert((*k).into(), Value::String((*v).into()));
        }
        let mut root = Dictionary::new();
        root.insert("req".into(), Value::Dictionary(r));
        root.insert("date".into(), Value::Real(date));
        let mut out = Vec::new();
        Value::Dictionary(root).to_writer_binary(&mut out).unwrap();
        out
    }

    #[test]
    fn reads_only_kakaotalk_messages() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("db");
        let c = Connection::open(&p).unwrap();
        c.execute_batch(
            "CREATE TABLE app(app_id INTEGER PRIMARY KEY, identifier TEXT);
             CREATE TABLE record(rec_id INTEGER PRIMARY KEY, app_id INTEGER, data BLOB);
             INSERT INTO app VALUES (1, 'com.kakao.KakaoTalkMac'), (2, 'com.example.other');",
        )
        .unwrap();
        let add = |app: i64, data: Vec<u8>| {
            c.execute(
                "INSERT INTO record(app_id, data) VALUES (?1, ?2)",
                (app, data),
            )
            .unwrap();
        };
        let direct = [("iden", "11_501"), ("titl", "민지"), ("body", "점심 먹자")];
        add(1, payload(&direct, 788_000_000.0));
        let group = [
            ("iden", "12_502"),
            ("titl", "하준"),
            ("subt", "동아리"),
            ("body", "공지 봐 줘"),
        ];
        add(1, payload(&group, 788_000_060.0));
        add(
            1,
            payload(&[("iden", "login"), ("body", "로그인 알림")], 1.0),
        );
        add(1, b"broken".to_vec());
        add(2, payload(&direct, 1.0));
        drop(c);
        let got = read(&p).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].room_id, got[0].message_id), (11, 501));
        assert_eq!(got[0].at.unwrap().timestamp(), 1_766_307_200);
        assert_eq!(got[1].subtitle.as_deref(), Some("동아리"));
    }

    #[test]
    fn without_permission_there_are_no_records() {
        assert_eq!(read(Path::new("/nope/db")).unwrap(), vec![]);
        assert!(!readable(Path::new("/nope/db")));
    }
}
