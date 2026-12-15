//! Coding Agent 설정: 시스템 모델 4분리 · 멀티 계정 전환 · 사용량.
//!
//! 계정 사본은 config.yml 에 두지 않는다 (각 CLI 의 키체인·파일 위치는 [`crate::cli_accounts`]).
//! 사용량은 Primary 만 조회하고 `<data>/agent-usage.json` 에 캐시한다.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{EditOp, MODEL_ROLES};
use tting_os_runtime::Ctx;
use tting_os_server_kit::NoticeLevel;

use crate::cli_accounts::{self, ClaudeWatch, PROVIDERS, PollPlan};
use crate::engine::{EngineHolder, engine};

pub fn overview(ctx: &Arc<Ctx>) -> Value {
    let eng = engine(ctx);
    let providers = cli_accounts::providers_view(&eng.accounts(), eng.usage().cache());
    let m = ctx.config().models;
    json!({
        "providers": providers,
        "system_models": m.system(),
        "chat_models": m.chat,
    })
}

/// 설치된 Coding Agent CLI 와, 그 가운데 로그인된 첫 번째 `(제공자, 계정)`.
pub fn signed_in(ctx: &Arc<Ctx>) -> (Vec<&'static str>, Option<(&'static str, String)>) {
    engine(ctx).accounts().signed_in()
}

/// `agents.today` — 제공자마다 오늘 시작한 대화 · Run 의 쓴 금액 합과 개수.
pub async fn today(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let day = tting_os_base::time::today_kst();
    let rows = crate::store::spend_on(ctx.app_sqlite()?, day).await?;
    Ok(json!({"date": day, "providers": sum_spend(&rows)}))
}

fn sum_spend(rows: &[(Option<String>, String, f64)]) -> Value {
    let mut by: std::collections::BTreeMap<String, (f64, i64, i64)> = Default::default();
    for (model, kind, cost) in rows {
        let engine = tting_os_base::chat_models::engine_of_model(model.as_deref().unwrap_or(""));
        let id = json!(engine).as_str().unwrap_or_default().to_string();
        let e = by.entry(id).or_default();
        e.0 += cost;
        if kind == "run" {
            e.2 += 1;
        } else {
            e.1 += 1;
        }
    }
    by.into_iter()
        .map(|(id, (cost, chats, runs))| {
            (id, json!({"cost_usd": cost, "chats": chats, "runs": runs}))
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// `agents.set_system_model` — config.yml `models.<role>` 만 고친다.
pub fn set_system_model(ctx: &Arc<Ctx>, role: &str, model: &str) -> AppResult<Value> {
    if !MODEL_ROLES.contains(&role) {
        return Err(AppError::invalid(format!("unknown role: {role}")));
    }
    let empty_run = role == "run" && model.is_empty();
    if !empty_run && !tting_os_base::chat_models::is_valid_model_setting(model) {
        return Err(AppError::invalid(format!("invalid model: {model}")));
    }
    tting_os_config::edit_config_file(&ctx.paths, None, &[EditOp::set(&["models", role], model)])?;
    ctx.reload_config()?;
    ctx.events.changed("settings");
    Ok(overview(ctx)["system_models"].clone())
}

fn resume_message(ctx: &Ctx) -> AppResult<String> {
    ctx.skills.get().render(
        "delegated-runs/run-resume-after-account-switch",
        "message",
        &tting_os_skills::Slots::new(),
    )
}

/// 화면이 주는 제공자 id(`agy`)를 안에서 쓰는 이름으로.
fn provider_key(id: &str) -> AppResult<&'static str> {
    let key = if id == "agy" { "antigravity" } else { id };
    PROVIDERS
        .into_iter()
        .find(|p| *p == key)
        .ok_or_else(|| AppError::invalid(format!("unknown provider: {id}")))
}

/// 한 번에 전환 하나.
static SWITCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `agents.switch` — Claude: hold → 표식 → 교체(실패 시 되돌림) → `--resume` + 이어 가기 메시지.
/// Antigravity: 백업 → 주입 → `agy login --status` 검증. Codex: file 모드에서만 auth.json 교체.
pub async fn switch(ctx: &Arc<Ctx>, provider: &str, account: &str) -> AppResult<Value> {
    let provider = provider_key(provider)?;
    let _g = SWITCHING.lock().await;
    let eng = engine(ctx);
    let msg = resume_message(ctx)?;
    let acc = eng.accounts();
    let out = acc
        .switch(provider, account, &EngineHolder(eng.clone()), &msg)
        .await?;
    ctx.events.changed("agents");
    ctx.events.notice(
        NoticeLevel::Info,
        "server.notice.agent_account_switched",
        json!({"provider": provider, "account": account}),
        None,
    );
    refresh_usage_soon(ctx, provider);
    Ok(out)
}

pub async fn add_account(ctx: &Arc<Ctx>, provider: &str, name: &str) -> AppResult<Value> {
    let provider = provider_key(provider)?;
    engine(ctx).accounts().add_account(provider, name).await?;
    ctx.events.changed("agents");
    Ok(overview(ctx))
}

pub async fn remove_account(ctx: &Arc<Ctx>, provider: &str, name: &str) -> AppResult<Value> {
    let provider = provider_key(provider)?;
    engine(ctx)
        .accounts()
        .remove_account(provider, name)
        .await?;
    ctx.events.changed("agents");
    Ok(overview(ctx))
}

/// `agents.refresh_usage` — Primary 계정만 다시 조회. 서버가 읽는 중이면 그것이 끝나기를 기다려 그 결과를 돌려준다.
pub async fn refresh_usage(ctx: &Arc<Ctx>, provider: Option<&str>) -> AppResult<Value> {
    let list: Vec<&str> = match provider {
        Some(p) => vec![provider_key(p)?],
        None => cli_accounts::READABLE.to_vec(),
    };
    let out = engine(ctx).usage().refresh(&list).await;
    if out.values().any(|v| v.get("error").is_none()) {
        ctx.events.changed("agents");
    }
    Ok(json!({"refreshed": out, "providers": overview(ctx)["providers"].clone()}))
}

/// 주 계정이 바뀐 뒤: 새 계정의 사용량을 바로 읽어 둔다.
fn refresh_usage_soon(ctx: &Arc<Ctx>, provider: &'static str) {
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let _ = refresh_usage(&ctx, Some(provider)).await;
    });
}

const RUN_ENDED: [&str; 3] = ["done", "failed", "stopped"];

/// 사용량을 스스로 새로 읽는다: 시작 뒤 · 10분마다 · 대화 턴과 Run 이 끝난 뒤([`PollPlan`]). 실패는 로그만 남긴다.
pub fn spawn_usage(ctx: &Arc<Ctx>, plan: PollPlan) {
    let usage = engine(ctx).usage();
    let (u, c) = (usage.clone(), ctx.clone());
    tokio::spawn(async move { u.run(plan, || c.events.changed("agents")).await });
    let mut rx = ctx.events.subscribe();
    tokio::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            };
            let ended = match ev.kind.as_str() {
                "chat" => ev.data["type"] == "done",
                "run" => RUN_ENDED.contains(&ev.data["state"].as_str().unwrap_or("")),
                _ => false,
            };
            if ended {
                usage.work_finished();
            }
        }
    });
}

/// 앱 밖 전환 감지 (5초마다): 끊고 새 계정으로 이어 간다.
pub async fn watch_external(ctx: &Arc<Ctx>, w: &Mutex<ClaudeWatch>) -> AppResult<()> {
    let eng = engine(ctx);
    let acc = eng.accounts();
    let changed = w.lock().expect("watch lock").poll(&acc);
    let Some((from, to)) = changed else {
        return Ok(());
    };
    if SWITCHING.try_lock().is_err() {
        return Ok(()); // 우리 전환 중
    }
    tracing::info!(?from, ?to, "claude account switched outside the app");
    let held = eng.hold().await;
    if !held.is_empty() {
        let msg = resume_message(ctx)?;
        eng.resume_after_switch(&held, &msg).await;
    }
    ctx.events.changed("agents");
    ctx.events.notice(
        NoticeLevel::Info,
        "server.notice.agent_account_switched_outside",
        json!({}),
        None,
    );
    refresh_usage_soon(ctx, "claude");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spend_is_summed_per_provider_and_runs_are_counted_apart() {
        let rows = vec![
            (Some("claude-opus-5-5".to_string()), "app".to_string(), 1.25),
            (
                Some("claude-sonnet-5-5".to_string()),
                "run".to_string(),
                0.5,
            ),
            (
                Some("agy:gemini-4-neon-high".to_string()),
                "app".to_string(),
                0.1,
            ),
            (None, "terminal".to_string(), 0.0),
        ];
        let v = sum_spend(&rows);
        assert_eq!(
            v["claude"],
            json!({"cost_usd": 1.75, "chats": 2, "runs": 1})
        );
        assert_eq!(v["agy"], json!({"cost_usd": 0.1, "chats": 1, "runs": 0}));
        assert_eq!(sum_spend(&[]), json!({}));
    }
}
