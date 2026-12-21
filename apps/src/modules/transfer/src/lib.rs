//! 데이터 묶음(`tting-task-manager-data`)의 공용 부분: 레코드 종류 · 스키마 검사 · 날짜 폴더 · 쪽 나누기 · id 맞추기 · 결과 집계.
//! 표와 파일을 읽고 쓰는 일은 그 자료의 주인 크레이트 `transfer` 모듈이 한다.

mod batch;
pub mod dated;
mod ids;
mod page;
pub mod schema;
mod tally;

pub use batch::{Batch, RECORDS, content};
pub use ids::{is_own, local_id, resolve, set_alias};
pub use page::{Page, PageBuilder};
pub use tally::{Counts, Outcome, Problem, Tally, import_list, import_rows, newer, trying};

use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "tting-task-manager-data";
/// 2: 레코드를 날짜별 폴더에 나눈다. 1 의 `records/<종류>.jsonl` 도 읽는다.
pub const VERSION: u64 = 2;

/// 레코드 종류. 적힌 순서가 가져오는 순서다 (앞의 것을 뒤의 것이 가리킨다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Task,
    Folder,
    Chat,
    Run,
    PreviewComment,
    File,
    Memory,
    MemoryLink,
    MemoryActivity,
    VaultDoc,
    GraphNode,
    GraphEdge,
    Knowledge,
    KnowledgeJudgment,
    KnowledgeConflict,
    Note,
}

impl Kind {
    pub const ALL: [Kind; 16] = [
        Kind::Task,
        Kind::Folder,
        Kind::Chat,
        Kind::Run,
        Kind::PreviewComment,
        Kind::File,
        Kind::Memory,
        Kind::MemoryLink,
        Kind::MemoryActivity,
        Kind::VaultDoc,
        Kind::GraphNode,
        Kind::GraphEdge,
        Kind::Knowledge,
        Kind::KnowledgeJudgment,
        Kind::KnowledgeConflict,
        Kind::Note,
    ];

    /// `record` 값. 묶음 안 파일 이름(`records/<이름>.jsonl`)이기도 하다.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Task => "task",
            Kind::Folder => "folder",
            Kind::Chat => "chat",
            Kind::Run => "run",
            Kind::PreviewComment => "preview_comment",
            Kind::File => "file",
            Kind::Memory => "memory",
            Kind::MemoryLink => "memory_link",
            Kind::MemoryActivity => "memory_activity",
            Kind::VaultDoc => "vault_doc",
            Kind::GraphNode => "graph_node",
            Kind::GraphEdge => "graph_edge",
            Kind::Knowledge => "knowledge",
            Kind::KnowledgeJudgment => "knowledge_judgment",
            Kind::KnowledgeConflict => "knowledge_conflict",
            Kind::Note => "note",
        }
    }

    pub fn section(self) -> &'static str {
        match self {
            Kind::Task | Kind::Folder | Kind::PreviewComment => "tasks",
            Kind::Chat => "chats",
            Kind::Run => "runs",
            Kind::File => "files",
            Kind::Memory | Kind::MemoryLink | Kind::MemoryActivity => "memory",
            Kind::VaultDoc => "vault",
            Kind::GraphNode | Kind::GraphEdge => "graph",
            Kind::Knowledge | Kind::KnowledgeJudgment | Kind::KnowledgeConflict => "knowledge",
            Kind::Note => "notes",
        }
    }

    pub fn parse(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }
}

pub const SECTIONS: [&str; 9] = [
    "tasks",
    "chats",
    "runs",
    "files",
    "memory",
    "knowledge",
    "graph",
    "vault",
    "notes",
];

/// 이미 있는 것과 겹칠 때.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// 없는 것은 더하고, 들어온 것이 더 새것이면 고친다.
    #[default]
    Merge,
    AddOnly,
    Overwrite,
}

pub const MODES: [&str; 3] = ["merge", "add_only", "overwrite"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_sections_match() {
        for k in Kind::ALL {
            assert_eq!(Kind::parse(k.name()), Some(k));
            assert_eq!(serde_json::to_value(k).unwrap(), k.name());
            assert!(SECTIONS.contains(&k.section()));
        }
        assert_eq!(serde_json::to_value(Mode::AddOnly).unwrap(), MODES[1]);
    }
}
