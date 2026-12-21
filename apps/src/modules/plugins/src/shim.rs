//! `tting-task-manager plugin-mcp <id>` — 독립 stdio MCP 의 CLI 심. 앱 서버 없이 `state.json` 과 스냅샷만으로 돈다.

use std::io::{Read, Write};
use std::process::Stdio;

use serde_json::{Map, Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::Paths;
use tting_task_manager_secrets::{SecretKey, SecretStore};

use tting_task_manager_base::vars;

/// 매니페스트에 선언한 비밀만 꺼낸다. 앱 서버 내부 RPC `plugins.secrets` 와 앱 서버가 꺼졌을 때의 CLI 가 쓴다.
pub async fn declared_secrets(
    paths: &Paths,
    secrets: &dyn SecretStore,
    id: &str,
) -> AppResult<Map<String, Value>> {
    let (_, m, _) =
        crate::state::current_dir(paths, id).ok_or_else(|| crate::service::not_installed(id))?;
    let mut out = Map::new();
    for key in m.secret_keys() {
        let k = SecretKey::parse(&crate::state::secret_ref(id, &key))?;
        if let Some(v) = secrets.get(&k).await? {
            out.insert(key, Value::from(v.expose()));
        }
    }
    Ok(out)
}

/// 지금 버전의 `server.bin` 을 `mcp.args` 로 띄우고 표준 입출력을 잇는다. 종료 코드를 돌려준다.
pub async fn run(paths: &Paths, first: Map<String, Value>, id: &str, lang: &str) -> AppResult<i32> {
    let (dir, m, _) =
        crate::state::current_dir(paths, id).ok_or_else(|| crate::service::not_installed(id))?;
    let (Some(server), Some(mcp)) = (&m.server, &m.mcp) else {
        return Err(AppError::not_found(format!("{id} has no MCP server"))
            .with_key("server.error.plugin_no_mcp", vars(&[("id", id)])));
    };
    crate::storage::prepare(paths, id, &dir)?;
    let cfg = tting_task_manager_config::load(paths)?;
    let sandbox = crate::confine::policy(paths, &cfg, &m, &dir, Vec::new());
    let mut cmd = tting_task_manager_platform::sandbox::command(
        &tting_task_manager_platform::plugin_bin(&dir, &server.bin),
        &sandbox,
    )?;
    tting_task_manager_platform::prepare_command(&mut cmd);
    cmd.args(&mcp.args)
        .current_dir(&dir)
        .env_clear()
        .envs(crate::host::inherited_env())
        .envs(crate::service::plugin_env(paths, &m, &dir, lang))
        .stdin(Stdio::piped())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::unavailable(format!("{id}: {e}")))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| AppError::internal("stdin"))?;
    if !first.is_empty() {
        let line =
            json!({"jsonrpc": "2.0", "method": "tting_task_manager/secrets", "params": first});
        writeln!(stdin, "{line}").map_err(AppError::internal)?;
    }
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut input = std::io::stdin().lock();
        while let Ok(n) = input.read(&mut buf) {
            if n == 0
                || stdin
                    .write_all(&buf[..n])
                    .and_then(|_| stdin.flush())
                    .is_err()
            {
                break;
            }
        }
    });
    let status = tokio::task::spawn_blocking(move || child.wait())
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::internal)?;
    Ok(status.code().unwrap_or(1))
}
