//! 대화 엔진(claude -p stream-json · agy acp)·LoopGuard·chat_* 저장·주제·맡긴 일·만든 파일·멀티 계정.

mod acp;
mod agents;
mod approvals;
mod authorize;
mod claude;
mod cli_accounts;
mod command_files;
mod delegate;
mod design;
mod engine;
mod error_help;
mod events;
pub mod files;
mod loop_guard;
pub mod made_files;
pub mod store;
mod tokens;
mod topics;
mod trace;
pub mod transfer;
mod written_files;

use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use tting_task_manager_base::chat_models::{Engine, can_switch_model};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_mcp::ToolRegistry;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc};

pub use agents::{clis, set_system_model};
pub use approvals::CALL_READS;
pub use authorize::{AuthOutcome, Authorizer};
pub use cli_accounts::{
    Accounts, CliState, CliUpdates, Home, News, Out, PollPlan, Runner, UsageCache, UsagePoller, Web,
};
pub use engine::{ChatEngine, ExtrasHook, SessionExtras, cli_bin, engine, engine_with};
pub use store::{NewSession, Session};

/// 통합 시험이 가짜 키체인 · 임시 홈으로 바로 부르는 것.
#[cfg(feature = "testing")]
pub mod testing {
    pub use crate::agents::{read_catalog, spawn_usage};
    pub use crate::cli_accounts::{ClaudeWatch, Holder, providers_view};
}

/// 세션 + 실행 상태 (화면용).
pub fn session_json(ctx: &Arc<Ctx>, s: &Session) -> Value {
    let e = engine(ctx);
    let mut v = s.to_json();
    let r = e.get(&s.id);
    v["running"] = json!(r.is_some());
    v["busy"] = json!(r.is_some_and(|r| r.busy()));
    v["approvals"] = json!(e.approvals(&s.id));
    v
}

#[derive(Deserialize)]
struct RoomsArgs {
    date: Option<NaiveDate>,
    task: Option<String>,
    kind: Option<String>,
    limit: Option<i64>,
    workspace: Option<String>,
}
#[derive(Deserialize)]
struct SessionArgs {
    session: String,
}
#[derive(Deserialize)]
struct CreateArgs {
    task: Option<String>,
    model: Option<String>,
    title: Option<String>,
    workspace: Option<String>,
    topic: Option<String>,
}
#[derive(Deserialize)]
struct TopicsArgs {
    workspace: Option<String>,
}
#[derive(Deserialize)]
struct SaveTopicArgs {
    id: Option<String>,
    title: String,
    workspace: Option<String>,
}
#[derive(Deserialize)]
struct TopicArgs {
    id: String,
}
#[derive(Deserialize)]
struct SetTopicArgs {
    session: String,
    /// 비우면 주제에서 뺀다
    topic: Option<String>,
}
#[derive(Deserialize)]
struct LayoutArgs {
    id: String,
    layout: Option<Value>,
}
#[derive(Deserialize)]
struct MessagesArgs {
    session: String,
    before_seq: Option<i64>,
    limit: Option<i64>,
}
#[derive(Deserialize)]
struct SendArgs {
    session: String,
    #[serde(default)]
    text: String,
    /// 함께 보내는 첨부 (`files.put` 이 돌려준 id)
    #[serde(default)]
    files: Vec<String>,
}
#[derive(Deserialize)]
struct ApproveArgs {
    session: String,
    request_id: String,
    allow: bool,
}
#[derive(Deserialize)]
struct ModelArgs {
    session: String,
    model: String,
}
#[derive(Deserialize)]
struct DoneArgs {
    session: String,
    done: bool,
}
#[derive(Deserialize)]
struct TraceArgs {
    session: String,
    tool_id: String,
}
#[derive(Deserialize)]
struct RoleArgs {
    role: String,
    model: String,
    effort: Option<String>,
}
#[derive(Deserialize)]
struct SwitchArgs {
    provider: String,
    account: String,
}
#[derive(Deserialize)]
struct ProviderArgs {
    provider: String,
}
#[derive(Deserialize)]
struct UsageArgs {
    provider: Option<String>,
}

/// 대화 만들기 (`chat.create`). 할 일이 있으면 그 할 일의 Task Chat 을 돌려준다 (1:1).
pub async fn create_room(
    ctx: &Arc<Ctx>,
    task: Option<&str>,
    model: Option<&str>,
    title: Option<&str>,
    workspace: Option<&str>,
) -> AppResult<Session> {
    let pool = ctx.app_sqlite()?;
    let task_id = task
        .map(tting_task_manager_base::refs::parse_ref)
        .transpose()?;
    if let Some(t) = &task_id
        && let Some(s) = store::task_chat(pool, t).await?
    {
        return Ok(s);
    }
    let area = tting_task_manager_config::WorkArea::of_session("app", task_id.is_some());
    let model = model
        .filter(|m| !m.is_empty())
        .map(String::from)
        .unwrap_or_else(|| ctx.config().area_model(area));
    let model = tting_task_manager_model::catalog::resolve(&model);
    if !tting_task_manager_base::chat_models::is_valid_model_setting(&model) {
        return Err(AppError::invalid(format!("invalid model: {model}")));
    }
    let new = NewSession {
        kind: "app".into(),
        task_id,
        title: title.map(String::from),
        cwd: Some(ctx.paths.workspaces_root().to_string_lossy().to_string()),
        workspace: workspace.filter(|w| !w.trim().is_empty()).map(String::from),
        model: Some(model),
        ..Default::default()
    };
    let s = pool
        .write(move |tx| {
            if store::task_deleted_in(tx, new.task_id.as_deref())? {
                return Err(AppError::conflict("the task was deleted"));
            }
            store::insert(tx, &new)
        })
        .await?;
    ctx.events.changed("chat");
    Ok(s)
}

/// 모델 바꾸기 (엔진 잠금). 실행 중이면 끊어 다음 발화가 새 모델로 이어 가게 한다.
pub async fn set_model(ctx: &Arc<Ctx>, session: &str, model: &str) -> AppResult<Session> {
    let pool = ctx.app_sqlite()?;
    let s = store::get(pool, session).await?;
    let from = s
        .model
        .clone()
        .unwrap_or_else(|| ctx.config().models.conversation);
    if !can_switch_model(s.turns, &from, model) {
        return Err(AppError::conflict(
            "a started conversation can only switch to a model of the same engine",
        ));
    }
    let e = engine(ctx);
    if e.is_busy(session) {
        return Err(AppError::conflict(
            "cannot change the model while responding",
        ));
    }
    e.stop(session);
    store::set_model(pool, session, model).await?;
    store::get(pool, session).await
}

pub async fn trace_of(ctx: &Arc<Ctx>, session: &str, tool_id: &str) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let s = store::get(pool, session).await?;
    if s.engine() == Engine::Claude
        && let Ok(v) = trace::trace(&trace::projects_dir(), &s.claude_session_id, tool_id)
    {
        return Ok(v);
    }
    // agy 는 JSONL 이 없다 → 저장해 둔 입력으로
    let rows = store::messages(pool, session, None, 1000).await?;
    let m = rows
        .iter()
        .find(|m| {
            m.role == "tool" && m.meta.pointer("/tool/id").and_then(Value::as_str) == Some(tool_id)
        })
        .ok_or_else(|| AppError::not_found(format!("tool step {tool_id}")))?;
    let name = m
        .meta
        .pointer("/tool/name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let input = m.meta.pointer("/tool/input").cloned().unwrap_or(json!({}));
    let is_error = m
        .meta
        .pointer("/tool/isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(trace::shape(
        name,
        &input,
        Some((is_error, String::new(), Value::Null)),
    ))
}

/// 돌던 답을 멈추고 대화와 맡긴 일, 그 첨부를 지운다.
pub async fn delete_room(ctx: &Arc<Ctx>, session: &str) -> AppResult<()> {
    // 먼저 지운다: 멈추는 맡긴 일이 지울 대화에 답을 전하지 않는다
    let gone = store::soft_delete(ctx.app_sqlite()?, session).await?;
    for id in gone {
        engine(ctx).stop(&id);
        files::drop_session(ctx, &id).await?;
    }
    delegate::on_turn_end(ctx, session);
    ctx.events.changed("chat");
    Ok(())
}

async fn rooms(ctx: &Arc<Ctx>, a: RoomsArgs) -> AppResult<Value> {
    // 할 일 하나의 방을 찾을 때는 workspace 로 거르지 않는다 (다른 workspace 의 알림에서 열 수 있다)
    let workspace = a
        .workspace
        .filter(|w| !w.trim().is_empty() && a.task.is_none())
        .map(|w| (w, ctx.config().default_workspace().to_string()));
    let f = store::RoomFilter {
        date: a.date,
        task: a.task,
        kind: a.kind,
        limit: a.limit,
        workspace,
    };
    let items: Vec<Value> = store::list(ctx.app_sqlite()?, &f)
        .await?
        .iter()
        .map(|s| session_json(ctx, s))
        .collect();
    Ok(json!({"items": items}))
}

pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "chat.rooms", |c, a: RoomsArgs| async move {
        rooms(&c, a).await
    });
    r.handle(&ctx, "chat.room", |c, a: SessionArgs| async move {
        let s = store::get(c.app_sqlite()?, &a.session).await?;
        Ok(session_json(&c, &tokens::counted_once(&c, s).await?))
    });
    r.handle(&ctx, "chat.create", |c, a: CreateArgs| async move {
        let s = create_room(
            &c,
            a.task.as_deref(),
            a.model.as_deref(),
            a.title.as_deref(),
            a.workspace.as_deref(),
        )
        .await?;
        if let (Some(topic), None) = (a.topic.as_deref(), &s.task_id) {
            topics::set_topic(c.app_sqlite()?, &s.id, Some(topic)).await?;
            c.events.changed("chat");
        }
        Ok(session_json(&c, &store::get(c.app_sqlite()?, &s.id).await?))
    });
    r.handle(
        &ctx,
        "chat.error_help",
        |c, a: error_help::Args| async move { error_help::open(&c, a).await },
    );
    r.handle(&ctx, "chat.topics", |c, a: TopicsArgs| async move {
        let default = c.config().default_workspace().to_string();
        let ws = a
            .workspace
            .filter(|w| !w.trim().is_empty())
            .unwrap_or_else(|| default.clone());
        Ok(json!({"items": topics::list(c.app_sqlite()?, &ws, &default).await?}))
    });
    r.handle(&ctx, "chat.save_topic", |c, a: SaveTopicArgs| async move {
        let ws = a.workspace.as_deref().filter(|w| !w.trim().is_empty());
        let t = topics::save(c.app_sqlite()?, a.id.as_deref(), &a.title, ws).await?;
        c.events.changed("chat");
        Ok(t)
    });
    r.handle(&ctx, "chat.delete_topic", |c, a: TopicArgs| async move {
        topics::delete(c.app_sqlite()?, &a.id).await?;
        c.events.changed("chat");
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.set_topic", |c, a: SetTopicArgs| async move {
        topics::set_topic(c.app_sqlite()?, &a.session, a.topic.as_deref()).await?;
        c.events.changed("chat");
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.set_layout", |c, a: LayoutArgs| async move {
        topics::set_layout(c.app_sqlite()?, &a.id, a.layout).await?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.resume", |c, a: SessionArgs| async move {
        engine(&c).resume_turn(&a.session).await?;
        c.events.changed("chat");
        Ok(json!({"ok": true}))
    });
    r.handle(
        &ctx,
        "chat.leave_interrupted",
        |c, a: SessionArgs| async move {
            store::leave_cut_off(c.app_sqlite()?, &a.session).await?;
            delegate::on_turn_end(&c, &a.session);
            c.events.changed("chat");
            Ok(json!({"ok": true}))
        },
    );
    r.handle(&ctx, "chat.messages", |c, a: MessagesArgs| async move {
        let items = store::messages(
            c.app_sqlite()?,
            &a.session,
            a.before_seq,
            a.limit.unwrap_or(200),
        )
        .await?;
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "chat.send", |c, a: SendArgs| async move {
        engine(&c)
            .send_with(&a.session, &a.text, json!({}), &a.files)
            .await?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.stop", |c, a: SessionArgs| async move {
        Ok(json!({"stopped": engine(&c).stop(&a.session)}))
    });
    r.handle(&ctx, "chat.approve", |c, a: ApproveArgs| async move {
        engine(&c).approve(&a.session, &a.request_id, a.allow)?;
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.set_model", |c, a: ModelArgs| async move {
        Ok(session_json(
            &c,
            &set_model(&c, &a.session, &a.model).await?,
        ))
    });
    r.handle(&ctx, "chat.set_done", |c, a: DoneArgs| async move {
        store::set_done(c.app_sqlite()?, &a.session, a.done).await?;
        c.events.changed("chat");
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.seen", |c, a: SessionArgs| async move {
        // 안 읽은 답이 있었을 때만 표시(`runs.live`)를 다시 읽게 한다
        if store::mark_seen(c.app_sqlite()?, &a.session).await? {
            c.events.changed("chat");
        }
        Ok(json!({"ok": true}))
    });
    r.handle(&ctx, "chat.delete", |c, a: SessionArgs| async move {
        delete_room(&c, &a.session).await?;
        Ok(json!({"ok": true}))
    });
    files::rpc(&ctx, &mut r);
    made_files::rpc(&ctx, &mut r);
    written_files::rpc(&ctx, &mut r);
    r.handle(&ctx, "chat.trace", |c, a: TraceArgs| async move {
        trace_of(&c, &a.session, &a.tool_id).await
    });
    r.handle(&ctx, "chat.processes", |c, _: NoArgs| async move {
        Ok(json!({"items": engine(&c).processes()}))
    });
    r.handle(&ctx, "agents.overview", |c, _: NoArgs| async move {
        Ok(agents::overview(&c))
    });
    r.handle(&ctx, "agents.today", |c, _: NoArgs| async move {
        agents::today(&c).await
    });
    r.handle(
        &ctx,
        "agents.set_system_model",
        |c, a: RoleArgs| async move {
            agents::set_system_model(&c, &a.role, &a.model, a.effort.as_deref())
        },
    );
    r.handle(&ctx, "agents.work", |c, _: NoArgs| async move {
        Ok(design::view(&c))
    });
    r.handle(
        &ctx,
        "agents.set_area",
        |c, a: design::AreaArgs| async move { design::set_area(&c, a) },
    );
    r.handle(
        &ctx,
        "agents.save_role",
        |c, a: design::RoleArgs| async move { design::save_role(&c, a) },
    );
    r.handle(
        &ctx,
        "agents.delete_role",
        |c, a: design::RoleNameArgs| async move { design::delete_role(&c, &a.name) },
    );
    r.handle(
        &ctx,
        "agents.reset_role",
        |c, a: design::RoleNameArgs| async move { design::reset_role(&c, &a.name) },
    );
    r.handle(&ctx, "agents.clis", |c, _: NoArgs| async move {
        agents::clis(&c).await
    });
    r.handle(&ctx, "agents.switch", |c, a: SwitchArgs| async move {
        agents::switch(&c, &a.provider, &a.account).await
    });
    r.handle(&ctx, "agents.login", |c, a: ProviderArgs| async move {
        agents::login(&c, &a.provider)
    });
    r.handle(
        &ctx,
        "agents.cancel_login",
        |c, a: ProviderArgs| async move { agents::cancel_login(&c, &a.provider) },
    );
    r.handle(
        &ctx,
        "agents.remove_account",
        |c, a: SwitchArgs| async move { agents::remove_account(&c, &a.provider, &a.account).await },
    );
    r.handle(&ctx, "agents.refresh_usage", |c, a: UsageArgs| async move {
        let provider = a.provider.as_deref().filter(|p| !p.is_empty());
        agents::refresh_usage(&c, provider).await
    });
    r.handle(
        &ctx,
        "agents.refresh_models",
        |c, a: UsageArgs| async move {
            let provider = a.provider.as_deref().filter(|p| !p.is_empty());
            agents::refresh_models(&c, provider).await
        },
    );
    r.handle(
        &ctx,
        "agents.check_cli_updates",
        |c, a: UsageArgs| async move {
            let provider = a.provider.as_deref().filter(|p| !p.is_empty());
            agents::check_cli_updates(&c, provider).await
        },
    );
    r.handle(&ctx, "agents.update_cli", |c, a: ProviderArgs| async move {
        agents::update_cli(&c, &a.provider)
    });
    r
}

pub fn tools(ctx: Arc<Ctx>, reg: &mut ToolRegistry) -> AppResult<()> {
    let skills = ctx.skills.get();
    reg.define_with(
        &ctx,
        &skills,
        "authorize",
        vec![
            tting_task_manager_mcp::req(
                "source",
                tting_task_manager_mcp::enumeration(&authorize::SOURCES),
            ),
            tting_task_manager_mcp::arg("account", tting_task_manager_mcp::string()),
        ],
        authorize_tool,
    )?;
    reg.define_with(
        &ctx,
        &skills,
        "delegate",
        vec![
            tting_task_manager_mcp::req("title", tting_task_manager_mcp::string()),
            tting_task_manager_mcp::req("message", tting_task_manager_mcp::string()),
            tting_task_manager_mcp::arg("role", tting_task_manager_mcp::string()),
            tting_task_manager_mcp::arg("model", tting_task_manager_mcp::string()),
        ],
        delegate::tool,
    )
}

/// `authorize` 한 번: 원본을 다시 인가하고, 부른 세션이 실행 중이면 턴 끝에 새 `--mcp-config` 로 다시 띄운다.
async fn authorize_tool(
    ctx: Arc<Ctx>,
    a: Value,
    tc: tting_task_manager_mcp::ToolCtx,
) -> AppResult<tting_task_manager_mcp::ToolOutput> {
    let source = tting_task_manager_mcp::require_str(&a, "source")?;
    if !authorize::SOURCES.contains(&source) {
        return Err(AppError::invalid(format!("unknown source: {source}")));
    }
    let eng = engine(&ctx);
    let out = eng
        .authorizer()
        .authorize(
            &ctx.config(),
            source,
            tting_task_manager_mcp::str_arg(&a, "account"),
        )
        .await?;
    let reconnect = tc
        .session_id
        .as_deref()
        .is_some_and(|s| eng.mark_reconnect(s));
    let v = json!({"status": out.status, "url": out.url, "account": out.account, "note": out.note, "reconnect": reconnect});
    let sum = match v["url"].as_str() {
        Some(u) if v["status"] == "pending" => {
            format!("{source} authorization URL: {u}. Ask the user to open it")
        }
        _ => format!(
            "{source} authorized again. The session continues with new access after this turn"
        ),
    };
    Ok(tting_task_manager_mcp::ToolOutput::new(sum, v))
}

/// 요청을 받기 전에 한 번: 호스트에서 아직 도는 CLI 에 다시 붙고, 지난번에 끊긴 답을 정리하고, 이어 갈 대화를 돌려준다.
pub async fn boot(ctx: &Arc<Ctx>) -> Vec<String> {
    if ctx.app_sqlite().is_err() {
        return Vec::new();
    }
    engine(ctx).settle().await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "cut-off answers not settled");
        Vec::new()
    })
}

/// 끄기 전부터 돌던 CLI 의 밀린 출력을 처리하고 이어서 듣는다. 이벤트를 듣는 루프가 모두 선 뒤, 요청을 받기 전에 부른다.
pub async fn go_on(ctx: &Arc<Ctx>) {
    engine(ctx).go_on().await;
}

const CLI_UPDATES_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// 끊긴 답 `cut_off` 이어 가기 (켤 때 한 번) · 유휴 프로세스 회수 (1분마다) · 앱 밖 Claude 계정 전환 감지 (5초마다) · CLI 새 버전 확인 (6시간마다).
pub fn spawn_loops(ctx: Arc<Ctx>, cut_off: Vec<String>) {
    let e = engine(&ctx);
    tokio::spawn(async move {
        // MCP 가 뜬 뒤에 이어 간다
        tokio::time::sleep(Duration::from_secs(3)).await;
        match e.recover(cut_off).await {
            Ok(n) if n > 0 => tracing::info!(n, "resumed interrupted answers"),
            Err(e) => tracing::warn!(error = %e, "resume interrupted answers failed"),
            _ => {}
        }
    });
    if !tting_task_manager_runtime::loops_disabled() {
        agents::spawn_usage(&ctx, PollPlan::default());
    }
    let c = ctx.clone();
    let w = Arc::new(std::sync::Mutex::new(cli_accounts::ClaudeWatch::default()));
    tting_task_manager_runtime::every("chat.account_watch", Duration::from_secs(5), move || {
        let c = c.clone();
        let w = w.clone();
        async move { agents::watch_external(&c, &w).await }
    });
    let m = ctx.clone();
    tting_task_manager_runtime::every("chat.models", Duration::from_secs(60 * 60), move || {
        let m = m.clone();
        async move { agents::refresh_models(&m, None).await.map(drop) }
    });
    let u = ctx.clone();
    tting_task_manager_runtime::every("chat.cli_updates", CLI_UPDATES_EVERY, move || {
        let u = u.clone();
        async move { agents::check_cli_updates(&u, None).await.map(drop) }
    });
    let f = ctx.clone();
    tting_task_manager_runtime::every(
        "chat.attachments",
        Duration::from_secs(60 * 60),
        move || {
            let f = f.clone();
            async move { files::sweep(&f).await }
        },
    );
    tting_task_manager_runtime::every("chat.idle", Duration::from_secs(60), move || {
        let ctx = ctx.clone();
        async move {
            let gone = engine(&ctx).reap_idle(engine::idle_after());
            if !gone.is_empty() {
                tracing::info!(n = gone.len(), "reaped idle chat processes");
            }
            Ok(())
        }
    });
}
