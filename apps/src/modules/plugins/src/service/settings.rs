//! 플러그인 설정 · 비밀 · MCP 등록 명령.

use std::sync::LazyLock;

use regex::Regex;

use super::*;

static OWN_SECRET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9_]+(\.[a-z0-9_-]+)+$").unwrap());
const OWN_SECRET_KEY_MAX: usize = 128;
const OWN_SECRET_VALUE_MAX: usize = 16 * 1024;

/// 플러그인이 실행 중에 만드는 비밀의 키. 점이 있어 매니페스트가 선언한 키와 겹치지 않는다.
pub(super) fn is_own_secret(key: &str) -> bool {
    key.len() <= OWN_SECRET_KEY_MAX && OWN_SECRET.is_match(key)
}

impl PluginService {
    pub(super) async fn manifest_of(&self, id: &str) -> AppResult<Manifest> {
        if let Some(i) = self.instance(id).await {
            return Ok(i.manifest.clone());
        }
        state::current_dir(&self.ctx.paths, id)
            .map(|(_, m, _)| m)
            .ok_or_else(|| not_installed(id))
    }

    pub async fn configure(
        &self,
        id: &str,
        key: &str,
        value: Value,
        revision: Option<&str>,
    ) -> AppResult<Value> {
        let m = self.manifest_of(id).await?;
        let setting = m.setting(key).ok_or_else(|| {
            AppError::invalid(format!("{id} has no setting {key}"))
                .with_key("server.error.plugin_setting_unknown", vars(&[("key", key)]))
        })?;
        if setting["type"] == "secret" {
            return Err(AppError::invalid(format!("{key} is a secret")).with_key(
                "server.error.plugin_secret_via_configure",
                vars(&[("key", key)]),
            ));
        }
        let op = if value.is_null() {
            EditOp::delete(&["plugins", id, key])
        } else {
            crate::manifest::check_value(setting, &value).map_err(|e| {
                AppError::invalid(format!("{key}: {e}")).with_key(
                    "server.error.plugin_setting_invalid",
                    vars(&[("key", key), ("reason", &e)]),
                )
            })?;
            if setting["type"] == "vault"
                && let Some(v) = value.as_str().filter(|v| !v.is_empty())
                && !self.ctx.config().vaults.contains_key(v)
            {
                return Err(AppError::invalid(format!("no vault {v}"))
                    .with_key("server.error.vault_not_found", vars(&[("name", v)])));
            }
            let y: serde_yaml::Value = serde_yaml::to_value(&value).map_err(AppError::internal)?;
            EditOp::Set {
                path: vec!["plugins".into(), id.to_string(), key.to_string()],
                value: y,
            }
        };
        let rev = tting_task_manager_config::edit_config_file(&self.ctx.paths, revision, &[op])?;
        self.ctx.reload_config()?;
        let values = self.values(&m);
        if let Some(p) = self.instance(id).await.and_then(|i| i.proc.clone())
            && let Err(e) = p
                .request("config_changed", json!({"config": values}), NOTIFY_TIMEOUT)
                .await
        {
            tracing::warn!(plugin = id, error = %e, "config_changed failed");
        }
        Ok(json!({"id": id, "values": values, "revision": rev}))
    }

    pub(super) async fn secret_key(&self, id: &str, key: &str) -> AppResult<SecretKey> {
        let m = self.manifest_of(id).await?;
        if !m.secret_keys().iter().any(|k| k == key) {
            return Err(AppError::invalid(format!("{id} has no secret {key}"))
                .with_key("server.error.plugin_setting_unknown", vars(&[("key", key)])));
        }
        secret_key(id, key)
    }

    pub async fn set_secret(&self, id: &str, key: &str, value: SecretString) -> AppResult<Value> {
        let k = self.secret_key(id, key).await?;
        self.ctx.secrets.set(&k, value).await?;
        self.changed();
        Ok(json!({"id": id, "key": key, "set": true}))
    }

    pub async fn delete_secret(&self, id: &str, key: &str) -> AppResult<Value> {
        let k = self.secret_key(id, key).await?;
        self.ctx.secrets.delete(&k).await?;
        self.changed();
        Ok(json!({"id": id, "key": key, "set": false}))
    }

    /// `host.set_secret`. 오류에는 선언된 키 이름만 적는다 (플러그인이 오류를 로그에 남길 수 있다).
    pub(super) async fn set_own_secret(&self, m: &Manifest, p: &Value) -> AppResult<Value> {
        let key = p["key"].as_str().unwrap_or("");
        if m.secret_keys().iter().any(|k| k == key) {
            return Err(AppError::forbidden(format!(
                "secret {key} is declared in settings, only the person sets it"
            )));
        }
        if !is_own_secret(key) {
            return Err(AppError::invalid(format!(
                "secret key must be dotted lowercase names (up to {OWN_SECRET_KEY_MAX} characters)"
            )));
        }
        let k = secret_key(&m.id, key)?;
        match p.get("value") {
            Some(Value::Null) => {
                self.ctx.secrets.delete(&k).await?;
                Ok(json!({"set": false}))
            }
            Some(Value::String(v)) if (1..=OWN_SECRET_VALUE_MAX).contains(&v.len()) => {
                let v = SecretString::new(v.as_str());
                self.ctx.secrets.set(&k, v).await?;
                Ok(json!({"set": true}))
            }
            _ => Err(AppError::invalid(format!(
                "secret value must be null or a string of 1 to {OWN_SECRET_VALUE_MAX} bytes"
            ))),
        }
    }

    pub async fn mcp_command(&self, id: &str, client: &str) -> AppResult<Value> {
        let m = self.manifest_of(id).await?;
        let mcp = m.mcp.as_ref().ok_or_else(|| {
            AppError::not_found(format!("{id} has no MCP server"))
                .with_key("server.error.plugin_no_mcp", vars(&[("id", id)]))
        })?;
        Ok(json!({"command": mcp_command(client, &mcp.name, id)?}))
    }
}
