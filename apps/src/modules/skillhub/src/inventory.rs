//! 설치된 에이전트가 읽는 스킬 폴더와 MCP 서버 설정을 한 번에 모은다.

use std::collections::HashSet;

use crate::providers::{Found, Homes, McpEntry, PROVIDERS, Provider};

/// 같은 id 가 여러 곳에 있으면 사용자 → 프로젝트 → 플러그인 → 동기화 → 내장 순으로 하나만 남긴다.
pub(crate) fn skills(homes: &Homes) -> Vec<Found> {
    let mut all: Vec<Found> = installed(homes)
        .flat_map(|p| p.agent().skills(homes))
        .collect();
    all.sort_by_key(|f| (f.provider, f.source));
    let mut seen = HashSet::new();
    all.retain(|f| seen.insert((f.provider, f.id.clone())));
    all.sort_by(|a, b| (a.provider, &a.id).cmp(&(b.provider, &b.id)));
    all
}

pub(crate) fn mcp(homes: &Homes) -> Vec<McpEntry> {
    let mut all: Vec<McpEntry> = installed(homes)
        .flat_map(|p| p.agent().mcp(homes))
        .collect();
    all.sort_by_key(|m| (m.provider, m.scope));
    let mut seen = HashSet::new();
    all.retain(|m| seen.insert((m.provider, m.name.clone())));
    all
}

fn installed(homes: &Homes) -> impl Iterator<Item = Provider> + '_ {
    PROVIDERS.into_iter().filter(|p| p.agent().installed(homes))
}

/// 스킬 id 의 마지막 `:` 뒤. 폴더 이름과 같고, 보관함의 이름이 된다.
pub(crate) fn leaf(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}
