//! 날짜별 폴더 `records/<날짜>/<종류>.jsonl`. 날짜는 레코드를 만든 날(앱 시간대)이고, 만든 때가 없는 종류는 `undated/` 에 둔다.

use chrono::{DateTime, NaiveDate};
use serde_json::Value;
use tting_task_manager_base::time::kst_date;

use crate::Kind;

pub const UNDATED: &str = "undated";
pub const MANIFEST_FILE: &str = "manifest.json";
pub const GUIDE_FILE: &str = "README.md";
pub const SCHEMA_FILE: &str = "schema.json";
/// 내보낸 폴더와 가져올 폴더에 함께 두는 설명서. CLI 에 넣는 tting-task-manager 스킬의 한 파일이기도 하다.
pub const GUIDE: &str = include_str!("../../../../skills/agents/tting-task-manager/DATA.md");
pub const SCHEMA_TEXT: &str = include_str!("../schema/v1.json");

/// 날짜를 정하는 칸. 앞의 것부터 본다.
pub fn day_fields(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Task | Kind::Memory => &["created_at", "updated_at"],
        Kind::Chat => &["started_at"],
        Kind::Run => &["started_at", "updated_at"],
        Kind::Folder
        | Kind::PreviewComment
        | Kind::File
        | Kind::VaultDoc
        | Kind::Knowledge
        | Kind::KnowledgeConflict => &["created_at"],
        Kind::MemoryActivity => &["occurred_at"],
        Kind::KnowledgeJudgment => &["at"],
        Kind::Note => &["created", "updated"],
        Kind::MemoryLink | Kind::GraphNode | Kind::GraphEdge => &[],
    }
}

/// 레코드가 들어갈 날짜. 대화는 첫 메시지의 날이다(긴 대화는 날마다 나뉜다).
pub fn day_of(kind: Kind, v: &Value) -> Option<NaiveDate> {
    let first_message = (kind == Kind::Chat).then(|| &v["messages"][0]["at"]);
    first_message
        .into_iter()
        .chain(day_fields(kind).iter().map(|k| &v[*k]))
        .find_map(|t| DateTime::parse_from_rfc3339(t.as_str()?).ok())
        .map(|t| kst_date(t.to_utc()))
}

pub fn folder_of(kind: Kind, v: &Value) -> String {
    day_of(kind, v).map_or_else(|| UNDATED.to_string(), |d| d.to_string())
}

/// `records/` 아래 폴더 이름이 뜻하는 것.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// `records/` 바로 아래(버전 1) 또는 그냥 파일.
    Any,
    Day(NaiveDate),
    Undated,
}

impl Folder {
    pub fn parse(name: &str) -> Option<Self> {
        if name == UNDATED {
            return Some(Folder::Undated);
        }
        name.parse().ok().map(Folder::Day)
    }

    /// 레코드가 이 폴더에 맞지 않으면 그 까닭.
    pub fn misfit(self, kind: Kind, v: &Value) -> Option<String> {
        match (self, day_of(kind, v)) {
            (Folder::Day(d), Some(x)) if d != x => Some(format!(
                "made on {x} but it is in records/{d}/; put it in records/{x}/"
            )),
            (Folder::Undated, Some(x)) => Some(format!(
                "made on {x}; put it in records/{x}/, not {UNDATED}/"
            )),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_day_is_when_it_was_made_in_the_app_time_zone() {
        let task =
            json!({"created_at": "2026-12-17T16:30:00Z", "updated_at": "2026-12-19T00:00:00Z"});
        assert_eq!(folder_of(Kind::Task, &task), "2026-12-18", "01:30 in Seoul");
        let chat = json!({"started_at": "2026-12-01T00:00:00Z", "messages": [{"at": "2026-12-05T03:00:00+09:00"}]});
        assert_eq!(folder_of(Kind::Chat, &chat), "2026-12-05");
        assert_eq!(
            folder_of(Kind::Chat, &json!({"started_at": "2026-12-01T00:00:00Z"})),
            "2026-12-01"
        );
        assert_eq!(
            folder_of(Kind::Task, &json!({"updated_at": "2026-12-03T00:00:00Z"})),
            "2026-12-03"
        );
        assert_eq!(
            folder_of(
                Kind::GraphNode,
                &json!({"created_at": "2026-12-03T00:00:00Z"})
            ),
            UNDATED
        );
        assert_eq!(
            folder_of(Kind::Task, &json!({"created_at": "yesterday"})),
            UNDATED
        );
    }

    #[test]
    fn a_record_in_the_wrong_folder_is_named() {
        let task = json!({"created_at": "2026-12-17T00:00:00Z"});
        let day = Folder::parse("2026-12-18").unwrap();
        assert!(
            day.misfit(Kind::Task, &task)
                .unwrap()
                .contains("records/2026-12-17/")
        );
        assert_eq!(
            Folder::parse("2026-12-17")
                .unwrap()
                .misfit(Kind::Task, &task),
            None
        );
        assert!(Folder::Undated.misfit(Kind::Task, &task).is_some());
        assert_eq!(Folder::Undated.misfit(Kind::MemoryLink, &json!({})), None);
        assert_eq!(day.misfit(Kind::Task, &json!({})), None);
        assert_eq!(Folder::parse("notes"), None);
    }
}
