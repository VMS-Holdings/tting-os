//! `reqwest::Client` 만들기. 요청마다 만들지 않고 크레이트(또는 구조체)마다 한 번 만들어 재사용한다.

use std::time::Duration;

const USER_AGENT: &str = concat!("tting-task-manager/", env!("CARGO_PKG_VERSION"));

pub fn http_client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT)
        .build()
        .expect("http client")
}

/// 이 컴퓨터의 다른 tting-task-manager 서버용. 프록시를 거치지 않는다. `None` 이면 전체 시간 제한 없음(오래 기다리는 응답).
pub fn loopback_client(timeout: Option<Duration>) -> reqwest::Client {
    let b = reqwest::Client::builder().no_proxy();
    match timeout {
        Some(t) => b.timeout(t),
        None => b,
    }
    .build()
    .expect("loopback http client")
}
