//! Coding Agent 설정: 시스템 모델 4분리 · 멀티 계정 전환 · 사용량.
//!
//! 계정 사본은 config.yml 에 두지 않는다 (각 CLI 의 키체인·파일 위치는 [`crate::accounts`]).
//! 사용량은 Primary 만 조회하고 `<apps_home>/data/agent-usage.json` 에 캐시한다.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::EditOp;
use tting_os_runtime::Ctx;

use crate::accounts::{self, ClaudeWatch, PROVIDERS, UsageCache};
use crate::engine::{EngineHolder, engine};

const ROLES: [&str; 4] = ["conversation", "run", "judge", "batch"];

fn usage_cache(ctx: &Ctx) -> UsageCache {
    UsageCache {
        path: ctx.paths.apps_home.join("data").join("agent-usage.json"),
    }
}

pub fn overview(ctx: &Arc<Ctx>) -> Value {
    let acc = engine(ctx).accounts();
    let providers = accounts::providers_view(&acc, &usage_cache(ctx));
    let m = ctx.config().models;
    json!({
        "providers": providers,
        "system_models": {"conversation": m.conversation, "run": m.run_model(), "judge": m.judge, "batch": m.batch},
        "chat_models": m.chat,
    })
}

/// `agents.set_system_model` — config.yml `models.<role>` 만 고친다.
pub fn set_system_model(ctx: &Arc<Ctx>, role: &str, model: &str) -> AppResult<Value> {
    if !ROLES.contains(&role) {
        return Err(AppError::invalid(format!("unknown role: {role}")));
    }
    let empty_run = role == "run" && model.is_empty();
    if !empty_run && !tting_os_base::chat_models::is_valid_model_setting(model) {
        return Err(AppError::invalid(format!("invalid model: {model}")));
    }
    tting_os_config::edit_config_file(&ctx.paths, None, &[EditOp::set(&["models", role], model)])?;
    ctx.reload_config()?;
    ctx.events.emit("changed", json!({"scope": "settings"}));
    Ok(overview(ctx)["system_models"].clone())
}

fn resume_message(ctx: &Ctx) -> AppResult<String> {
    ctx.skills.get().render(
        "delegated-runs/run-resume-after-account-switch",
        "message",
        &tting_os_skills::Slots::new(),
    )
}

fn check_provider(p: &str) -> AppResult<()> {
    if PROVIDERS.contains(&p) {
        Ok(())
    } else {
        Err(AppError::invalid(format!("unknown provider: {p}")))
    }
}

/// 한 번에 전환 하나.
static SWITCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `agents.switch` — Claude: hold → 표식 → 교체(실패 시 되돌림) → `--resume` + 이어 가기 메시지.
/// Antigravity: 백업 → 주입 → `agy login --status` 검증. Codex: file 모드에서만 auth.json 교체.
pub async fn switch(ctx: &Arc<Ctx>, provider: &str, account: &str) -> AppResult<Value> {
    check_provider(provider)?;
    let _g = SWITCHING.lock().await;
    let eng = engine(ctx);
    let msg = resume_message(ctx)?;
    let acc = eng.accounts();
    let out = acc
        .switch(provider, account, &EngineHolder(eng.clone()), &msg)
        .await?;
    ctx.events.emit("changed", json!({"scope": "agents"}));
    ctx.events.emit(
        "notice",
        json!({"text": format!("{provider} 계정을 {account} 로 바꿨습니다"), "level": "info"}),
    );
    Ok(out)
}

pub async fn add_account(ctx: &Arc<Ctx>, provider: &str, name: &str) -> AppResult<Value> {
    check_provider(provider)?;
    engine(ctx).accounts().add_account(provider, name).await?;
    ctx.events.emit("changed", json!({"scope": "agents"}));
    Ok(overview(ctx))
}

pub async fn remove_account(ctx: &Arc<Ctx>, provider: &str, name: &str) -> AppResult<Value> {
    check_provider(provider)?;
    engine(ctx)
        .accounts()
        .remove_account(provider, name)
        .await?;
    ctx.events.emit("changed", json!({"scope": "agents"}));
    Ok(overview(ctx))
}

/// Primary 계정만 다시 조회 (비활성 계정은 캐시 그대로).
pub async fn refresh_usage(ctx: &Arc<Ctx>, provider: Option<&str>) -> AppResult<Value> {
    if let Some(p) = provider {
        check_provider(p)?;
    }
    let list: Vec<&str> = match provider {
        Some(p) => vec![p],
        None => vec!["claude", "antigravity", "codex"],
    };
    let acc = engine(ctx).accounts();
    let out = accounts::refresh_usage(&acc, &usage_cache(ctx), &list).await;
    ctx.events.emit("changed", json!({"scope": "agents"}));
    Ok(json!({"refreshed": out, "providers": overview(ctx)["providers"].clone()}))
}

/// 앱 밖 전환 감지 (5초마다): 끊고 새 계정으로 이어 간다.
pub async fn watch_external(ctx: &Arc<Ctx>, w: &Mutex<ClaudeWatch>) -> AppResult<()> {
    let eng = engine(ctx);
    let acc = eng.accounts();
    let changed = w.lock().expect("watch").poll(&acc);
    let Some((from, to)) = changed else {
        return Ok(());
    };
    if SWITCHING.try_lock().is_err() {
        return Ok(()); // 우리 전환 중
    }
    tracing::info!(?from, ?to, "앱 밖 Claude 계정 전환 감지");
    let held = eng.hold().await;
    if !held.is_empty() {
        let msg = resume_message(ctx)?;
        eng.resume_after_switch(&held, &msg).await;
    }
    ctx.events.emit("changed", json!({"scope": "agents"}));
    ctx.events.emit(
        "notice",
        json!({"text": "Claude 계정이 앱 밖에서 바뀌었습니다", "level": "info"}),
    );
    Ok(())
}
