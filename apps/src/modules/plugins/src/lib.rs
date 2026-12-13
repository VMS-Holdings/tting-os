//! 플러그인 (설계서 04 · b02): 서명된 GitHub 레지스트리에서 설치 · 별도 프로세스 stdio JSON-RPC 로 실행 ·
//! 페이지 서빙 · CLI 심(`tting-os plugin-mcp <id>`).

pub mod bundle;
pub mod host;
pub mod keys;
pub mod locale;
pub mod manifest;
pub mod range;
pub mod registry;
pub mod router;
pub mod service;
pub mod shim;
pub mod skills;
pub mod state;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_secrets::SecretString;
use tting_os_server_kit::{NoArgs, Rpc};

pub use service::PluginService;

/// 앱에 들어 있는 내장 플러그인 (04 §0). 레지스트리 · 설치 · 지우기 대상이 아니다.
pub const BUILTIN_ID: &str = "window";
const BUILTIN_MANIFEST: &str = include_str!("../../../plugins/window/plugin.json");

static SERVICE: OnceLock<Arc<PluginService>> = OnceLock::new();

fn service(ctx: &Arc<Ctx>) -> Arc<PluginService> {
    SERVICE
        .get_or_init(|| {
            let keys = keys::REGISTRY_PUBLIC_KEYS
                .iter()
                .map(|k| k.to_string())
                .collect();
            PluginService::new(ctx.clone(), registry::Remote::github(), keys)
        })
        .clone()
}

pub(crate) fn builtin_item(ctx: &Ctx, lang: &str) -> Value {
    let m: Value = serde_json::from_str(BUILTIN_MANIFEST).unwrap_or_default();
    let t = |v: &Value| {
        let s = v.as_str().unwrap_or_default();
        let key = s.strip_prefix("$t:").unwrap_or(s);
        ctx.i18n.t(lang, key, &Default::default())
    };
    json!({
        "id": BUILTIN_ID, "builtin": true, "installed": true, "enabled": true, "active": true,
        "name": t(&m["name"]), "description": t(&m["description"]),
        "category": m["category"], "publisher": m["publisher"],
        "version": tting_os_base::VERSION, "screens": m["screens"],
    })
}

/// 이 vault 를 설정으로 쓰는 플러그인 id 들 (vault 삭제 차단용).
pub async fn vault_in_use(ctx: &Arc<Ctx>, vault: &str) -> Vec<String> {
    service(ctx).vault_users(vault).await
}

/// doctor 항목: 마지막 레지스트리 확인 결과. 서명 · 받기 실패면 `Some(이유)`.
pub fn registry_problem() -> Option<String> {
    SERVICE.get().and_then(|s| s.registry_error())
}

/// 서버 종료 때 플러그인에 `dispose` (07 §4 종료 순서).
pub async fn shutdown(ctx: &Arc<Ctx>) {
    service(ctx).shutdown_all().await;
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}
#[derive(Deserialize)]
struct CatalogArgs {
    #[serde(default)]
    refresh: bool,
}
#[derive(Deserialize)]
struct InstallArgs {
    id: String,
    version: Option<String>,
    consent: Option<String>,
}
#[derive(Deserialize)]
struct UpdateArgs {
    id: String,
    consent: Option<String>,
}
#[derive(Deserialize)]
struct ToggleArgs {
    id: String,
    enabled: bool,
}
#[derive(Deserialize)]
struct AutoArgs {
    id: String,
    on: bool,
}
#[derive(Deserialize)]
struct ConfigureArgs {
    id: String,
    key: String,
    #[serde(default)]
    value: Value,
    revision: Option<String>,
}
#[derive(Deserialize)]
struct SecretArgs {
    id: String,
    key: String,
    value: SecretString,
}
#[derive(Deserialize)]
struct KeyArgs {
    id: String,
    key: String,
}
#[derive(Deserialize)]
struct McpArgs {
    id: String,
    client: String,
}
#[derive(Deserialize)]
struct CallArgs {
    id: String,
    method: String,
    #[serde(default)]
    args: Value,
}
#[derive(Deserialize)]
struct VaultArgs {
    vault: String,
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    rpc_for(service(&ctx))
}

pub fn rpc_for(s: Arc<PluginService>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(
        &s,
        "plugins.list",
        |c, _: NoArgs| async move { c.list().await },
    );
    r.handle(&s, "plugins.catalog", |c, a: CatalogArgs| async move {
        c.catalog(a.refresh).await
    });
    r.handle(&s, "plugins.install", |c, a: InstallArgs| async move {
        c.install(&a.id, a.version.as_deref(), a.consent.as_deref())
            .await
    });
    r.handle(&s, "plugins.update", |c, a: UpdateArgs| async move {
        c.update(&a.id, a.consent.as_deref()).await
    });
    r.handle(&s, "plugins.toggle", |c, a: ToggleArgs| async move {
        c.toggle(&a.id, a.enabled).await
    });
    r.handle(&s, "plugins.auto_update", |c, a: AutoArgs| async move {
        c.set_auto_update(&a.id, a.on)
    });
    r.handle(&s, "plugins.remove", |c, a: IdArgs| async move {
        c.remove(&a.id).await
    });
    r.handle(&s, "plugins.configure", |c, a: ConfigureArgs| async move {
        c.configure(&a.id, &a.key, a.value, a.revision.as_deref())
            .await
    });
    r.handle(&s, "plugins.set_secret", |c, a: SecretArgs| async move {
        c.set_secret(&a.id, &a.key, a.value).await
    });
    r.handle(&s, "plugins.delete_secret", |c, a: KeyArgs| async move {
        c.delete_secret(&a.id, &a.key).await
    });
    r.handle(&s, "plugins.mcp_command", |c, a: McpArgs| async move {
        c.mcp_command(&a.id, &a.client).await
    });
    r.handle(&s, "plugins.call", |c, a: CallArgs| async move {
        let args = if a.args.is_null() { json!({}) } else { a.args };
        c.call(&a.id, &a.method, args).await
    });
    r.handle(&s, "plugins.ui_root", |c, a: IdArgs| async move {
        c.ui_root(&a.id).await
    });
    r.handle(&s, "plugins.frame", |c, a: IdArgs| async move {
        c.frame(&a.id).await
    });
    r.handle(&s, "plugins.vault_users", |c, a: VaultArgs| async move {
        AppResult::Ok(json!({"items": c.vault_users(&a.vault).await}))
    });
    r
}

/// 플러그인 도구는 앱 MCP 에 합치지 않는다. 플러그인마다 독립 stdio MCP 를 낸다 (b02 §7).
pub fn tools(_ctx: Arc<Ctx>, _reg: &mut ToolRegistry) -> AppResult<()> {
    Ok(())
}

/// 기동 시 활성화 + 1분 tick + 자동 업데이트 + 언어 변경 전달.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let s = service(&ctx);
    let boot = s.clone();
    tokio::spawn(async move {
        boot.load_all().await;
        if let Err(e) = boot.registry(false).await {
            tracing::warn!(error = %e, "plugin registry not loaded");
        }
    });
    let on_change = s.clone();
    let mut rx = ctx.events.subscribe();
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(ev) if ev.kind == "changed" => on_change.sync_lang().await,
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    });
    tting_os_runtime::every("plugins.tick", Duration::from_secs(60), move || {
        let s = s.clone();
        async move {
            s.tick_all().await;
            s.auto_update_due().await;
            Ok(())
        }
    });
}

/// `GET|HEAD /plugins/{id}/{*path}` — 플러그인 페이지 (CSP · Range 206).
pub fn router(ctx: Arc<Ctx>) -> axum::Router {
    router::router(service(&ctx))
}
