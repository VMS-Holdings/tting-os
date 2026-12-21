//! Slack Web API 를 감싼 읽기와 MCP 도구(`/mcp/slack`). 쓰기는 outputs 만 한다.
//! 읽은 글은 저장하지 않는다. 모아 두는 것은 collect 의 일이다.

mod api;
mod read;
mod text;
mod tools;

pub use api::{Api, SOURCE};
pub use read::{Channel, Place, Slack, person_of, place_of};
pub use text::{body, mentioned, plain, ts_time};
pub use tools::{MCP_NAME, MCP_PATH, READ_TOOLS, account, connected, tools};
