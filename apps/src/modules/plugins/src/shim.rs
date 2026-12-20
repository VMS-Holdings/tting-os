//! `tting-task-manager plugin-mcp <id>` — 독립 stdio MCP 의 CLI 심. 앱 서버 없이 `state.json` 과 스냅샷만으로 돈다.

use std::io::{Read, Write};
use std::process::Stdio;

use serde_json::{Map, Value, json};
use tting_task_manager_base::{AppError, AppResult, legacy};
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

const SECRETS_LINE: &str = "tting_task_manager/secrets";

/// 비밀을 넘기는 줄. 앱 이름이 바뀌기 전에 깔린 플러그인이 첫 줄을 옛 이름으로 기다려서 옛 이름을 먼저 보낸다.
fn secret_lines(secrets: &Map<String, Value>) -> [Value; 2] {
    [legacy::SECRETS_METHOD, SECRETS_LINE]
        .map(|method| json!({"jsonrpc": "2.0", "method": method, "params": secrets}))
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
        for line in secret_lines(&first) {
            writeln!(stdin, "{line}").map_err(AppError::internal)?;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_go_out_under_the_old_name_first_and_then_the_new_one() {
        let secrets: Map<String, Value> = [("token".to_string(), json!("t"))].into_iter().collect();
        let [first, second] = secret_lines(&secrets);
        assert_eq!(first["method"], legacy::SECRETS_METHOD);
        assert_eq!(second["method"], SECRETS_LINE);
        assert_eq!(first["params"], json!({"token": "t"}));
        assert_eq!(first["params"], second["params"]);
    }
}
