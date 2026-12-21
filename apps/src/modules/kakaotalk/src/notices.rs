//! macOS 알림 센터에 남아 있는 카카오톡 메시지.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tting_task_manager_base::AppResult;
use tting_task_manager_chats::notices;

use crate::BUNDLE_ID;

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
    notices::path(&tting_task_manager_platform::user_home())
}

pub fn readable(p: &Path) -> bool {
    notices::readable(p)
}

/// `iden` 이 `<방>_<글>` 인 것만 메시지다.
fn message(n: notices::Notice) -> Option<Notice> {
    let (room, message) = n.id.split_once('_')?;
    Some(Notice {
        room_id: room.parse().ok()?,
        message_id: message.parse().ok()?,
        title: n.title,
        subtitle: n.subtitle,
        body: n.body,
        at: n.at,
    })
}

pub fn read(p: &Path) -> AppResult<Vec<Notice>> {
    let all = notices::read(p, BUNDLE_ID)?;
    Ok(all.into_iter().filter_map(message).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tting_task_manager_chats::fake;

    #[test]
    fn reads_only_kakaotalk_messages() {
        let home = tempfile::tempdir().unwrap();
        let n = |id: &str, title: &str, subtitle: Option<&str>, body: &str| notices::Notice {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.map(str::to_string),
            body: body.into(),
            at: DateTime::from_timestamp(1_766_307_200, 0),
        };
        fake::write_notices(
            home.path(),
            &[
                (BUNDLE_ID, n("11_501", "민지", None, "점심 먹자")),
                (BUNDLE_ID, n("12_502", "하준", Some("동아리"), "공지 봐 줘")),
                (BUNDLE_ID, n("login", "", None, "로그인 알림")),
                ("com.example.other", n("11_501", "민지", None, "점심 먹자")),
            ],
        );
        let got = read(&notices::path(home.path())).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].room_id, got[0].message_id), (11, 501));
        assert_eq!(got[0].at.unwrap().timestamp(), 1_766_307_200);
        assert_eq!(got[1].subtitle.as_deref(), Some("동아리"));
    }
}
