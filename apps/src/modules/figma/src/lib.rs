//! Figma REST API 를 감싼 읽기와 MCP 도구(`/mcp/figma`). 쓰기(댓글)는 outputs 만 한다.
//! 읽은 것은 저장하지 않는다. 내려받은 그림만 캐시 폴더에 잠깐 둔다.

mod api;
mod comments;
mod export;
mod link;
mod node;
mod tools;

pub use api::{Api, is_busy};
pub use comments::{Comment, comments, thread_of};
pub use link::{Place, files_in, node_id, place, place_of};
pub use tools::{MCP_NAME, MCP_PATH, READ_TOOLS, account, connected, tools};
pub use tting_task_manager_accounts::figma::{API, PROVIDER as SOURCE, handle};
