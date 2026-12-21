pub const APP_PORT: u16 = 7990;
/// 읽기 전용 Memory MCP 의 앱 서버 경로.
pub const MEMORY_MCP_PATH: &str = "/mcp/memory";
/// 모든 서버는 루프백에만 묶는다.
pub const HOST: &str = "127.0.0.1";

pub fn env_port(var: &str, default: u16) -> u16 {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
