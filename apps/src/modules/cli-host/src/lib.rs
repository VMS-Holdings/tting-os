//! 에이전트 CLI 를 맡는 상주 프로세스(호스트)와, 앱 서버가 거기에 붙는 쪽.
//!
//! 호스트가 CLI 의 stdin · stdout · stderr 를 쥐므로 앱 서버와 데스크톱 앱이 끝나도 CLI 는 계속 돈다.
//! 주고받은 줄은 [`journal::Journal`] 에 번호를 붙여 두고, 앱 서버가 처리했다고 알린 만큼 지운다.
//! 다시 뜬 앱 서버는 마지막으로 맡긴 상태와 그 뒤의 줄을 받아 이어 간다.
//! 엔진(Claude · Antigravity)의 말은 모른다: 줄만 나른다.

mod client;
mod hosts;
mod journal;
mod proto;
mod server;

pub use client::{Attached, Conn, Spawn};
pub use hosts::{BIN_ENV, Hosts, end_all, hosts_dir};
pub use proto::{Entry, EntryKind, Exit, PROTO, SessionInfo, Why};
pub use server::{HostOptions, main};

/// 시험이 한 프로세스 안에서 호스트를 띄워 붙어 본다.
#[doc(hidden)]
pub mod testing {
    use std::sync::Arc;

    use tting_task_manager_platform::LocalStream;

    use crate::server::{Host, serve_stream};
    use crate::{Conn, HostOptions};

    pub struct TestHost(Arc<Host>);

    impl TestHost {
        pub fn new(opt: HostOptions) -> Self {
            Self(Host::new(opt))
        }

        /// 호스트가 정리할 때마다 하는 일. 끝나도 되면 `true`.
        pub fn tidy(&self) -> bool {
            self.0.tidy()
        }

        pub async fn join(&self) -> Arc<Conn> {
            let (here, there) = tokio::io::duplex(1 << 16);
            tokio::spawn(serve_stream(self.0.clone(), LocalStream::new(there)));
            Conn::open(LocalStream::new(here)).await.unwrap()
        }
    }
}
