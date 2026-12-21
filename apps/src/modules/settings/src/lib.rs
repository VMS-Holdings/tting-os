//! `settings.*` · `skills.*` RPC. 설정 · 배치 주기 · 지침 사본은 모두 여기로 고친다.
//! 비밀은 있는지만 알려 주고 값을 읽어 오는 RPC 는 없다.

mod loops;
mod prompts;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult, vars};
use tting_task_manager_config::{EditOp, Paths};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

/// 화면이 `settings.set` 으로 고칠 수 있는 경로. 새 설정 키는 여기 · 화면 · 7개 언어 문구 · 시험을 같은 변경에서 더한다.
pub const EDITABLE: &[Editable] = &[
    Editable::new("language", Kind::Language, false),
    Editable::new("theme", Kind::OneOf(&["system", "light", "dark"]), false),
    Editable::new("autostart", Kind::Bool, false),
    Editable::new("tting.cloud_runs", Kind::Bool, false),
    Editable::new("tting.api_url", Kind::Url, false),
    Editable::new("tting.mcp_url", Kind::Url, false),
    Editable::new("ports.app", Kind::Port, true),
    Editable::new("plugins.channel", Kind::OneOf(&["stable", "beta"]), false),
    Editable::new("plugins.auto_update", Kind::Bool, false),
    Editable::new("notifications.approval.app", Kind::Bool, false),
    Editable::new("notifications.approval.os", Kind::Bool, false),
    Editable::new("notifications.approval.tting", Kind::Bool, false),
    Editable::new("notifications.question.app", Kind::Bool, false),
    Editable::new("notifications.question.os", Kind::Bool, false),
    Editable::new("notifications.question.tting", Kind::Bool, false),
    Editable::new("notifications.result.app", Kind::Bool, false),
    Editable::new("notifications.result.os", Kind::Bool, false),
    Editable::new("notifications.result.tting", Kind::Bool, false),
    Editable::new("notifications.mail.app", Kind::Bool, false),
    Editable::new("notifications.mail.os", Kind::Bool, false),
    Editable::new("notifications.mail.tting", Kind::Bool, false),
    Editable::new("notifications.account.app", Kind::Bool, false),
    Editable::new("notifications.account.os", Kind::Bool, false),
    Editable::new("notifications.account.tting", Kind::Bool, false),
    Editable::new("notifications.work.app", Kind::Bool, false),
    Editable::new("notifications.work.os", Kind::Bool, false),
    Editable::new("notifications.work.tting", Kind::Bool, false),
    Editable::new("notifications.tting.app", Kind::Bool, false),
    Editable::new("notifications.tting.os", Kind::Bool, false),
    Editable::new("notifications.system.app", Kind::Bool, false),
    Editable::new("notifications.system.os", Kind::Bool, false),
    Editable::new("notifications.system.tting", Kind::Bool, false),
    Editable::new("notifications.tting_text", Kind::Bool, false),
    Editable::new("notifications.quiet.enabled", Kind::Bool, false),
    Editable::new("notifications.quiet.from", Kind::Time, false),
    Editable::new("notifications.quiet.to", Kind::Time, false),
    Editable::new("remote.enabled", Kind::Bool, false),
    Editable::new("telemetry.usage", Kind::Bool, false),
    Editable::new("shortcuts.quick_chat", Kind::Shortcut, false),
    Editable::new("knowledge.skip_issues", Kind::Words, false),
    Editable::new("skills.dirs", Kind::Folders, false),
    Editable::new("assistant.name", Kind::Text(NAME_CHARS), false),
    Editable::new("assistant.persona", Kind::Text(PERSONA_CHARS), false),
    Editable::new("assistant.look", Kind::Text(PERSONA_CHARS), false),
    Editable::new("assistant.call.enabled", Kind::Bool, false),
    Editable::new("assistant.voice.enabled", Kind::Bool, false),
    Editable::new("assistant.desktop.enabled", Kind::Bool, false),
];

const NAME_CHARS: usize = 40;
const PERSONA_CHARS: usize = 4000;

#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Language,
    Bool,
    Port,
    /// https, 또는 개발용 http 루프백
    Url,
    /// `HH:MM`
    Time,
    /// `Alt+Space`. 빈 글은 끔
    Shortcut,
    /// 말 목록. 앞뒤 빈칸과 겹친 말은 뺀다
    Words,
    /// 폴더의 절대 경로 목록. 겹친 것은 뺀다
    Folders,
    /// 글. 앞뒤 빈칸은 떼고, 이 글자 수를 넘으면 받지 않는다
    Text(usize),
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

/// 쓰지 않게 된 모델 제공자 API 키(0.1.39 까지의 「API 키」 메뉴)를 비밀 저장소에서 지운다.
pub async fn drop_provider_keys(ctx: &Ctx) -> AppResult<()> {
    for k in ctx.secrets.list("providers/").await? {
        ctx.secrets.delete(&k).await?;
    }
    Ok(())
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &ctx,
        "settings.get",
        |c, _: NoArgs| async move { get(&c).await },
    );
    r.handle(&ctx, "settings.set", |c, a: SetArgs| async move {
        set(&c, &a.path, a.value, a.revision.as_deref())
    });
    r.handle(
        &ctx,
        "settings.set_language",
        |c, a: LanguageArgs| async move { set(&c, "language", Value::String(a.language), None) },
    );
    r.handle(&ctx, "settings.save_raw", |c, a: RawArgs| async move {
        let rev = tting_task_manager_config::replace_config_file(
            &c.paths,
            a.revision.as_deref(),
            &a.raw,
        )?;
        c.reload_config()?;
        c.events.changed("settings");
        Ok(json!({ "revision": rev, "restart_required": true }))
    });
    r.handle(&ctx, "settings.loops", |c, _: NoArgs| async move {
        Ok(loops::view(&c))
    });
    r.handle(
        &ctx,
        "settings.set_loop",
        |c, a: loops::LoopArgs| async move { loops::set(&c, a) },
    );
    r.handle(&ctx, "skills.list", |c, _: NoArgs| async move {
        Ok(prompts::list(&c))
    });
    r.handle(&ctx, "skills.get", |c, a: prompts::SkillArgs| async move {
        prompts::get(&c, &a.id)
    });
    r.handle(&ctx, "skills.save", |c, a: prompts::SaveArgs| async move {
        prompts::save(&c, a)
    });
    r.handle(
        &ctx,
        "skills.reset",
        |c, a: prompts::SkillArgs| async move { prompts::reset(&c, &a.id) },
    );
    r
}

async fn get(ctx: &Ctx) -> AppResult<Value> {
    let (raw, revision) = tting_task_manager_config::read_raw(&ctx.paths)?;
    let c = ctx.config();
    Ok(json!({
        "raw": raw,
        "revision": revision,
        "paths": paths_view(&ctx.paths),
        "dev_home": tting_task_manager_platform::is_dev_home(),
        "language": ctx.lang(),
        "language_configured": c.language(),
        "languages": tting_task_manager_i18n::supported(),
        "theme": c.theme,
        "autostart": c.autostart(),
        "ports": c.ports,
        "plugins": { "repo": c.plugins.repo, "channel": c.plugins.channel, "auto_update": c.plugins.auto_update },
        "tting": { "api_url": c.tting.api_url, "mcp_url": c.tting.mcp_url, "cloud_runs": c.tting.cloud_runs },
        "notifications": c.notifications,
        "shortcuts": {
            "quick_chat": c.quick_chat_shortcut(),
            "quick_chat_default": tting_task_manager_platform::QUICK_CHAT_SHORTCUT,
        },
        "knowledge": { "skip_issues": c.knowledge.skip_issues },
        "telemetry": { "usage": c.telemetry.usage },
        "assistant": c.assistant,
        "skills": { "dirs": c.skills.dirs },
        "version": tting_task_manager_base::VERSION,
        "platform": tting_task_manager_platform::platform_name(),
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
    let rev = tting_task_manager_config::edit_config_file(
        &ctx.paths,
        revision,
        &[EditOp::set(&segs, yaml)],
    )?;
    ctx.reload_config()?;
    ctx.events.changed_with("settings", json!({ "path": path }));
    Ok(json!({ "revision": rev, "restart_required": ed.restart_required }))
}

fn validate(ed: &Editable, value: Value) -> AppResult<serde_yaml::Value> {
    let bad = || AppError::invalid(format!("invalid value for {}", ed.path));
    match ed.kind {
        Kind::Language => {
            let s = value.as_str().ok_or_else(bad)?;
            match tting_task_manager_i18n::match_language(s) {
                Some(l) if l == s => Ok(serde_yaml::Value::String(l)),
                _ => Err(AppError::invalid(format!("unsupported language: {s}"))
                    .with_key("server.error.invalid_language", vars(&[("language", s)]))),
            }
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
        Kind::Time => {
            let s = value.as_str().map(str::trim).ok_or_else(bad)?;
            tting_task_manager_config::minute_of(s).ok_or_else(bad)?;
            Ok(serde_yaml::Value::String(s.to_string()))
        }
        Kind::Shortcut => {
            let s = value.as_str().map(str::trim).ok_or_else(bad)?;
            let keys = if s.is_empty() {
                String::new()
            } else {
                tting_task_manager_config::normalize_shortcut(s).ok_or_else(bad)?
            };
            Ok(serde_yaml::Value::String(keys))
        }
        Kind::Words => {
            let mut words: Vec<String> = Vec::new();
            for v in value.as_array().ok_or_else(bad)? {
                let w = v.as_str().map(str::trim).ok_or_else(bad)?;
                let dup = words.iter().any(|x| x.to_lowercase() == w.to_lowercase());
                if !w.is_empty() && !dup {
                    words.push(w.to_string());
                }
            }
            Ok(words.into())
        }
        Kind::Folders => {
            let mut dirs: Vec<String> = Vec::new();
            for v in value.as_array().ok_or_else(bad)? {
                let dir = v.as_str().map(str::trim).ok_or_else(bad)?;
                if !std::path::Path::new(dir).is_absolute() {
                    return Err(bad());
                }
                let dir = dir.trim_end_matches(['/', '\\']).to_string();
                if !dirs.contains(&dir) {
                    dirs.push(dir);
                }
            }
            Ok(dirs.into())
        }
        Kind::Text(max) => {
            let s = value.as_str().map(str::trim).ok_or_else(bad)?;
            if s.chars().count() > max {
                return Err(bad());
            }
            Ok(serde_yaml::Value::String(s.to_string()))
        }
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
    use tting_task_manager_secrets::{SecretKey, SecretString};
    use tting_task_manager_testkit::TestCtx;

    fn ctx() -> (TestCtx, Arc<Ctx>) {
        let t = TestCtx::new("{}");
        let c = t.ctx.clone();
        (t, c)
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
        assert!(c.config().tting.cloud_runs);
        r.call(
            "settings.set",
            json!({ "path": "tting.cloud_runs", "value": false }),
        )
        .await
        .unwrap();
        assert!(!c.config().tting.cloud_runs);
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
        let l = r.call("settings.loops", json!({})).await.unwrap();
        assert!(!l["items"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn unused_provider_keys_are_removed() {
        let (_d, c) = ctx();
        for k in ["providers/openai/api_key", "plugins/x/token"] {
            let k = SecretKey::parse(k).unwrap();
            c.secrets.set(&k, SecretString::new("v")).await.unwrap();
        }
        drop_provider_keys(&c).await.unwrap();
        let left = c.secrets.list("").await.unwrap();
        assert_eq!(left, [SecretKey::parse("plugins/x/token").unwrap()]);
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
    async fn notification_settings() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        let v = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(
            v["notifications"]["mail"],
            json!({"app": true, "os": false, "tting": false})
        );
        assert_eq!(v["notifications"]["result"]["tting"], true);
        assert_eq!(v["notifications"]["tting_text"], false);
        assert_eq!(v["notifications"]["quiet"]["enabled"], false);
        let set = |path: &'static str, value: Value| {
            let r = &r;
            async move {
                r.call("settings.set", json!({"path": path, "value": value}))
                    .await
            }
        };
        set("notifications.mail.os", json!(true)).await.unwrap();
        set("notifications.quiet.enabled", json!(true))
            .await
            .unwrap();
        set("notifications.quiet.from", json!("22:30"))
            .await
            .unwrap();
        set("notifications.result.tting", json!(false))
            .await
            .unwrap();
        set("notifications.question.tting", json!(true))
            .await
            .unwrap();
        set("notifications.tting_text", json!(true)).await.unwrap();
        set("notifications.tting.os", json!(false)).await.unwrap();
        assert!(
            set("notifications.tting.tting", json!(true)).await.is_err(),
            "받은 알림은 되보내지 않는다"
        );
        assert!(set("notifications.quiet.to", json!("25:00")).await.is_err());
        assert!(
            set("notifications.approval.app", json!("yes"))
                .await
                .is_err()
        );
        let n = c.config().notifications;
        assert!(n.mail.os && n.mail.app && n.quiet.enabled);
        assert!(n.result.os && !n.result.tting && n.question.tting);
        assert!(n.tting_text && n.tting.app && !n.tting.os);
        assert_eq!(
            (n.quiet.from.as_str(), n.quiet.to.as_str()),
            ("22:30", "08:00")
        );
        assert!(n.quiet.covers(23 * 60) && n.quiet.covers(7 * 60) && !n.quiet.covers(12 * 60));
    }

    #[tokio::test]
    async fn quick_chat_shortcut() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        let preset = tting_task_manager_platform::QUICK_CHAT_SHORTCUT;
        let v = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(
            v["shortcuts"],
            json!({ "quick_chat": preset, "quick_chat_default": preset })
        );
        for (value, saved) in [
            ("Cmd+Alt+K", Some("Alt+Cmd+K")),
            ("", Some("")),
            ("K", None),
        ] {
            let got = r
                .call(
                    "settings.set",
                    json!({ "path": "shortcuts.quick_chat", "value": value }),
                )
                .await;
            assert_eq!(got.is_ok(), saved.is_some(), "{value}");
            if let Some(s) = saved {
                assert_eq!(c.config().quick_chat_shortcut(), s);
            }
        }
        let v = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(v["shortcuts"]["quick_chat"], "");
    }

    #[tokio::test]
    async fn remote_is_off_until_switched_on() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        assert!(!c.config().remote.enabled);
        let set = |value: Value| json!({ "path": "remote.enabled", "value": value });
        assert!(r.call("settings.set", set(json!("yes"))).await.is_err());
        r.call("settings.set", set(json!(true))).await.unwrap();
        assert!(c.config().remote.enabled);
    }

    #[tokio::test]
    async fn assistant_name_persona_and_calling() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        let v = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(
            v["assistant"],
            json!({ "call": { "enabled": true }, "name": null, "persona": null, "look": null, "voice": { "enabled": true }, "desktop": { "enabled": true } })
        );
        let set = |path: &str, value: Value| json!({ "path": path, "value": value });
        for (path, value, ok) in [
            ("assistant.name", json!("  띵이 "), true),
            ("assistant.name", json!("가".repeat(NAME_CHARS + 1)), false),
            ("assistant.persona", json!("짧게 말한다.\n존댓말."), true),
            ("assistant.look", json!("둥근 로봇"), true),
            ("assistant.hold.show_ms", json!(2000), false),
            ("assistant.voice.enabled", json!(false), true),
            ("assistant.desktop.enabled", json!(false), true),
            ("assistant.desktop.enabled", json!("off"), false),
            ("assistant.call.enabled", json!(false), true),
            ("assistant.call.enabled", json!("off"), false),
        ] {
            let got = r.call("settings.set", set(path, value.clone())).await;
            assert_eq!(got.is_ok(), ok, "{path} {value}");
        }
        let a = c.config().assistant;
        assert_eq!(a.name.as_deref(), Some("띵이"));
        assert_eq!(a.persona.as_deref(), Some("짧게 말한다.\n존댓말."));
        assert_eq!(
            (a.voice.enabled, a.desktop.enabled, a.call.enabled),
            (false, false, false)
        );
    }

    #[tokio::test]
    async fn skill_folders() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        let set = |v: Value| json!({ "path": "skills.dirs", "value": v });
        let dir = |name: &str| {
            let p = std::env::temp_dir().join("srv").join(name);
            p.to_string_lossy().into_owned()
        };
        let (skills, more) = (dir("skills"), dir("more"));
        let padded = format!(" {skills}{} ", std::path::MAIN_SEPARATOR);
        r.call("settings.set", set(json!([padded, skills, more])))
            .await
            .unwrap();
        let v = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(v["skills"]["dirs"], json!([skills, more]));
        for bad in [json!(["skills"]), json!(skills), json!([1])] {
            assert!(r.call("settings.set", set(bad)).await.is_err());
        }
    }

    #[tokio::test]
    async fn issues_to_skip() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        let set = |v: Value| json!({ "path": "knowledge.skip_issues", "value": v });
        r.call(
            "settings.set",
            set(json!([" Atlas ", "atlas", "", "봄 행사"])),
        )
        .await
        .unwrap();
        let v = r.call("settings.get", json!({})).await.unwrap();
        assert_eq!(v["knowledge"]["skip_issues"], json!(["Atlas", "봄 행사"]));
        for bad in [json!("atlas"), json!([1])] {
            assert!(r.call("settings.set", set(bad)).await.is_err());
        }
        r.call("settings.set", set(json!([]))).await.unwrap();
        assert!(c.config().knowledge.skip_issues.is_empty());
    }

    #[tokio::test]
    async fn tting_settings() {
        let (_d, c) = ctx();
        let r = rpc(c.clone());
        for (path, value) in [
            ("tting.api_url", json!("https://api.staging.example/")),
            ("tting.mcp_url", json!("http://127.0.0.1:9100/mcp")),
            ("tting.cloud_runs", json!(false)),
        ] {
            r.call("settings.set", json!({ "path": path, "value": value }))
                .await
                .unwrap();
        }
        let cfg = c.config();
        assert_eq!(cfg.tting.api_url, "https://api.staging.example");
        assert_eq!(cfg.tting.mcp_url, "http://127.0.0.1:9100/mcp");
        assert!(!cfg.tting.cloud_runs);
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
    }
}
