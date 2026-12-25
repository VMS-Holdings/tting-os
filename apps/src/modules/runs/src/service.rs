//! RunService — queued → 실행, 결과 없는 턴 nudge, 재기동 복구, Restart / Restart session, 할 일 상태 전이.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tting_task_manager_app::removal;
use tting_task_manager_app::tasks::{self, Item};
use tting_task_manager_base::chat_models::can_switch_model;
use tting_task_manager_base::{AppError, AppResult, refs::to_ref};
use tting_task_manager_chat::{ChatEngine, SessionExtras, engine};
use tting_task_manager_mcp::str_arg;
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::NoticeLevel;
use tting_task_manager_skills::{role_id, slots};

use crate::model::{self, NewRun, Run};
use crate::rules::{self, MAX_NUDGES, MAX_RESUMES};
use tting_task_manager_base::text::clip;

/// Run 세션을 움직이는 쪽. 기본은 chat 엔진, 시험은 가짜.
#[async_trait]
pub trait Driver: Send + Sync {
    async fn send(&self, session: &str, text: &str, meta: Value) -> AppResult<()> {
        self.send_with(session, text, meta, &[]).await
    }
    /// `files`: 함께 보내는 첨부 (`files.put` 이 돌려준 id)
    async fn send_with(
        &self,
        session: &str,
        text: &str,
        meta: Value,
        files: &[String],
    ) -> AppResult<()>;
    fn stop(&self, session: &str) -> bool;
    fn is_busy(&self, session: &str) -> bool;
    /// 프로세스가 돌고 있으면 일하는 중인지, 없으면 `None`.
    fn working(&self, _session: &str) -> Option<bool> {
        None
    }
    /// 응답 중이면 cut → 끝나길 기다림 → 스킬 다시 읽기 → `message` 로 이어 가기. 유휴면 끊기만.
    async fn restart(&self, session: &str, message: Option<&str>) -> AppResult<bool>;
    async fn handoff(&self, session: &str, model: &str) -> AppResult<()>;
}

pub struct ChatDriver(pub Arc<ChatEngine>);

#[async_trait]
impl Driver for ChatDriver {
    async fn send_with(
        &self,
        session: &str,
        text: &str,
        meta: Value,
        files: &[String],
    ) -> AppResult<()> {
        self.0.send_with(session, text, meta, files).await
    }
    fn stop(&self, session: &str) -> bool {
        self.0.stop(session)
    }
    fn is_busy(&self, session: &str) -> bool {
        self.0.is_busy(session)
    }
    fn working(&self, session: &str) -> Option<bool> {
        self.0.working(session)
    }
    async fn restart(&self, session: &str, message: Option<&str>) -> AppResult<bool> {
        self.0
            .restart(session, message, json!({"auto": "restart_session"}))
            .await
    }
    async fn handoff(&self, session: &str, model: &str) -> AppResult<()> {
        self.0.handoff(session, model).await
    }
}

pub struct RunService {
    pub ctx: Arc<Ctx>,
    driver: Arc<dyn Driver>,
    tick_lock: tokio::sync::Mutex<()>,
    /// run_ticket 이 outputs 결과를 기다리는 최대 시간
    pub(crate) ticket_wait: Duration,
}

pub const TICKET_WAIT: Duration = Duration::from_secs(45);

static SERVICES: OnceLock<Mutex<Vec<(usize, Arc<RunService>)>>> = OnceLock::new();

/// Ctx 하나에 서비스 하나. 처음 만들 때 chat 엔진에 Run 세션 규칙 훅을 단다.
pub fn service(ctx: &Arc<Ctx>) -> Arc<RunService> {
    service_with(ctx, Arc::new(ChatDriver(engine(ctx))), TICKET_WAIT)
}

/// 세션 엔진 · 티켓 대기를 정해 서비스를 만든다(시험은 가짜 엔진). 이미 있으면 그것을 돌려준다.
pub fn service_with(
    ctx: &Arc<Ctx>,
    driver: Arc<dyn Driver>,
    ticket_wait: Duration,
) -> Arc<RunService> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = SERVICES
        .get_or_init(Default::default)
        .lock()
        .expect("services lock");
    if let Some((_, s)) = all.iter().find(|(k, _)| *k == key) {
        return s.clone();
    }
    let eng = engine(ctx);
    let s = Arc::new(RunService {
        ctx: ctx.clone(),
        driver,
        tick_lock: tokio::sync::Mutex::new(()),
        ticket_wait,
    });
    let c = ctx.clone();
    eng.add_hook(Arc::new(move |sess| {
        let c = c.clone();
        Box::pin(async move {
            if sess.kind != "run" {
                return Ok(None);
            }
            let Some(run) = model::by_session(c.app_sqlite()?, &sess.id).await? else {
                return Ok(None);
            };
            crate::workspace::restore_worktree(&c, &run).await;
            Ok(Some(SessionExtras {
                rules: Some(run_rules(&c, &run)?),
                headers: vec![("x-tting-task-manager-run".into(), run.id.clone())],
                cwd: None,
                model: None,
                effort: c.config().effort_for(
                    tting_task_manager_config::WorkArea::Run,
                    run.role.as_deref(),
                ),
            }))
        })
    }));
    let me = Arc::downgrade(&s);
    eng.on_lost(Arc::new(move |sess| {
        let Some(me) = me.upgrade() else { return };
        tokio::spawn(async move {
            if let Err(e) = me.recover_session(&sess.id).await {
                tracing::warn!(session = %sess.id, error = %e, "resume run failed");
            }
        });
    }));
    all.push((key, s.clone()));
    s
}

/// Run 시스템 규칙: run-rules + 사람이 볼 HTML 의 규칙 + 역할 지침(`{{skill_dir}}` · `{{preview_dir}}` 치환) + 그 역할에 켜 둔 스킬.
pub fn run_rules(ctx: &Arc<Ctx>, run: &Run) -> AppResult<String> {
    let skills = ctx.skills.get();
    let paths = &ctx.paths;
    let mut out = vec![skills.render(
        "delegated-runs/run-rules",
        "rules",
        &slots! {
            "run" => run.id.as_str(),
            "ref" => to_ref(&run.task_id),
            "workspace" => paths.workspaces_root().to_string_lossy().to_string(),
            "projects" => ctx.config().project_refs().join(", "),
            "language" => ctx.lang_label(),
        },
    )?];
    out.push(skills.page_rules()?);
    let cfg = ctx.config();
    let role = run.role.as_deref().map(|r| cfg.role_name(r));
    // 그 사이 지운 역할이면 역할 지침 없이 돈다
    if let Some(role) = role
        && skills.section(&role_id(role), "rules").is_some()
    {
        let id = role_id(role);
        let dir = skills
            .dir(&id)
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_default();
        let preview_dir = ctx
            .paths
            .data_dir()
            .join("previews")
            .join(&run.id)
            .to_string_lossy()
            .to_string();
        let s = slots! {"skill_dir" => dir.as_str(), "preview_dir" => preview_dir.as_str(), "run" => run.id.as_str()};
        out.push(skills.render(&id, "rules", &s)?);
        let set = cfg.roles.get(role).map(|r| r.skills.clone());
        let members = skills.role_members(role, &set.unwrap_or_default());
        if let Some(list) = skills.role_skill_list(&members) {
            let rules = "delegated-runs/run-rules";
            out.push(skills.render(rules, "role-skills", &slots! {"skills" => list})?);
        }
    }
    Ok(out.join("\n\n"))
}

impl RunService {
    pub fn driver(&self) -> Arc<dyn Driver> {
        self.driver.clone()
    }

    pub fn emit(&self, run: &Run) {
        self.ctx.events.emit(
            "run",
            json!({"run": run.id, "task": to_ref(&run.task_id), "state": run.state}),
        );
    }

    async fn emit_id(&self, id: &str) -> AppResult<Run> {
        let r = model::get(self.ctx.app_sqlite()?, id).await?;
        self.emit(&r);
        Ok(r)
    }

    /// Run 하나를 큐에 넣는다 (`run_request` · `runs.start` · 스케줄).
    pub async fn request(self: &Arc<Self>, n: NewRun) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        if n.note.trim().is_empty() {
            return Err(AppError::invalid("note (the work spec) is empty"));
        }
        if let Some(r) = &n.role {
            rules::check_role(&self.ctx.config(), r)?;
        }
        let task = tasks::get(pool, &n.task_id).await?;
        if task.kind != "task" {
            return Err(AppError::invalid("runs can only be started for tasks"));
        }
        if !task.is_open() {
            return Err(AppError::conflict(format!(
                "{} is already finished (reopen it first)",
                task.r#ref()
            )));
        }
        // 같은 명세의 살아 있는 Run 이 있으면 새로 띄우지 않는다 (1 Run = 1 주제).
        let norm = rules::normalize_note(&n.note);
        for r in model::list(
            pool,
            &model::ListFilter {
                task: Some(n.task_id.clone()),
                state: Some("live".into()),
                limit: Some(100),
            },
        )
        .await?
        {
            if rules::normalize_note(r.note.as_deref().unwrap_or("")) == norm {
                return Err(AppError::conflict(format!(
                    "run {} with the same spec is already {}; continue in that run",
                    r.id, r.state
                )));
            }
        }
        let run = model::insert(pool, &n).await?;
        self.emit(&run);
        self.ctx.events.changed("tasks");
        let me = self.clone();
        tokio::spawn(async move {
            if let Err(e) = me.tick().await {
                tracing::warn!(error = %e, "run tick");
            }
        });
        Ok(run)
    }

    /// queued → 실행 (15초마다 + 큐에 넣을 때).
    pub async fn tick(self: &Arc<Self>) -> AppResult<usize> {
        let _g = self.tick_lock.lock().await;
        let pool = self.ctx.app_sqlite()?.clone();
        let due = model::due_queued(&pool).await?;
        let n = due.len();
        for run in due {
            if let Err(e) = self.start(&run).await {
                tracing::warn!(run = %run.id, error = %e, "start run failed");
                let recorded = async {
                    model::patch(&pool, &run.id, &json!({"last_error": e.to_string()})).await?;
                    model::set_state(&pool, &run.id, "failed", None).await?;
                    self.emit_id(&run.id).await
                };
                if let Err(e2) = recorded.await {
                    tracing::warn!(run = %run.id, error = %e2, "record failed run start failed");
                }
            }
        }
        Ok(n)
    }

    async fn start(self: &Arc<Self>, run: &Run) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?.clone();
        let task = tasks::get(&pool, &run.task_id).await?;
        let cfg = self.ctx.config();
        let model_id = run
            .model
            .clone()
            .or_else(|| {
                run.role
                    .as_deref()
                    .and_then(|r| cfg.role_model(r))
                    .map(String::from)
            })
            .unwrap_or_else(|| cfg.models.run_model().to_string());
        let model_id = tting_task_manager_model::catalog::resolve(&model_id);
        let title = run
            .note
            .as_deref()
            .and_then(|n| n.lines().find(|l| !l.trim().is_empty()))
            .map(|l| clip(l.trim(), 60));
        let (dir, place) = crate::projects::start_dir(&self.ctx, &task, run).await?;
        let session = tting_task_manager_chat::NewSession {
            kind: "run".into(),
            task_id: Some(run.task_id.clone()),
            title: title.or_else(|| task.title.clone()),
            cwd: Some(dir.to_string_lossy().to_string()),
            project: place["project"].as_str().map(String::from),
            model: Some(model_id),
            ..Default::default()
        };
        let mut patch = if place.is_object() { place } else { json!({}) };
        patch["prev_status"] = json!(
            run.prev_status
                .as_deref()
                .unwrap_or_else(|| tasks::status_of(&task))
        );
        let worktree = Run {
            project: patch["project"].as_str().map(String::from),
            worktree: patch["worktree"].as_str().map(String::from),
            ..run.clone()
        };
        let Some(run) = model::begin(&pool, &run.id, session, patch).await? else {
            crate::workspace::cleanup_if_clean(&self.ctx, &worktree);
            return Ok(());
        };
        let sid = run.session_id.clone().unwrap_or_default();
        let msg = self.start_message(&run, &task, &dir).await?;
        self.emit(&run);
        self.driver()
            .send(&sid, &msg, json!({"auto": "run_start", "run": run.id}))
            .await
    }

    /// run-start-message 슬롯 채우기.
    async fn start_message(
        &self,
        run: &Run,
        task: &Item,
        dir: &std::path::Path,
    ) -> AppResult<String> {
        let pool = self.ctx.app_sqlite()?;
        let title = task.title.clone().unwrap_or_default();
        let meta = &task.meta;
        let s = |k: &str| str_arg(meta, k).map(String::from);
        let past: Vec<String> = model::past(pool, run, &title)
            .await?
            .into_iter()
            .map(|(sum, pr, at)| {
                let mut l = format!(
                    "- {} {}",
                    tting_task_manager_base::time::kst_display(at),
                    clip(
                        sum.as_deref().unwrap_or("").trim(),
                        rules::PAST_RESULT_CHARS
                    )
                );
                if let Some(pr) = pr {
                    l.push_str(&format!(" ({pr})"));
                }
                l
            })
            .collect();
        let from = tasks::is_external(&task.source).then(|| task.source.clone());
        let files = tting_task_manager_chat::files::paths_of_task(&self.ctx, &task.id).await?;
        let text = s("text").map(|t| {
            clip(
                &tting_task_manager_scrub::scrub(&t),
                rules::START_TEXT_CHARS,
            )
        });
        // 고정 선호·관련 지식: 할 일 meta 에 적힌 게 있으면 그것, 없으면 지식 영역에서 찾는다.
        let found = tting_task_manager_knowledge::run_context::run_context(&self.ctx, &title).await;
        self.ctx.skills.get().render("delegated-runs/run-start-message", "message",
            &slots! {
                "run" => run.id.as_str(),
                "ref" => to_ref(&task.id),
                "title" => title.as_str(),
                "source_ref" => s("source_ref"),
                "url" => task.url.clone(),
                "from" => from,
                "where" => s("channel").or_else(|| s("where")),
                "cwd" => dir.to_string_lossy().to_string(),
                "branch" => run.branch.clone(),
                "detail" => task.body.as_deref().filter(|b| !b.trim().is_empty()).map(|b| clip(b, rules::START_NOTE_CHARS)),
                "note" => run.note.as_deref().map(|n| clip(n, rules::START_NOTE_CHARS)),
                "rules" => s("profile_rules").or(found.rules),
                "related" => s("related").or(found.related),
                "past" => (!past.is_empty()).then(|| past.join("\n")),
                "text" => text,
                "files" => files.map(|f| format!("\n{f}")),
            },
        )
    }

    /// 결과 도구로 끝난 Run 정리: 다른 Run 이 살아 있으면 `pending_result`, 마지막이면 In Review + FinishAsk.
    pub async fn settle(&self, run_id: &str) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        let task = tasks::get(pool, &run.task_id).await?;
        if !task.is_open() {
            return Ok(run);
        }
        let route = json!({"screen": "rooms", "task": to_ref(&task.id), "run": run.id});
        if model::other_live(pool, &run.task_id, &run.id).await? > 0 {
            model::patch(pool, &run.id, &json!({"pending_result": true})).await?;
            self.result_ready(&format!("run:{}:result", run.id), &task, route);
        } else {
            model::clear_pending(pool, &run.task_id).await?;
            tting_task_manager_app::finish::move_to(pool, &task.id, "in_review").await?;
            tasks::set_meta(pool, &task.id, "finish_ask", Some(json!({"run": run.id, "text": "이 할 일을 끝낼까요?", "at": chrono::Utc::now()})))
                .await?;
            self.result_ready(&format!("task:{}:finish", task.id), &task, route);
        }
        self.ctx.events.changed("tasks");
        self.emit_id(&run.id).await
    }

    /// 결과 확인을 기다린다는 알림. 받아들이거나 할 일을 끝내면 읽음이 된다 (app 의 notices 가 DB 로 맞춘다).
    fn result_ready(&self, subject: &str, task: &tasks::Item, route: Value) {
        self.ctx.events.notice_about(
            subject,
            NoticeLevel::Info,
            "server.notice.run_result",
            json!({"title": task.title}),
            Some(route),
        );
    }

    /// 실패·버림·미완: 다른 Run 이 없으면 할 일을 `prev_status` 로 되돌린다.
    pub async fn release_task(&self, run: &Run) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        let task = tasks::get(pool, &run.task_id).await?;
        if !task.is_open() || model::other_live(pool, &run.task_id, &run.id).await? > 0 {
            return Ok(());
        }
        let prev = run.prev_status.clone().unwrap_or_else(|| "todo".into());
        if prev != tasks::status_of(&task)
            && tasks::check_status(&prev).is_ok()
            && !matches!(prev.as_str(), "done" | "canceled")
        {
            tting_task_manager_app::finish::move_to(pool, &task.id, &prev).await?;
        }
        self.ctx.events.changed("tasks");
        Ok(())
    }

    pub async fn fail(&self, run: &Run, error: &str) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        model::patch(
            pool,
            &run.id,
            &json!({"last_error": tting_task_manager_scrub::scrubbed_line(error, 1000)}),
        )
        .await?;
        let r = model::set_state(pool, &run.id, "failed", None).await?;
        self.release_task(&r).await?;
        self.emit(&r);
        Ok(r)
    }

    /// chat 이벤트를 보고 결과 없는 턴을 처리한다.
    pub async fn on_chat_event(&self, ev: &Value) -> AppResult<()> {
        let Some(session) = ev.get("sessionId").and_then(Value::as_str) else {
            return Ok(());
        };
        let kind = ev.get("type").and_then(Value::as_str).unwrap_or("");
        if !matches!(kind, "done" | "error") {
            return Ok(());
        }
        let pool = self.ctx.app_sqlite()?;
        let Some(run) = model::by_session(pool, session).await? else {
            return Ok(());
        };
        if kind == "error" {
            if run.is_live() && run.state != "queued" {
                let msg = ev
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("engine error");
                self.fail(&run, msg).await?;
            }
            return Ok(());
        }
        if ev.get("continues").and_then(Value::as_bool) == Some(true) {
            return Ok(());
        }
        if !matches!(run.state.as_str(), "planning" | "working") {
            return Ok(());
        }
        if ev.get("isError").and_then(Value::as_bool) == Some(true) {
            let msg = ev
                .get("text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
                .unwrap_or("model response error");
            self.fail(&run, msg).await?;
            return Ok(());
        }
        // 결과를 낸 뒤 이어진 말에 답만 했다: 결과를 다시 요구하지 않는다
        if let Some(before) = &run.before_reply
            && !crate::follow::worked_since(&self.ctx, &run, before).await?
        {
            self.back_to_result(&run, before).await?;
            return Ok(());
        }
        // 결과 도구 없이 턴이 끝났다
        if run.nudges < MAX_NUDGES {
            model::patch(pool, &run.id, &json!({"nudges": run.nudges + 1})).await?;
            let msg = self.ctx.skills.get().render(
                "delegated-runs/run-keep-going-nudge",
                "message",
                &slots! {"run" => run.id.as_str()},
            )?;
            self.driver()
                .send(session, &msg, json!({"auto": "nudge", "run": run.id}))
                .await?;
        } else {
            let r = model::set_state(pool, &run.id, "waiting", Some("answer")).await?;
            self.emit(&r);
            self.ctx.events.notice_about(
                &format!("run:{}:waiting", r.id),
                NoticeLevel::Info,
                "server.notice.run_waiting",
                json!({}),
                Some(json!({"screen": "rooms", "task": to_ref(&r.task_id)})),
            );
        }
        Ok(())
    }

    /// 서버 기동 시 끊긴 Run 을 이어 간다. 호스트에서 CLI 가 계속 돌던 Run 은 끊긴 것이 아니다.
    pub async fn recover(&self) -> AppResult<usize> {
        let cut = self.interrupted().await?;
        self.recover_all(cut).await
    }

    /// 일하던 중으로 적힌 Run. 켜자마자 읽어야 그 뒤에 시작한 Run 이 섞이지 않는다.
    pub(crate) async fn interrupted(&self) -> AppResult<Vec<String>> {
        let all = model::interrupted(self.ctx.app_sqlite()?).await?;
        Ok(all.into_iter().map(|r| r.id).collect())
    }

    pub(crate) async fn recover_all(&self, cut: Vec<String>) -> AppResult<usize> {
        let mut n = 0;
        for id in cut {
            // 기다리는 사이 사용자가 멈췄을 수 있다
            let run = model::get(self.ctx.app_sqlite()?, &id).await?;
            if !matches!(run.state.as_str(), "planning" | "working") {
                continue;
            }
            let session = run.session_id.clone().unwrap_or_default();
            match self.driver().working(&session) {
                Some(true) => {}
                // 턴의 끝을 저장한 바로 뒤에 앱 서버가 죽어 그 뒤의 일을 못 했다
                Some(false) => {
                    self.on_chat_event(&json!({"type": "done", "sessionId": session}))
                        .await?;
                }
                None => n += usize::from(self.resume(&run, &session).await?),
            }
        }
        Ok(n)
    }

    /// CLI 를 잃은 대화의 Run 을 이어 간다.
    async fn recover_session(&self, session: &str) -> AppResult<()> {
        let run = model::by_session(self.ctx.app_sqlite()?, session).await?;
        if let Some(run) = run.filter(|r| matches!(r.state.as_str(), "planning" | "working")) {
            self.resume(&run, session).await?;
        }
        Ok(())
    }

    /// 새 CLI 로 이어 간다. 여러 번 이어도 끝나지 못한 Run 은 멈춘다.
    async fn resume(&self, run: &Run, session: &str) -> AppResult<bool> {
        let pool = self.ctx.app_sqlite()?;
        if run.resumes >= MAX_RESUMES {
            let r = model::set_state(pool, &run.id, "stopped", None).await?;
            model::patch(
                pool,
                &run.id,
                &json!({"last_error": "exceeded the automatic resume limit after server restarts"}),
            )
            .await?;
            self.release_task(&r).await?;
            self.emit(&r);
            return Ok(false);
        }
        model::patch(pool, &run.id, &json!({"resumes": run.resumes + 1})).await?;
        let msg = self.ctx.skills.get().render(
            "delegated-runs/run-resume-after-restart",
            "message",
            &slots! {"run" => run.id.as_str()},
        )?;
        let meta = json!({"auto": "resume", "run": run.id});
        if let Err(e) = self.driver().send(session, &msg, meta).await {
            self.fail(run, &e.to_string()).await?;
            return Ok(false);
        }
        Ok(true)
    }

    /// Restart: stopped·failed·done 만. 할 일이 끝났으면 읽기 전용.
    pub async fn restart(self: &Arc<Self>, run_id: &str) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?.clone();
        let run = model::get(&pool, run_id).await?;
        if !matches!(run.state.as_str(), "stopped" | "failed" | "done") {
            return Err(AppError::conflict(format!(
                "a {} run cannot be restarted",
                run.state
            )));
        }
        let task = tasks::get(&pool, &run.task_id).await?;
        if !task.is_open() {
            return Err(AppError::forbidden(
                "this run belongs to a finished task; reopen the task first",
            ));
        }
        tasks::set_meta(&pool, &task.id, "finish_ask", None).await?;
        model::patch(
            &pool,
            &run.id,
            &json!({"pending_result": false, "nudges": 0, "last_error": null, "before_reply": null}),
        )
        .await?;
        match &run.session_id {
            Some(sid) => {
                self.ctx.skills.reload();
                let r = model::set_state(&pool, &run.id, "working", None).await?;
                if matches!(tasks::status_of(&task), "backlog" | "todo" | "in_review") {
                    tting_task_manager_app::finish::move_to(&pool, &task.id, "in_progress").await?;
                }
                let msg = self.ctx.skills.get().render(
                    "delegated-runs/run-restart-message",
                    "message",
                    &slots! {"run" => run.id.as_str()},
                )?;
                self.driver()
                    .send(sid, &msg, json!({"auto": "restart", "run": run.id}))
                    .await?;
                self.emit(&r);
                Ok(r)
            }
            None => {
                let r = model::set_state(&pool, &run.id, "queued", None).await?;
                self.emit(&r);
                let me = self.clone();
                tokio::spawn(async move { me.tick().await });
                Ok(r)
            }
        }
    }

    /// Restart session: 상태·대화는 그대로 두고 최신 스킬·MCP·설정으로 프로세스만 다시.
    pub async fn restart_session(&self, run_id: &str) -> AppResult<Value> {
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        if !matches!(run.state.as_str(), "planning" | "working" | "waiting") {
            return Err(AppError::conflict(format!(
                "a {} run cannot restart its session",
                run.state
            )));
        }
        let sid = run
            .session_id
            .clone()
            .ok_or_else(|| AppError::conflict("no session yet"))?;
        let d = self.driver();
        let busy = d.is_busy(&sid);
        let msg = if busy {
            Some(self.ctx.skills.get().render(
                "delegated-runs/run-session-restart-message",
                "message",
                &slots! {"run" => run.id.as_str()},
            )?)
        } else {
            None
        };
        d.restart(&sid, msg.as_deref()).await?;
        let r = model::get(pool, run_id).await?;
        self.emit(&r);
        Ok(json!({"run": r.to_json(), "was_busy": busy}))
    }

    pub async fn stop(&self, run_id: &str) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        if let Some(s) = &run.session_id {
            self.driver().stop(s);
        }
        if !run.is_live() {
            return Ok(run);
        }
        let r = model::set_state(pool, &run.id, "stopped", None).await?;
        self.release_task(&r).await?;
        self.emit(&r);
        Ok(r)
    }

    /// 초안 받아들이기 → done + 정리.
    pub async fn accept(&self, run_id: &str) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        // 이미 끝난 Run 의 결과는 확인했다고만 적는다
        if run.pending_result {
            let seen = json!({"pending_result": false, "seen_at": chrono::Utc::now().to_rfc3339()});
            model::patch(pool, &run.id, &seen).await?;
            return self.emit_id(&run.id).await;
        }
        if run.state != "waiting" {
            return Err(AppError::conflict("no draft is waiting"));
        }
        if let Some(s) = &run.session_id {
            self.driver().stop(s);
        }
        model::set_state(pool, &run.id, "done", None).await?;
        let seen = json!({"seen_at": chrono::Utc::now().to_rfc3339()});
        model::patch(pool, &run.id, &seen).await?;
        let r = self.settle(&run.id).await?;
        crate::workspace::cleanup_if_clean(&self.ctx, &r);
        Ok(r)
    }

    pub async fn discard(&self, run_id: &str) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        if let Some(s) = &run.session_id {
            self.driver().stop(s);
        }
        let r = model::set_state(pool, &run.id, "stopped", None).await?;
        model::patch(pool, &run.id, &json!({"pending_result": false})).await?;
        crate::workspace::cleanup(&self.ctx, &r);
        self.release_task(&r).await?;
        self.settle_waiting(&r.task_id).await?;
        self.emit(&r);
        Ok(r)
    }

    /// 도는 Run 이 더 없는데 결과를 기다리던 Run 이 있으면 이제 그 결과로 묻는다.
    async fn settle_waiting(&self, task_id: &str) -> AppResult<()> {
        let runs = model::list(
            self.ctx.app_sqlite()?,
            &model::ListFilter {
                task: Some(task_id.into()),
                ..Default::default()
            },
        )
        .await?;
        if runs.iter().any(Run::is_live) {
            return Ok(());
        }
        if let Some(last) = runs.iter().find(|r| r.state == "done" && r.pending_result) {
            self.settle(&last.id).await?;
        }
        Ok(())
    }

    /// Run 하나와 그 기록을 지운다. 할 일 · 할 일 대화 · 다른 Run 은 남는다. 도는 중이면 멈춘다.
    pub async fn delete(&self, run_id: &str) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        let id = run_id.to_owned();
        // 표시한 뒤 멈춘다: 멈추며 끝난 턴이 지운 Run 을 이어 가지 않는다
        let (run, asked, sessions) = pool
            .write(move |tx| {
                let run = model::get_in(tx, &id)?;
                let asked = removal::asks_about(&tasks::get_in(tx, &run.task_id)?, &id);
                let at = removal::stamp_in(tx)?;
                let sessions = match &run.session_id {
                    Some(s) => tting_task_manager_chat::store::soft_delete_in(tx, s, at)?,
                    None => vec![],
                };
                removal::delete_run_in(tx, &id, at, asked)?;
                if asked {
                    tasks::set_meta_in(tx, &run.task_id, "finish_ask", None)?;
                }
                Ok((run, asked, sessions))
            })
            .await?;
        for s in &sessions {
            self.driver().stop(s);
        }
        crate::workspace::cleanup_if_clean(&self.ctx, &run);
        // 끝난 지 오래된 Run 은 할 일의 지금 상태와 상관없다
        if run.is_live() || asked {
            match self.beside(&run).await? {
                Some(other) if asked => drop(self.settle(&other).await?),
                _ => self.release_task(&run).await?,
            }
            self.settle_waiting(&run.task_id).await?;
        }
        removal::emit_run(&self.ctx, &run.id, &run.task_id, removal::DELETED);
        self.changed();
        Ok(())
    }

    /// 이 Run 과 같은 때 돌아 결과를 함께 물었던, 끝난 다른 Run.
    async fn beside(&self, run: &Run) -> AppResult<Option<String>> {
        let done = model::list(
            self.ctx.app_sqlite()?,
            &model::ListFilter {
                task: Some(run.task_id.clone()),
                state: Some("done".into()),
                ..Default::default()
            },
        )
        .await?;
        Ok(done
            .into_iter()
            .filter(|r| r.finished_at.is_some_and(|f| f >= run.started_at))
            .max_by_key(|r| r.finished_at)
            .map(|r| r.id))
    }

    /// 지운 Run 을 되살린다. 돌다 멈춘 Run 은 중단 상태로 돌아오고 다시 돌지 않는다.
    pub async fn undelete(&self, run_id: &str) -> AppResult<Run> {
        let id = run_id.to_owned();
        let run = self
            .ctx
            .app_sqlite()?
            .write(move |tx| {
                let run = model::deleted_in(tx, &id)?;
                tasks::get_in(tx, &run.0.task_id)?;
                if let Some(s) = &run.0.session_id {
                    tting_task_manager_chat::store::restore_in(tx, s, run.1)?;
                }
                removal::restore_run_in(tx, &id)?;
                Ok(run.0)
            })
            .await?;
        self.settle_waiting(&run.task_id).await?;
        removal::emit_run(&self.ctx, &run.id, &run.task_id, removal::RESTORED);
        self.changed();
        model::get(self.ctx.app_sqlite()?, run_id).await
    }

    fn changed(&self) {
        for scope in ["tasks", "runs", "chat", "outputs", "notices", "previews"] {
            self.ctx.events.changed(scope);
        }
    }

    /// 할 일과 함께 지우거나 되살린 Run 의 뒷정리 (app 의 `removal` 이 알린다).
    pub async fn on_run_event(&self, ev: &Value) -> AppResult<()> {
        let Some(id) = str_arg(ev, "run") else {
            return Ok(());
        };
        match str_arg(ev, "state") {
            Some(removal::DELETED) => {
                let id = id.to_owned();
                let gone = self
                    .ctx
                    .app_sqlite()?
                    .read(move |c| model::deleted_in(c, &id))
                    .await;
                match gone {
                    Ok((run, _)) => crate::workspace::cleanup_if_clean(&self.ctx, &run),
                    Err(AppError::NotFound(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Some(removal::RESTORED) => {
                let run = model::get(self.ctx.app_sqlite()?, id).await?;
                self.settle_waiting(&run.task_id).await?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Run 의 모델 바꾸기. 시작 전이면 기록만 바꾼다. 일하는 중이거나 엔진이 다르면 지난 대화를 넘겨 새 모델로 옮기고,
    /// 일하던 중이었으면 이어서 하게 한다. 같은 엔진이고 쉬는 중이면 다음 발화부터 새 모델이 이어 받는다.
    pub async fn set_model(&self, run_id: &str, to: &str) -> AppResult<Run> {
        if !tting_task_manager_base::chat_models::is_valid_model_setting(to) {
            return Err(AppError::invalid(format!("invalid model: {to}")));
        }
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        if run.model.as_deref() == Some(to) {
            return Ok(run);
        }
        if !tasks::get(pool, &run.task_id).await?.is_open() {
            return Err(AppError::forbidden("runs of a finished task are read-only"));
        }
        if let Some(sid) = &run.session_id {
            let s = tting_task_manager_chat::store::get(pool, sid).await?;
            let from = s
                .model
                .clone()
                .or_else(|| run.model.clone())
                .unwrap_or_default();
            let busy = self.driver.is_busy(sid);
            if !busy && can_switch_model(s.turns, &from, to) {
                self.driver.stop(sid);
                tting_task_manager_chat::store::set_model(pool, sid, to).await?;
            } else {
                self.driver.handoff(sid, to).await?;
            }
            if busy {
                let msg = self.ctx.skills.get().render(
                    "delegated-runs/run-handoff-message",
                    "message",
                    &slots! {"model" => to},
                )?;
                self.driver
                    .send(sid, &msg, json!({"auto": "handoff", "run": run.id}))
                    .await?;
            }
        }
        let r = model::patch(pool, &run.id, &json!({"model": to})).await?;
        self.emit(&r);
        Ok(r)
    }

    /// 목표를 고친다. 일하는 중이면 바로 알리고, 쉬는 중이면 다음 메시지 앞에 붙여 알린다. 시작 전이면 시작할 때 새 목표로 시작한다.
    pub async fn set_note(&self, run_id: &str, note: &str) -> AppResult<Run> {
        let note = note.trim();
        if note.is_empty() {
            return Err(AppError::invalid("the goal is empty"));
        }
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        if run.note.as_deref() == Some(note) {
            return Ok(run);
        }
        if !tasks::get(pool, &run.task_id).await?.is_open() {
            return Err(AppError::forbidden("runs of a finished task are read-only"));
        }
        let (id, text) = (run.id.clone(), note.to_owned());
        let r = pool
            .write(move |tx| model::set_note_in(tx, &id, &text))
            .await?;
        // 고치는 사이 시작했을 수 있어 고친 뒤의 상태를 본다
        if let Some(sid) = &r.session_id {
            let msg = self.ctx.skills.get().render(
                "delegated-runs/run-goal-message",
                "message",
                &slots! {"run" => r.id.as_str(), "note" => r.note.as_deref().map(|n| clip(n, rules::START_NOTE_CHARS))},
            )?;
            let working = matches!(r.state.as_str(), "planning" | "working");
            let meta = json!({"auto": "goal", "run": r.id});
            // 바로 전하지 못했으면 다음 메시지에 붙인다
            if !working || self.driver.send(sid, &msg, meta).await.is_err() {
                tting_task_manager_chat::store::set_tell_next(pool, sid, Some(&msg)).await?;
            }
        }
        self.emit(&r);
        Ok(r)
    }

    /// 사용자 답·후속 지시.
    pub async fn reply(&self, run_id: &str, text: &str) -> AppResult<Run> {
        self.reply_with(run_id, text, &[]).await
    }

    pub async fn reply_with(&self, run_id: &str, text: &str, files: &[String]) -> AppResult<Run> {
        self.reply_meta(run_id, text, files, json!({})).await
    }

    /// `reply_with` + 메시지 meta (보낸 코멘트 묶음 등). `run` 은 항상 넣는다.
    pub async fn reply_meta(
        &self,
        run_id: &str,
        text: &str,
        files: &[String],
        mut meta: Value,
    ) -> AppResult<Run> {
        let pool = self.ctx.app_sqlite()?;
        let run = model::get(pool, run_id).await?;
        let sid = run
            .session_id
            .clone()
            .ok_or_else(|| AppError::conflict("the run has not started yet"))?;
        let task = tasks::get(pool, &run.task_id).await?;
        if !task.is_open() {
            return Err(AppError::forbidden("runs of a finished task are read-only"));
        }
        let r = if run.state == "working" || run.state == "planning" {
            run
        } else {
            let before = crate::follow::before(&self.ctx, &run, &task).await?;
            tasks::set_meta(pool, &task.id, "finish_ask", None).await?;
            model::patch(
                pool,
                &run.id,
                &json!({"nudges": 0, "pending_result": false, "before_reply": before}),
            )
            .await?;
            if matches!(tasks::status_of(&task), "backlog" | "todo" | "in_review") {
                tting_task_manager_app::finish::move_to(pool, &task.id, "in_progress").await?;
            }
            model::set_state(pool, &run.id, "working", None).await?
        };
        meta["run"] = json!(r.id);
        self.driver().send_with(&sid, text, meta, files).await?;
        self.emit(&r);
        Ok(r)
    }
}
