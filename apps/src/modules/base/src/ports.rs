/// 앱 서버 (`tting-os-app-server`). MCP `/mcp` · `/mcp/work` · `/agent/*` · `/api/v1/*` · `/plugins/*`.
pub const APP_PORT: u16 = 7990;
/// memory 서버 (`tting-os-memory-server`). 읽기 전용 MCP.
pub const MEMORY_PORT: u16 = 7991;
/// 모든 서버는 루프백에만 묶는다.
pub const HOST: &str = "127.0.0.1";

pub fn app_base_url() -> String {
    format!("http://{HOST}:{}", env_port("TTING_OS_APP_PORT", APP_PORT))
}

pub fn memory_base_url() -> String {
    format!(
        "http://{HOST}:{}",
        env_port("TTING_OS_MEMORY_PORT", MEMORY_PORT)
    )
}

pub fn env_port(var: &str, default: u16) -> u16 {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
