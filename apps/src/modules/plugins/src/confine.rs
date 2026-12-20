//! 플러그인 프로세스의 샌드박스 범위. 앱 서버가 띄우는 플러그인과 CLI 심이 띄우는 MCP 프로세스가 같은 범위를 쓴다.
//! `host.run` 으로 부르는 실행 파일은 앱이 샌드박스 밖에서 띄운다(`permissions.run` 허용 목록과 사용자 동의가 경계다).

use std::path::{Path, PathBuf};

use tting_task_manager_config::{Config, Paths};
use tting_task_manager_platform::sandbox::Sandbox;

use crate::manifest::Manifest;
use crate::state;

fn grants(paths: &Paths, id: &str) -> std::collections::BTreeMap<String, String> {
    state::read(paths)
        .get(id)
        .map(|s| s.grants.clone())
        .unwrap_or_default()
}

/// 읽기: 묶음 · 스킬 사본(+ `skills`), vault(`vault:read`). 읽기 · 쓰기: 자기 데이터 폴더, vault(`vault:write`).
/// 네트워크: `permissions.network` 에 하나라도 있으면 연다. Seatbelt · Landlock 은 호스트 이름으로 거를 수 없다.
pub(crate) fn policy(
    paths: &Paths,
    cfg: &Config,
    m: &Manifest,
    bundle: &Path,
    skills: Vec<PathBuf>,
) -> Sandbox {
    let mut exec = vec![bundle.to_path_buf()];
    // 개발 폴더의 `bin/<server>` 는 빌드 결과를 가리키는 링크일 수 있다.
    if let Some(server) = &m.server
        && let Ok(real) =
            std::fs::canonicalize(tting_task_manager_platform::plugin_bin(bundle, &server.bin))
        && let Some(parent) = real.parent()
    {
        exec.push(parent.to_path_buf());
    }
    let mut read = vec![state::user_skills_dir(paths, &m.id)];
    read.extend(skills);
    let mut write = vec![paths.plugin_data_dir(&m.id)];
    let vaults = cfg.vaults.keys().map(|k| paths.vault_dir(k));
    match m.vault_access() {
        Some("write") => write.extend(vaults),
        Some(_) => read.extend(vaults),
        None => {}
    }
    Sandbox {
        name: format!("tting-task-manager.plugin.{}", m.id),
        exec,
        read,
        write,
        network: !m.permissions.network.is_empty()
            && crate::access::grant_of(&grants(paths, &m.id), crate::access::NETWORK)
                != crate::access::Grant::Deny,
    }
}
