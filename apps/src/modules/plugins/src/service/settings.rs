//! 플러그인 설정 · 비밀 · MCP 등록 명령.

use super::*;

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

    pub async fn mcp_command(&self, id: &str, client: &str) -> AppResult<Value> {
        let m = self.manifest_of(id).await?;
        let mcp = m.mcp.as_ref().ok_or_else(|| {
            AppError::not_found(format!("{id} has no MCP server"))
                .with_key("server.error.plugin_no_mcp", vars(&[("id", id)]))
        })?;
        Ok(json!({"command": mcp_command(client, &mcp.name, id)?}))
    }
}
