//! `settings.*` RPC (설계서 01 §5 · 02). 설정은 모두 여기로 고친다.
//!
//! - 비밀은 **있는지만** 알려 준다. 값을 읽어 오는 RPC 는 없다.
//! - 재시작이 필요한 설정(포트 · DB)은 `restart_required: true` 를 돌려준다.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{EditOp, Paths};
use tting_os_runtime::Ctx;
use tting_os_secrets::{SecretKey, SecretString};
use tting_os_server_kit::{NoArgs, Rpc};

/// 화면이 `settings.set` 으로 고칠 수 있는 경로. 새 설정 키는 여기 · 화면 · 7개 언어 문구 · 시험을 같은 변경에서 더한다 (02 §5-2).
pub const EDITABLE: &[Editable] = &[
    Editable::new("language", Kind::Language, false),
    Editable::new("theme", Kind::OneOf(&["system", "light", "dark"]), false),
    Editable::new("autostart", Kind::Bool, false),
    Editable::new("tting.shared_oauth", Kind::Bool, false),
    Editable::new("tting.cloud_runs", Kind::Bool, false),
    Editable::new("tting.api_url", Kind::Url, false),
    Editable::new("tting.mcp_url", Kind::Url, false),
    Editable::new("market.show_cloud_only", Kind::Bool, false),
    Editable::new("market.auto_check_updates", Kind::Bool, false),
    Editable::new("ports.app", Kind::Port, true),
    Editable::new("ports.memory", Kind::Port, true),
    Editable::new("db.mode", Kind::OneOf(&["embedded", "external"]), true),
    Editable::new("db.external.host", Kind::Word, true),
    Editable::new("db.external.port", Kind::Port, true),
    Editable::new("db.external.user", Kind::Word, true),
    Editable::new("plugins.channel", Kind::OneOf(&["stable", "beta"]), false),
    Editable::new("plugins.auto_update", Kind::Bool, false),
];

/// 화면이 넣고 지울 수 있는 비밀 이름 (02 §3-1). 플러그인 · 계정 비밀은 그 모듈이 따로 다룬다.
pub const SETTABLE_SECRETS: &[&str] = &[
    "providers/anthropic/api_key",
    "providers/openai/api_key",
    "providers/google/api_key",
    "db/password",
];

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Language,
    /// 빈칸 · 공백 없는 한 낱말 (호스트 · 사용자 이름)
    Word,
    Bool,
    Port,
    /// https, 또는 개발용 http 루프백
    Url,
    OneOf(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct Editable {
    pub path: &'static str,
    pub kind: Kind,
    pub restart_required: bool,
}

impl Editable {
    pub const fn new(path: &'static str, kind: Kind, restart_required: bool) -> Self {
        Self {
            path,
            kind,
            restart_required,
        }
    }
}

#[derive(Debug, Serialize)]
struct PathsView {
    home: String,
    config: String,
    vault: String,
    workspace: String,
    logs: String,
}

#[derive(Debug, Serialize)]
struct SecretView {
    key: String,
    kind: String,
    set: bool,
}

#[derive(Debug, Deserialize)]
struct SetArgs {
    path: String,
    value: Value,
    revision: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LanguageArgs {
    language: String,
}

#[derive(Debug, Deserialize)]
struct RawArgs {
    raw: String,
    revision: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SecretArgs {
    key: String,
    value: Option<String>,
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "settings.get", |ctx, _: NoArgs| async move {
        get(&ctx).await
    });
    r.handle(&ctx, "settings.set", |ctx, a: SetArgs| async move {
        set(&ctx, &a.path, a.value, a.revision.as_deref())
    });
    r.handle(&ctx, "settings.set_language", |ctx, a: LanguageArgs| async move {
        set(&ctx, "language", Value::String(a.language), None)
    });
    r.handle(&ctx, "settings.save_raw", |ctx, a: RawArgs| async move {
        let rev = tting_os_config::replace_config_file(&ctx.paths, a.revision.as_deref(), &a.raw)?;
        ctx.reload_config()?;
        ctx.events.emit("changed", json!({ "scope": "settings" }));
        Ok(json!({ "revision": rev, "restart_required": true }))
    });
    r.handle(
        &ctx,
        "settings.set_secret",
        |ctx, a: SecretArgs| async move {
            let key = settable_key(&a.key)?;
            let value = a
                .value
                .filter(|v| !v.trim().is_empty())
                .ok_or_else(|| AppError::invalid("empty secret"))?;
            ctx.secrets
                .set(&key, SecretString::new(value.trim()))
                .await?;
            ctx.events.emit(
                "changed",
                json!({ "scope": "secrets", "key": key.as_str() }),
            );
            Ok(json!({ "key": key.as_str(), "set": true }))
        },
    );
    r.handle(
        &ctx,
        "settings.delete_secret",
        |ctx, a: SecretArgs| async move {
            let key = settable_key(&a.key)?;
            ctx.secrets.delete(&key).await?;
            ctx.events.emit(
                "changed",
                json!({ "scope": "secrets", "key": key.as_str() }),
            );
            Ok(json!({ "key": key.as_str(), "set": false }))
        },
    );
    r
}

fn settable_key(k: &str) -> AppResult<SecretKey> {
    let invalid = || {
        let mut vars = Map::new();
        vars.insert("key".into(), Value::from(k));
        AppError::invalid(format!("invalid secret key: {k}"))
            .with_key("server.error.invalid_secret_key", vars)
    };
    if !SETTABLE_SECRETS.contains(&k) {
        return Err(invalid());
    }
    SecretKey::parse(k).map_err(|_| invalid())
}

async fn get(ctx: &Ctx) -> AppResult<Value> {
    let (raw, revision) = tting_os_config::read_raw(&ctx.paths)?;
    let c = ctx.config();
    let set_keys: Vec<String> = match ctx.secrets.list("").await {
        Ok(v) => v.into_iter().map(|k| k.as_str().to_string()).collect(),
        Err(_) => Vec::new(),
    };
    let keyring_ok = ctx.secrets.list("").await.is_ok();
    let secrets: Vec<SecretView> = SETTABLE_SECRETS
        .iter()
        .map(|k| SecretView {
            key: (*k).to_string(),
            kind: k.split('/').next().unwrap_or("").to_string(),
            set: set_keys.iter().any(|s| s == k),
        })
        .collect();
    let providers: Map<String, Value> = ["anthropic", "openai", "google"]
        .iter()
        .map(|id| {
            let mode = c
                .providers
                .get(*id)
                .map(|p| p.mode.clone())
                .unwrap_or_else(|| {
                    if *id == "anthropic" {
                        "api_key".into()
                    } else {
                        "off".into()
                    }
                });
            ((*id).to_string(), json!({ "mode": mode }))
        })
        .collect();
    Ok(json!({
        "raw": raw,
        "revision": revision,
        "paths": paths_view(&ctx.paths),
        "dev_home": tting_os_platform::is_dev_home(),
        "language": ctx.lang(),
        "language_configured": c.language(),
        "languages": tting_os_i18n::supported(),
        "theme": c.theme,
        "autostart": c.autostart(),
        "ports": c.ports,
        "db": { "mode": c.db.mode, "port": c.db.port, "external": c.db.external },
        "providers": providers,
        "plugins": { "repo": c.plugins.repo, "channel": c.plugins.channel, "auto_update": c.plugins.auto_update },
        "tting": { "api_url": c.tting.api_url, "mcp_url": c.tting.mcp_url, "cloud_runs": c.tting.cloud_runs },
        "market": c.market,
        "secrets": secrets,
        "keyring_available": keyring_ok,
        "version": tting_os_base::VERSION,
        "platform": tting_os_platform::platform_name(),
    }))
}

fn paths_view(p: &Paths) -> PathsView {
    let s = |x: std::path::PathBuf| x.to_string_lossy().into_owned();
    PathsView {
        home: s(p.home.clone()),
        config: s(p.config_file()),
        vault: s(p.vault_root()),
        workspace: s(p.workspaces_root()),
        logs: s(p.logs_dir()),
    }
}

fn set(ctx: &Ctx, path: &str, value: Value, revision: Option<&str>) -> AppResult<Value> {
    let ed = EDITABLE
        .iter()
        .find(|e| e.path == path)
        .ok_or_else(|| AppError::invalid(format!("not an editable setting: {path}")))?;
    let yaml = validate(ed, value)?;
    let segs: Vec<&str> = path.split('.').collect();
    let rev = tting_os_config::edit_config_file(&ctx.paths, revision, &[EditOp::set(&segs, yaml)])?;
    ctx.reload_config()?;
    ctx.events
        .emit("changed", json!({ "scope": "settings", "path": path }));
    Ok(json!({ "revision": rev, "restart_required": ed.restart_required }))
}

fn validate(ed: &Editable, value: Value) -> AppResult<serde_yaml::Value> {
    let bad = || AppError::invalid(format!("invalid value for {}", ed.path));
    match ed.kind {
        Kind::Language => {
            let s = value.as_str().ok_or_else(bad)?;
            match tting_os_i18n::match_language(s) {
                Some(l) if l == s => Ok(serde_yaml::Value::String(l)),
                _ => {
                    let mut vars = Map::new();
                    vars.insert("language".into(), Value::from(s));
                    Err(AppError::invalid(format!("unsupported language: {s}"))
                        .with_key("server.error.invalid_language", vars))
                }
            }
        }
        Kind::Word => {
            let s = value
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 253 && !s.chars().any(char::is_whitespace))
                .ok_or_else(bad)?;
            Ok(serde_yaml::Value::String(s.to_string()))
        }
        Kind::Url => {
            let s = value.as_str().map(str::trim).ok_or_else(bad)?;
            let u = url::Url::parse(s).map_err(|_| bad())?;
            let loopback = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
            if !(u.scheme() == "https" || (u.scheme() == "http" && loopback))
                || !u.username().is_empty()
                || u.password().is_some()
            {
                return Err(bad());
            }
            Ok(serde_yaml::Value::String(
                s.trim_end_matches('/').to_string(),
            ))
        }
        Kind::Bool => Ok(serde_yaml::Value::Bool(value.as_bool().ok_or_else(bad)?)),
        Kind::Port => {
            let n = value
                .as_u64()
                .filter(|n| (1024..=65535).contains(n))
                .ok_or_else(bad)?;
            Ok(serde_yaml::Value::Number(n.into()))
        }
        Kind::OneOf(opts) => {
            let s = value
                .as_str()
                .filter(|s| opts.contains(s))
                .ok_or_else(bad)?;
            Ok(serde_yaml::Value::String(s.to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tting_os_config::Config;

    fn ctx() -> (tempfile::TempDir, Arc<Ctx>) {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path(), d.path());
        let c = Ctx::for_test(paths, Config::default(), None, None, None);
        (d, c)
    }

    #[tokio::test]
    async fn language_theme_ports() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        r.call("settings.set_language", json!({ "language": "ja" }))
            .await
            .unwrap();
        assert_eq!(c.lang(), "ja");
        let e = r
            .call("settings.set_language", json!({ "language": "de" }))
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("server.error.invalid_language"));
        let out = r
            .call(
                "settings.set",
                json!({ "path": "ports.app", "value": 8123 }),
            )
            .await
            .unwrap();
        assert_eq!(out["restart_required"], true);
        assert_eq!(c.config().ports.app, 8123);
        assert!(
            r.call("settings.set", json!({ "path": "ports.app", "value": 80 }))
                .await
                .is_err()
        );
        assert!(
            r.call(
                "settings.set",
                json!({ "path": "tting.api_url", "value": "x" })
            )
            .await
            .is_err()
        );
        r.call("settings.set", json!({ "path": "theme", "value": "dark" }))
            .await
            .unwrap();
        assert!(c.config().tting.shared_oauth);
        r.call(
            "settings.set",
            json!({ "path": "tting.shared_oauth", "value": false }),
        )
        .await
        .unwrap();
        assert!(!c.config().tting.shared_oauth);
        r.call(
            "settings.set",
            json!({ "path": "plugins.channel", "value": "beta" }),
        )
        .await
        .unwrap();
        r.call(
            "settings.set",
            json!({ "path": "plugins.auto_update", "value": false }),
        )
        .await
        .unwrap();
        assert_eq!(c.config().plugins.channel, "beta");
        assert!(!c.config().plugins.auto_update);
        assert!(
            r.call(
                "settings.set",
                json!({ "path": "plugins.channel", "value": "nightly" })
            )
            .await
            .is_err()
        );
        let g = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(g["theme"], "dark");
        assert_eq!(g["language"], "ja");
        assert_eq!(g["languages"].as_array().unwrap().len(), 7);
    }

    #[tokio::test]
    async fn secrets_are_write_only() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        r.call(
            "settings.set_secret",
            json!({ "key": "providers/anthropic/api_key", "value": "value-123" }),
        )
        .await
        .unwrap();
        let g = r.call("settings.get", json!({})).await.unwrap();
        let text = g.to_string();
        assert!(!text.contains("value-123"));
        let s = g["secrets"].as_array().unwrap();
        assert!(
            s.iter()
                .any(|x| x["key"] == "providers/anthropic/api_key" && x["set"] == true)
        );
        assert!(
            r.call(
                "settings.set_secret",
                json!({ "key": "tting/session", "value": "x" })
            )
            .await
            .is_err()
        );
        r.call(
            "settings.delete_secret",
            json!({ "key": "providers/anthropic/api_key" }),
        )
        .await
        .unwrap();
        let g = r.call("settings.get", json!({})).await.unwrap();
        assert!(
            g["secrets"]
                .as_array()
                .unwrap()
                .iter()
                .all(|x| x["set"] == false)
        );
    }

    #[tokio::test]
    async fn raw_save_rejects_secrets() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        let token = format!("ghp_{}", "a".repeat(36));
        let e = r
            .call(
                "settings.save_raw",
                json!({ "raw": format!("language: en\nx: {token}\n") }),
            )
            .await
            .unwrap_err();
        assert_eq!(e.key(), Some("server.error.secret_in_config"));
        r.call("settings.save_raw", json!({ "raw": "language: fr\n" }))
            .await
            .unwrap();
        assert_eq!(c.lang(), "fr");
    }

    #[tokio::test]
    async fn tting_and_market_settings() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        for (path, value) in [
            ("tting.api_url", json!("https://api.staging.example/")),
            ("tting.mcp_url", json!("http://127.0.0.1:9100/mcp")),
            ("tting.cloud_runs", json!(false)),
            ("market.show_cloud_only", json!(false)),
            ("market.auto_check_updates", json!(false)),
        ] {
            r.call("settings.set", json!({ "path": path, "value": value }))
                .await
                .unwrap();
        }
        let cfg = c.config();
        assert_eq!(cfg.tting.api_url, "https://api.staging.example");
        assert_eq!(cfg.tting.mcp_url, "http://127.0.0.1:9100/mcp");
        assert!(
            !cfg.tting.cloud_runs && !cfg.market.show_cloud_only && !cfg.market.auto_check_updates
        );
        for bad in ["http://evil.example", "https://u:p@x.example", "not a url"] {
            assert!(
                r.call(
                    "settings.set",
                    json!({ "path": "tting.api_url", "value": bad })
                )
                .await
                .is_err(),
                "{bad}"
            );
        }
        let g = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(g["tting"]["cloud_runs"], false);
        assert_eq!(g["market"]["show_cloud_only"], false);
    }
}
