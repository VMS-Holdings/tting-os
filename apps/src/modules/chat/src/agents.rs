//! Coding Agent 설정: 시스템 모델 4분리 · 멀티 계정 전환 · 사용량.
//!
//! 로그인 보관과 전환은 [`crate::cli_accounts`].
//! 사용량은 지금 쓰는 계정만 조회하고 `<data>/agent-usage.json` 에 캐시한다.
//! 모델 목록은 CLI 에서 읽어 [`tting_task_manager_model::catalog`] 에 둔다.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tting_task_manager_base::chat_models::{Engine, engine_model_id, split_effort, with_effort};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_config::{EditOp, MODEL_ROLES, WorkArea};
use tting_task_manager_model::catalog::{self, Catalog, EngineModels};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;

use crate::cli_accounts::{self, ClaudeWatch, CliState, News, PROVIDERS, PollPlan};
use crate::design::{self, AreaArgs, area_default};
use crate::engine::{EngineHolder, engine};

pub fn overview(ctx: &Arc<Ctx>) -> Value {
    let eng = engine(ctx);
    let mut providers = cli_accounts::providers_view(&eng.accounts(), eng.usage().cache());
    let cli = eng.updates().views();
    for (p, key) in providers.iter_mut().zip(PROVIDERS) {
        p["cli"] = cli(key);
    }
    let list = catalog::current();
    for (id, e) in LISTED {
        if let Some(p) = providers.iter_mut().find(|p| p["id"] == id)
            && let Some(m) = list.engine(e)
        {
            p["models"] = json!(m.models);
            p["models_at"] = json!(m.read_at);
        }
    }
    let cfg = ctx.config();
    let areas: serde_json::Map<String, Value> = WorkArea::ALL
        .into_iter()
        .map(|a| {
            let (model, effort) = area_default(&cfg, a);
            (a.as_str().into(), json!({"model": model, "effort": effort}))
        })
        .collect();
    json!({
        "providers": providers,
        "system_models": catalog::system(&cfg.models),
        "chat_models": catalog::choices(&cfg.models),
        "model_efforts": list.efforts(),
        "areas": areas,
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
        let why = tting_task_manager_scrub::scrubbed_line(&out.stderr, 200);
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
    let acc = engine(ctx).accounts();
    let (mut next, errors) = read_catalog(&acc, &before, only).await;
    next.off = off(&acc.clis().await, &before.off);
    catalog::save(&next)?;
    if let Some((gone, used)) = stand_in(&before, &next) {
        ctx.events.notice(
            NoticeLevel::Info,
            "server.notice.agent_cli_replaced",
            json!({"cli": cli_name(gone), "used": cli_name(used)}),
            None,
        );
    }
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

/// 쓸 수 없던 CLI 를 다른 CLI 로 대신하게 됐으면 `(못 쓰는 CLI, 대신 쓰는 CLI)`. 처음부터 없던 CLI 는 말하지 않는다.
fn stand_in(before: &Catalog, next: &Catalog) -> Option<(Engine, Engine)> {
    let e = *next.off.iter().find(|e| !before.off.contains(e))?;
    let ready = !next.off.contains(&e.other()) && next.engine(e.other()).is_some();
    (before.engine(e).is_some() && ready).then_some((e, e.other()))
}

/// `agents.clis` — Claude Code 와 Antigravity 를 쓸 수 있는지. 쓸 수 없던 것을 쓰게 됐으면 그 모델 목록을 읽은 뒤 답한다.
pub async fn clis(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let states = engine(ctx).accounts().clis().await;
    let before = catalog::current();
    if off(&states, &before.off) != before.off {
        let c = ctx.clone();
        let update = async move {
            if let Err(e) = refresh_models(&c, None).await {
                tracing::warn!(error = %e, "model list not updated");
            }
        };
        if states
            .iter()
            .any(|s| s.signed_in && before.off.contains(&s.id))
        {
            update.await;
        } else {
            tokio::spawn(update);
        }
    }
    Ok(json!({"items": states}))
}

/// 쓸 수 없는 CLI. 로그인했는지 모르는 것은 앞의 판단을 그대로 둔다.
fn off(states: &[CliState], before: &[Engine]) -> Vec<Engine> {
    let off = states
        .iter()
        .filter(|s| !s.signed_in && (!s.unsure || before.contains(&s.id)));
    off.map(|s| s.id).collect()
}

/// 설정에 고른 모델 가운데 이번에 사라진 것과 같은 CLI 에서 대신 쓸 것.
fn replaced(
    cfg: &tting_task_manager_config::Config,
    before: &Catalog,
    next: &Catalog,
) -> std::collections::BTreeMap<String, String> {
    let s = cfg.models.system();
    let areas = WorkArea::ALL.map(|a| cfg.area_model(a));
    let roles = cfg.roles.values().map(|r| r.model.trim().to_string());
    [s.judge, s.batch]
        .into_iter()
        .chain(areas)
        .chain(roles)
        .filter(|m| !m.is_empty())
        .map(|m| split_effort(&m).0.to_string())
        .map(|m| (m.clone(), next.same_engine(&m)))
        .filter(|(saved, used)| saved != used && before.same_engine(saved) != *used)
        .collect()
}

/// `agents.today` — 제공자마다 오늘 시작한 대화 · Run 의 쓴 금액 합과 개수.
pub async fn today(ctx: &Arc<Ctx>) -> AppResult<Value> {
    let day = tting_task_manager_base::time::today_kst();
    let rows = crate::store::spend_on(ctx.app_sqlite()?, day).await?;
    Ok(json!({"date": day, "providers": sum_spend(&rows)}))
}

fn sum_spend(rows: &[(Option<String>, String, f64)]) -> Value {
    let mut by: std::collections::BTreeMap<String, (f64, i64, i64)> = Default::default();
    for (model, kind, cost) in rows {
        let engine =
            tting_task_manager_base::chat_models::engine_of_model(model.as_deref().unwrap_or(""));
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

/// `agents.set_system_model` — 대화 · Run 은 그 영역의 기본값이고, 판정 · 일괄은 `models.<role>` 에 노력까지 적는다.
/// `effort` 를 주지 않으면 `model` 에 붙은 노력을 쓰고, 그것도 없으면 노력은 그대로 둔다.
pub fn set_system_model(
    ctx: &Arc<Ctx>,
    role: &str,
    model: &str,
    effort: Option<&str>,
) -> AppResult<Value> {
    if !MODEL_ROLES.contains(&role) {
        return Err(AppError::invalid(format!("unknown role: {role}")));
    }
    let (id, own) = split_effort(model);
    let effort = effort.or(own);
    let area = match role {
        "conversation" => Some(WorkArea::Chat),
        "run" => Some(WorkArea::Run),
        _ => None,
    };
    if let Some(area) = area {
        design::set_area(
            ctx,
            AreaArgs {
                area: area.as_str().into(),
                model: Some(id.into()),
                effort: effort.map(String::from),
                ask: None,
                deny: None,
            },
        )?;
        return Ok(overview(ctx)["system_models"].clone());
    }
    design::check_model(id, false)?;
    design::check_effort(effort.unwrap_or_default())?;
    let model = with_effort(id, effort);
    tting_task_manager_config::edit_config_file(
        &ctx.paths,
        None,
        &[EditOp::set(&["models", role], model.as_str())],
    )?;
    ctx.reload_config()?;
    ctx.events.changed("settings");
    Ok(overview(ctx)["system_models"].clone())
}

fn resume_message(ctx: &Ctx) -> AppResult<String> {
    ctx.skills.get().render(
        "delegated-runs/run-resume-after-account-switch",
        "message",
        &tting_task_manager_skills::Slots::new(),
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

/// 알림에 적는 이름.
fn label(provider: &str) -> &str {
    match provider {
        "claude" => "Claude Code",
        "antigravity" => "Antigravity",
        "codex" => "Codex",
        "grok" => "Grok",
        other => other,
    }
}

fn cli_name(e: Engine) -> &'static str {
    match e {
        Engine::Claude => "Claude Code",
        Engine::Agy => "Antigravity",
    }
}

/// 한 번에 전환 하나.
static SWITCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `agents.switch` — 지금 로그인을 보관하고 고른 계정으로 바꾼다. Claude 는 실행 중 세션을 끊고 새 계정으로 이어 간다.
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
        json!({"provider": label(provider), "account": out["name"]}),
        None,
    );
    refresh_soon(ctx, provider);
    Ok(out)
}

/// `agents.login` — 브라우저 로그인을 띄우고 바로 돌아온다. 끝나면 알림과 `changed { scope: 'agents' }`.
pub fn login(ctx: &Arc<Ctx>, provider: &str) -> AppResult<Value> {
    let provider = provider_key(provider)?;
    engine(ctx).accounts().begin_login(provider)?;
    ctx.events.changed("agents");
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let (level, key, vars) = match finish_login(&ctx, provider).await {
            Ok(None) => return ctx.events.changed("agents"),
            Ok(Some(name)) => (
                NoticeLevel::Info,
                "server.notice.agent_account_added",
                json!({"provider": label(provider), "account": name}),
            ),
            Err(e) => {
                let reason = e.key().map_or_else(
                    || e.text().to_string(),
                    |k| {
                        ctx.i18n
                            .t(&ctx.lang(), k, &e.vars().clone().into_iter().collect())
                    },
                );
                let vars = json!({"provider": label(provider), "reason": reason});
                (
                    NoticeLevel::Error,
                    "server.notice.agent_account_login_failed",
                    vars,
                )
            }
        };
        ctx.events.changed("agents");
        ctx.events.notice(level, key, vars, None);
    });
    Ok(json!({"ok": true}))
}

async fn finish_login(ctx: &Arc<Ctx>, provider: &'static str) -> AppResult<Option<String>> {
    let acc = engine(ctx).accounts();
    let Some(kept) = acc.sign_in(provider).await? else {
        return Ok(None);
    };
    let _g = SWITCHING.lock().await;
    let first = acc.current(provider).is_none();
    acc.finish_login(provider, &kept).await?;
    if first {
        refresh_soon(ctx, provider);
    }
    Ok(Some(kept.who.name()))
}

pub fn cancel_login(ctx: &Arc<Ctx>, provider: &str) -> AppResult<Value> {
    engine(ctx).accounts().cancel_login(provider_key(provider)?);
    Ok(json!({"ok": true}))
}

pub async fn remove_account(ctx: &Arc<Ctx>, provider: &str, id: &str) -> AppResult<Value> {
    let provider = provider_key(provider)?;
    engine(ctx).accounts().remove_account(provider, id).await?;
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

fn update_subject(provider: &str) -> String {
    format!("cli_update:{}", cli_accounts::view_id(provider))
}

/// `agents.check_cli_updates` — 깔린 CLI 의 버전과 최신 버전을 다시 읽고, 처음 본 새 버전을 알림으로 남긴다. 켠 뒤와 6시간마다도 돈다.
pub async fn check_cli_updates(ctx: &Arc<Ctx>, only: Option<&str>) -> AppResult<Value> {
    let only = only.map(provider_key).transpose()?;
    for n in engine(ctx).updates().check(only).await? {
        match n {
            News::Current(p) => ctx.events.resolved(&update_subject(p)),
            News::Out {
                provider, latest, ..
            } => {
                let subject = update_subject(provider);
                ctx.events.resolved(&subject);
                ctx.events.notice_about(
                    &subject,
                    NoticeLevel::Info,
                    "server.notice.agent_cli_update",
                    json!({"cli": label(provider), "version": latest}),
                    Some(json!({"screen": "settings", "tab": "models"})),
                );
            }
        }
    }
    ctx.events.changed("agents");
    Ok(json!({"providers": overview(ctx)["providers"].clone()}))
}

/// `agents.update_cli` — CLI 의 업데이트 명령을 뒤에서 돌리고 바로 돌아온다. 끝나면 알림과 `changed { scope: 'agents' }`.
/// 하던 대화와 Run 은 끊지 않고, 그동안 CLI 가 끝나 버린 것은 업데이트 뒤에 이어 간다.
pub fn update_cli(ctx: &Arc<Ctx>, provider: &str) -> AppResult<Value> {
    let provider = provider_key(provider)?;
    let eng = engine(ctx);
    if !eng.accounts().installed(provider) {
        return Err(AppError::invalid(format!("{provider} is not installed")));
    }
    if eng.updates().begin(provider) {
        ctx.events.changed("agents");
        let ctx = ctx.clone();
        tokio::spawn(async move { run_update(&ctx, provider).await });
    }
    Ok(json!({"ok": true}))
}

async fn run_update(ctx: &Arc<Ctx>, provider: &'static str) {
    let eng = engine(ctx);
    let worker = cli_accounts::WORKERS
        .into_iter()
        .find(|(_, p)| *p == provider);
    let worker = worker.map(|(e, _)| e);
    if let Some(e) = worker {
        eng.begin_update(e);
    }
    let out = eng.updates().update(provider).await;
    let resumed = match worker {
        Some(e) => eng.end_update(e).await,
        None => 0,
    };
    let id = cli_accounts::view_id(provider);
    if let Err(e) = check_cli_updates(ctx, Some(id)).await {
        tracing::warn!(provider, error = %e, "cli versions not read after the update");
        ctx.events.changed("agents");
    }
    let now = eng.updates().view(provider);
    let cli = label(provider);
    let (level, key, vars) = match out {
        Ok(u) if u.changed() => (
            NoticeLevel::Ok,
            "server.notice.agent_cli_updated",
            json!({"cli": cli, "version": u.to}),
        ),
        Ok(_) if now["behind"] == false => (
            NoticeLevel::Info,
            "server.notice.agent_cli_current",
            json!({"cli": cli, "version": now["version"]}),
        ),
        Ok(u) => match u.idle {
            Some(command) => (
                NoticeLevel::Warn,
                "server.notice.agent_cli_unchanged",
                json!({"cli": cli, "version": u.to, "command": command}),
            ),
            None => (
                NoticeLevel::Error,
                "server.notice.agent_cli_update_failed",
                json!({"cli": cli, "reason": u.said}),
            ),
        },
        Err(e) => (
            NoticeLevel::Error,
            "server.notice.agent_cli_update_failed",
            json!({"cli": cli, "reason": e.text()}),
        ),
    };
    tracing::info!(provider, key, resumed, "cli update finished");
    ctx.events.notice(level, key, vars, None);
    if resumed > 0 {
        ctx.events.notice(
            NoticeLevel::Info,
            "server.notice.agent_cli_update_resumed",
            json!({"cli": cli}),
            None,
        );
    }
    if worker.is_some() && key == "server.notice.agent_cli_updated" {
        let _ = refresh_models(ctx, Some(id)).await;
    }
}

const RUN_ENDED: [&str; 3] = ["done", "failed", "stopped"];

/// 사용량을 스스로 새로 읽는다: 시작 뒤 · 10분마다 · 대화 턴과 Run 이 끝난 뒤([`PollPlan`]). 실패는 로그만 남긴다.
pub fn spawn_usage(ctx: &Arc<Ctx>, plan: PollPlan) {
    let usage = engine(ctx).usage();
    let (u, c) = (usage.clone(), ctx.clone());
    tokio::spawn(async move {
        let acc = engine(&c).accounts();
        if let Err(e) = acc.load().await {
            tracing::warn!(error = %e, "saved logins not loaded");
        }
        let _ = acc.refresh_who("antigravity").await;
        c.events.changed("agents");
        u.run(plan, || c.events.changed("agents")).await
    });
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
        let cfg: tting_task_manager_config::Config = serde_yaml::from_str(
            "models: {conversation: claude-opus-5-5, judge: claude-opus-5-5, batch: 'agy:gemini-4-neon-low'}\nroles: {dev: {model: claude-opus-5}}",
        )
        .unwrap();
        let list = |claude: &str, agy: &str| Catalog {
            claude: catalog::parse_claude(&format!(
                r#"{{"response":{{"response":{{"models":[{{"value":"{claude}"}}]}}}}}}"#
            ))
            .ok(),
            agy: catalog::parse_agy(&format!("{agy}\tx")).ok(),
            off: vec![],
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

        let signed_out = Catalog {
            off: vec![Engine::Claude],
            ..new.clone()
        };
        assert_eq!(
            stand_in(&new, &signed_out),
            Some((Engine::Claude, Engine::Agy))
        );
        assert_eq!(stand_in(&signed_out, &signed_out), None, "한 번만 말한다");
        assert_eq!(stand_in(&signed_out, &new), None);
        assert_eq!(
            stand_in(&Catalog::default(), &signed_out),
            None,
            "처음 켰다"
        );
        let neither = Catalog {
            off: vec![Engine::Claude, Engine::Agy],
            ..new.clone()
        };
        assert_eq!(stand_in(&new, &neither), None);
    }

    #[test]
    fn a_cli_that_did_not_answer_keeps_what_was_known() {
        let cli = |signed_in, unsure| CliState {
            id: Engine::Agy,
            installed: true,
            desktop: false,
            signed_in,
            unsure,
            account: None,
            can_login: true,
            waiting: false,
        };
        assert_eq!(off(&[cli(false, false)], &[]), [Engine::Agy]);
        assert_eq!(off(&[cli(false, true)], &[]), []);
        assert_eq!(off(&[cli(false, true)], &[Engine::Agy]), [Engine::Agy]);
        assert_eq!(off(&[cli(true, false)], &[Engine::Agy]), []);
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
