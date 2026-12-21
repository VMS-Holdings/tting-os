//! macOS 알림 센터에 남아 있는 알림. 전체 디스크 접근 허락이 있어야 열린다.
//! Apple 이 정해 알린 형식이 아니다. 모양이 다르면 그 줄만 건너뛴다.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use plist::Value;
use serde::Serialize;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::{Connection, OpenFlags};

use crate::db::{APPLE_EPOCH, apple_time};

const DB: &str = "Library/Group Containers/group.com.apple.usernoted/db2/db";

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Notice {
    /// 앱이 붙인 id
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub body: String,
    pub at: Option<DateTime<Utc>>,
}

pub fn path(home: &Path) -> PathBuf {
    home.join(DB)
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
            Some((t.timestamp() - APPLE_EPOCH) as f64)
        }
        _ => None,
    }
}

/// 본문이 없는 알림은 읽을 것이 없다.
fn parse(data: &[u8]) -> Option<Notice> {
    let root = Value::from_reader(std::io::Cursor::new(data)).ok()?;
    let root = root.as_dictionary()?;
    let req = root.get("req")?.as_dictionary()?;
    let s = |k: &str| {
        let v = req.get(k).and_then(Value::as_string).map(str::trim);
        v.filter(|t| !t.is_empty()).map(str::to_string)
    };
    let at = root.get("date").and_then(seconds).filter(|t| *t > 0.0);
    Some(Notice {
        id: s("iden").unwrap_or_default(),
        title: s("titl").unwrap_or_default(),
        subtitle: s("subt"),
        body: s("body")?,
        at: at.and_then(|t| apple_time(t.floor())),
    })
}

/// 이 앱(번들 id)의 알림. 오래된 것부터.
pub fn read(p: &Path, bundle: &str) -> AppResult<Vec<Notice>> {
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
        .query_map([bundle.to_lowercase()], |r| r.get::<_, Vec<u8>>(0))
        .map_err(err)?;
    Ok(rows.filter_map(|d| parse(&d.ok()?)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn reads_only_this_apps_notices() {
        let home = tempfile::tempdir().unwrap();
        let n = |id: &str, title: &str, subtitle: Option<&str>, body: &str| Notice {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.map(str::to_string),
            body: body.into(),
            at: DateTime::from_timestamp(1_766_307_200, 0),
        };
        let mine = [
            n("a1", "민지", None, "점심 먹자"),
            n("a2", "하준", Some("동아리"), "공지 봐 줘"),
        ];
        let empty = n("a3", "민지", None, "");
        fake::write_notices(
            home.path(),
            &[
                ("jp.naver.line.mac", mine[0].clone()),
                ("com.example.other", n("b1", "다른 앱", None, "읽지 않는다")),
                ("jp.naver.line.mac", empty),
                ("jp.naver.line.mac", mine[1].clone()),
            ],
        );
        let got = read(&path(home.path()), "jp.naver.LINE.mac").unwrap();
        assert_eq!(got, mine);
    }

    #[test]
    fn without_permission_there_are_no_records() {
        assert_eq!(read(Path::new("/nope/db"), "x").unwrap(), vec![]);
        assert!(!readable(Path::new("/nope/db")));
    }
}
