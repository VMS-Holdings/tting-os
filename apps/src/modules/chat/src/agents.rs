//! Coding Agent 설정: 시스템 모델 4분리 · 멀티 계정 전환 · 사용량.
//!
//! 계정 사본은 config.yml 에 두지 않는다 (각 CLI 의 키체인·파일 위치는 [`crate::cli_accounts`]).
//! 사용량은 Primary 만 조회하고 `<data>/agent-usage.json` 에 캐시한다.
//! 모델 목록은 CLI 에서 읽어 [`tting_os_model::catalog`] 에 둔다.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tting_os_base::chat_models::{Engine, engine_model_id};
use tting_os_base::{AppError, AppResult};
use tting_os_config::{EditOp, MODEL_ROLES};
use tting_os_model::catalog::{self, Catalog, EngineModels};
use tting_os_runtime::Ctx;
use tting_os_server_kit::NoticeLevel;

use crate::cli_accounts::{self, ClaudeWatch, PROVIDERS, PollPlan};
use crate::engine::{EngineHolder, engine};

pub fn overview(ctx: &Arc<Ctx>) -> Value {
    let eng = engine(ctx);
    let mut providers = cli_accounts::providers_view(&eng.accounts(), eng.usage().cache());
    let list = catalog::current();
    for (id, e) in LISTED {
        if let Some(p) = providers.iter_mut().find(|p| p["id"] == id)
            && let Some(m) = list.engine(e)
        {
            p["models"] = json!(m.models);
            p["models_at"] = json!(m.read_at);
        }
    }
    let m = ctx.config().models;
    json!({
        "providers": providers,
        "system_models": catalog::system(&m),
        "chat_models": catalog::choices(&m),
    })
}

/// 모델 목록을 주는 CLI (화면이 쓰는 제공자 id).
const LISTED: [(&str, Engine); 2] = [("claude", Engine::Claude), ("agy", Engine::Agy)];
const MODELS_TIMEOUT: Duration = Duration::from_secs(40);
/// 모델을 부르지 않고 초기화 응답만 받는다.
const CLAUDE_INIT: &str = "{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"initialize\"}}\n";

async fn read_models(acc: &cli_accounts::Accounts, e: Engine) -> AppResult<EngineModels> {
    let (bin, args, stdin): (_, &[&str], _) = match e {
        Engine::Claude => (
            "claude",
            &[
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--strict-mcp-config",
                "--tools",
                "",
                "--settings",
                r#"{"disableAllHooks":true}"#,
            ],
            Some(CLAUDE_INIT),
        ),
        Engine::Agy => ("agy", &["models"], None),
    };
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let out = acc.runner.run(bin, &args, stdin, MODELS_TIMEOUT).await?;
    match e {
        Engine::Claude => catalog::parse_claude(&out.stdout),
        Engine::Agy => catalog::parse_agy(&out.stdout),
    }
    .map_err(|e| {
        let why = tting_os_scrub::scrubbed_line(&out.stderr, 200);
        AppError::unavailable(format!("{bin}: {e} {why}"))
    })
}

/// 설치된 CLI 마다 목록을 새로 읽는다. 읽지 못한 쪽은 전에 읽은 것을 그대로 두고, 지운 CLI 는 목록에서 뺀다.
pub async fn read_catalog(
    acc: &cli_accounts::Accounts,
    before: &Catalog,
    only: Option<&str>,
) -> (Catalog, serde_json::Map<String, Value>) {
    let (mut next, mut errors) = (before.clone(), serde_json::Map::new());
    for (id, e) in LISTED {
        if only.is_some_and(|o| o != id) {
            continue;
        }
        let slot = match e {
            Engine::Claude => &mut next.claude,
            Engine::Agy => &mut next.agy,
        };
        if !acc.installed(if id == "agy" { "antigravity" } else { id }) {
            *slot = None;
            continue;
        }
        match read_models(acc, e).await {
            Ok(m) => *slot = Some(m),
            Err(e) => {
                tracing::warn!(provider = id, error = %e, "model list not read");
                errors.insert(id.into(), json!(e.to_string()));
            }
        }
    }
    (next, errors)
}

/// `agents.refresh_models` — 목록을 새로 읽고, 설정에 고른 모델이 사라졌으면 무엇으로 대신하는지 알린다.
pub async fn refresh_models(ctx: &Arc<Ctx>, only: Option<&str>) -> AppResult<Value> {
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _g = TURN.lock().await;
    let before = catalog::current();
    let (next, errors) = read_catalog(&engine(ctx).accounts(), &before, only).await;
    catalog::save(&next)?;
    for (saved, used) in replaced(&ctx.config(), &before, &next) {
        ctx.events.notice(
            NoticeLevel::Info,
            "server.notice.agent_model_replaced",
            json!({"model": engine_model_id(&saved), "used": engine_model_id(&used)}),
            None,
        );
    }
    ctx.events.changed("agents");
    Ok(json!({"errors": errors, "overview": overview(ctx)}))
}

/// 설정에 고른 모델 가운데 이번에 사라진 것과 대신 쓸 것.
fn replaced(
    cfg: &tting_os_config::Config,
    before: &Catalog,
    next: &Catalog,
) -> std::collections::BTreeMap<String, String> {
    let s = cfg.models.system();
    let areas = tting_os_config::WorkArea::ALL.map(|a| cfg.area_model(a));
    let roles = cfg.roles.values().map(|r| r.model.trim().to_string());
    [s.judge, s.batch]
        .into_iter()
        .chain(areas)
        .chain(roles)
        .filter(|m| !m.is_empty())
        .map(|m| (m.clone(), next.resolve(&m)))
        .filter(|(saved, used)| saved != used && before.resolve(saved) != *used)
        .collect()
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
    refresh_soon(ctx, provider);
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

/// 주 계정이 바뀐 뒤: 새 계정의 사용량과 모델 목록(요금제마다 다르다)을 바로 읽어 둔다.
fn refresh_soon(ctx: &Arc<Ctx>, provider: &'static str) {
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let _ = refresh_usage(&ctx, Some(provider)).await;
        let _ = refresh_models(&ctx, Some(cli_accounts::view_id(provider))).await;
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
    refresh_soon(ctx, "claude");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_model_that_went_away_is_told_once() {
        let cfg: tting_os_config::Config = serde_yaml::from_str(
            "models: {conversation: claude-opus-5-5, judge: claude-opus-5-5, batch: 'agy:gemini-4-neon-low'}\nroles: {dev: {model: claude-opus-5}}",
        )
        .unwrap();
        let list = |claude: &str, agy: &str| Catalog {
            claude: catalog::parse_claude(&format!(
                r#"{{"response":{{"response":{{"models":[{{"value":"{claude}"}}]}}}}}}"#
            ))
            .ok(),
            agy: catalog::parse_agy(&format!("{agy}\tx")).ok(),
        };
        let (old, new) = (
            list("claude-opus-5-5", "gemini-4-neon-low"),
            list("claude-opus-6", "gemini-5-neon-low"),
        );
        let told = replaced(&cfg, &old, &new);
        let told: Vec<_> = told.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        assert_eq!(
            told,
            [
                ("agy:gemini-4-neon-low", "agy:gemini-5-neon-low"),
                ("claude-opus-5", "claude-opus-6"),
                ("claude-opus-5-5", "claude-opus-6")
            ]
        );
        assert!(replaced(&cfg, &new, &new).is_empty());
    }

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
