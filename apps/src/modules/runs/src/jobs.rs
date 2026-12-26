//! 예약 프롬프트 작업: 적어 둔 지시를 주기마다 모델로 돌리고 결과를 남긴다 (할 일 · Run 없이).
//! `tools = read` 면 tting-task-manager 읽기 도구(`/mcp/connect` 의 get_ · list_ · search_ 와 memory, 연결했으면 Slack)만 쓴다.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tting_task_manager_base::chat_models::{Engine, engine_of_model, split_effort};
use tting_task_manager_base::{AppError, AppResult, ids::new_id, text::clip};
use tting_task_manager_config::Config;
use tting_task_manager_db::rusqlite::{Row, params};
use tting_task_manager_db::{Json, Ms, RowExt, Store, all, exec, first, scalar};
use tting_task_manager_figma as figma;
use tting_task_manager_model::catalog;
use tting_task_manager_runtime::{Ctx, PluginServer};
use tting_task_manager_server_kit::NoticeLevel;
use tting_task_manager_slack as slack;

use crate::recur::{Action, Recur};

const TITLE_MAX: usize = 120;
const PROMPT_MAX: usize = 20_000;
const OUTPUT_MAX: usize = 60_000;
const RUN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const HISTORY_DEFAULT: i64 = 20;
const HISTORY_MAX: i64 = 100;
const KEEP_RUNS: i64 = 200;
const NOTICE_CHARS: usize = 80;
const SKILL: &str = "batch/prompt-job";

/// `tools = read` 일 때 허락하는 도구 (쓰기 도구는 목록에 없어 거절된다)
const READ_TOOLS: [&str; 24] = [
    "mcp__tting-task-manager__get_today",
    "mcp__tting-task-manager__list_tasks",
    "mcp__tting-task-manager__get_task",
    "mcp__tting-task-manager__search_all",
    "mcp__tting-task-manager__list_chats",
    "mcp__tting-task-manager__get_chat",
    "mcp__tting-task-manager__list_runs",
    "mcp__tting-task-manager__get_run",
    "mcp__tting-task-manager__list_notes",
    "mcp__tting-task-manager__get_note",
    "mcp__tting-task-manager__list_folders",
    "mcp__tting-task-manager__list_task_files",
    "mcp__tting-task-manager__list_mail",
    "mcp__tting-task-manager__list_automations",
    "mcp__tting-task-manager__list_task_intake",
    "mcp__tting-task-manager__list_notices",
    "mcp__tting-task-manager__get_work_summary",
    "mcp__tting-task-manager__list_pending_knowledge",
    "mcp__tting-task-manager__get_knowledge",
    "mcp__tting-task-manager__search_knowledge",
    "mcp__tting-task-manager__get_team_memory",
    "mcp__tting-task-manager__list_calendar_events",
    "mcp__tting-task-manager__list_outputs",
    "mcp__tting-task-manager-memory",
];

#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub recur: Recur,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub tools: String,
    pub notify: bool,
    pub enabled: bool,
    pub last_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobRun {
    pub id: String,
    pub job_id: String,
    pub state: String,
    pub origin: String,
    pub output: Option<String>,
    pub error: Option<String>,
    pub cost_usd: Option<f64>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

const JOB_COLS: &str =
    "id, title, prompt, recur, model, effort, tools, notify, enabled, last_at, created_at";
const RUN_COLS: &str =
    "id, job_id, state, origin, output, error, cost_usd, started_at, finished_at";

#[derive(Debug, Deserialize)]
pub struct SaveArgs {
    pub id: Option<String>,
    pub title: String,
    pub prompt: String,
    pub recur: Recur,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub tools: String,
    pub notify: bool,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct HistoryArgs {
    pub id: String,
    pub limit: Option<i64>,
}

impl Job {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            title: r.get("title")?,
            prompt: r.get("prompt")?,
            recur: r.json("recur")?,
            model: r.get("model")?,
            effort: r.get("effort")?,
            tools: r.get("tools")?,
            notify: r.get("notify")?,
            enabled: r.get("enabled")?,
            last_at: r.time_opt("last_at")?,
            created_at: r.time("created_at")?,
        })
    }

    fn baseline(&self) -> DateTime<Utc> {
        self.last_at.unwrap_or(self.created_at)
    }
}

impl JobRun {
    fn from_row(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Self> {
        Ok(Self {
            id: r.get("id")?,
            job_id: r.get("job_id")?,
            state: r.get("state")?,
            origin: r.get("origin")?,
            output: r.get("output")?,
            error: r.get("error")?,
            cost_usd: r.get("cost_usd")?,
            started_at: r.time("started_at")?,
            finished_at: r.time_opt("finished_at")?,
        })
    }
}

/// 화면 모양: 작업 + 다음 회차 + 마지막 회차
fn view(job: &Job, last: Option<&JobRun>) -> Value {
    let mut v = json!(job);
    v["model"] = json!(job.model.as_deref().map(catalog::resolve));
    v["next_at"] = json!(
        job.enabled
            .then(|| job.recur.next_after(job.baseline()))
            .flatten()
    );
    v["last"] = json!(last);
    v
}

pub async fn list(ctx: &Arc<Ctx>) -> AppResult<Vec<Value>> {
    let (jobs, lasts) = ctx
        .app_sqlite()?
        .read(|c| {
            let jobs = all(
                c,
                &format!("SELECT {JOB_COLS} FROM batch_jobs ORDER BY created_at"),
                [],
                Job::from_row,
            )?;
            let lasts = all(
                c,
                &format!(
                    "SELECT {RUN_COLS} FROM (SELECT *, row_number() OVER (PARTITION BY job_id ORDER BY started_at DESC, rowid DESC) AS n
                     FROM batch_job_runs) WHERE n = 1"
                ),
                [],
                JobRun::from_row,
            )?;
            Ok((jobs, lasts))
        })
        .await?;
    Ok(jobs
        .iter()
        .map(|j| view(j, lasts.iter().find(|r| r.job_id == j.id)))
        .collect())
}

async fn get(ctx: &Arc<Ctx>, id: &str) -> AppResult<Job> {
    let id = id.to_owned();
    ctx.app_sqlite()?
        .read(move |c| {
            first(
                c,
                &format!("SELECT {JOB_COLS} FROM batch_jobs WHERE id = ?1"),
                [&id],
                Job::from_row,
            )?
            .ok_or_else(|| AppError::not_found(format!("scheduled job {id}")))
        })
        .await
}

pub async fn save(ctx: &Arc<Ctx>, a: SaveArgs) -> AppResult<Value> {
    let title = a.title.trim();
    if title.is_empty() || title.chars().count() > TITLE_MAX {
        return Err(AppError::invalid(format!(
            "title must be 1–{TITLE_MAX} characters"
        )));
    }
    let prompt = a.prompt.trim();
    if prompt.is_empty() || prompt.chars().count() > PROMPT_MAX {
        return Err(AppError::invalid(format!(
            "prompt must be 1–{PROMPT_MAX} characters"
        )));
    }
    a.recur.validate()?;
    let model = a
        .model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    if let Some(m) = &model
        && !tting_task_manager_base::chat_models::is_valid_model_setting(m)
    {
        return Err(AppError::invalid(format!("invalid model: {m}")));
    }
    let effort = a
        .effort
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty());
    if let Some(e) = &effort
        && !tting_task_manager_config::EFFORTS.contains(&e.as_str())
    {
        return Err(AppError::invalid(format!("unknown effort: {e}")));
    }
    if !["none", "read"].contains(&a.tools.as_str()) {
        return Err(AppError::invalid("tools must be none or read"));
    }
    let args = (
        title.to_owned(),
        prompt.to_owned(),
        Json(a.recur),
        model,
        effort,
        a.tools,
        a.notify,
        a.enabled,
        Ms::now(),
    );
    let id = ctx
        .app_sqlite()?
        .write(move |tx| {
            let (title, prompt, recur, model, effort, tools, notify, enabled, now) = args;
            match a.id {
                Some(id) => {
                    let n = exec(
                        tx,
                        "UPDATE batch_jobs SET title=?2, prompt=?3, recur=?4, model=?5, effort=?6, tools=?7, notify=?8, enabled=?9,
                           last_at = CASE WHEN json(recur) = json(?4) THEN last_at ELSE ?10 END
                         WHERE id=?1",
                        params![id, title, prompt, recur, model, effort, tools, notify, enabled, now],
                    )?;
                    if n == 0 {
                        return Err(AppError::not_found(format!("scheduled job {id}")));
                    }
                    Ok(id)
                }
                None => {
                    let id = new_id();
                    exec(
                        tx,
                        "INSERT INTO batch_jobs (id, title, prompt, recur, model, effort, tools, notify, enabled, created_at)
                         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                        params![id, title, prompt, recur, model, effort, tools, notify, enabled, now],
                    )?;
                    Ok(id)
                }
            }
        })
        .await?;
    ctx.events.changed("jobs");
    let job = get(ctx, &id).await?;
    Ok(view(&job, last_run(ctx, &id).await?.as_ref()))
}

pub async fn delete(ctx: &Arc<Ctx>, id: &str) -> AppResult<()> {
    let id = id.to_owned();
    ctx.app_sqlite()?
        .write(move |tx| exec(tx, "DELETE FROM batch_jobs WHERE id = ?1", [&id]))
        .await?;
    ctx.events.changed("jobs");
    Ok(())
}

pub(crate) async fn mark_seen(ctx: &Arc<Ctx>, run: &str) -> AppResult<()> {
    let run = run.to_owned();
    ctx.app_sqlite()?
        .write(move |tx| {
            exec(
                tx,
                "UPDATE batch_job_runs SET seen_at = ?2 WHERE id = ?1",
                params![run, Ms::now()],
            )
        })
        .await?;
    ctx.events.changed("jobs");
    Ok(())
}

async fn last_run(ctx: &Arc<Ctx>, id: &str) -> AppResult<Option<JobRun>> {
    Ok(history(ctx, id, Some(1)).await?.into_iter().next())
}

pub async fn history(ctx: &Arc<Ctx>, id: &str, limit: Option<i64>) -> AppResult<Vec<JobRun>> {
    let args = (
        id.to_owned(),
        limit.unwrap_or(HISTORY_DEFAULT).clamp(1, HISTORY_MAX),
    );
    ctx.app_sqlite()?
        .read(move |c| {
            all(
                c,
                &format!(
                    "SELECT {RUN_COLS} FROM batch_job_runs WHERE job_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT ?2"
                ),
                args,
                JobRun::from_row,
            )
        })
        .await
}

/// 지금 한 번 돌린다 (기다리지 않고 회차를 돌려준다)
pub async fn run_now(ctx: &Arc<Ctx>, id: &str) -> AppResult<JobRun> {
    let job = get(ctx, id).await?;
    if running(ctx, id).await? {
        return Err(AppError::conflict(format!(
            "\"{}\" is already running",
            job.title
        )));
    }
    start(ctx, job, "manual").await
}

async fn running(ctx: &Arc<Ctx>, id: &str) -> AppResult<bool> {
    let id = id.to_owned();
    let n: i64 = ctx
        .app_sqlite()?
        .read(move |c| {
            scalar(
                c,
                "SELECT count(*) FROM batch_job_runs WHERE job_id = ?1 AND state = 'running'",
                [&id],
            )
        })
        .await?;
    Ok(n > 0)
}

async fn insert_run(
    ctx: &Arc<Ctx>,
    job: &str,
    state: &str,
    origin: &str,
    error: Option<&str>,
) -> AppResult<JobRun> {
    let args = (
        new_id(),
        job.to_owned(),
        state.to_owned(),
        origin.to_owned(),
        error.map(str::to_owned),
        Ms::now(),
    );
    ctx.app_sqlite()?
        .write(move |tx| {
            first(
                tx,
                &format!(
                    "INSERT INTO batch_job_runs (id, job_id, state, origin, error, started_at, finished_at)
                     VALUES (?1,?2,?3,?4,?5,?6, CASE WHEN ?3 = 'running' THEN NULL ELSE ?6 END) RETURNING {RUN_COLS}"
                ),
                args,
                JobRun::from_row,
            )?
            .ok_or_else(|| AppError::internal("insert returned no row"))
        })
        .await
}

async fn start(ctx: &Arc<Ctx>, job: Job, origin: &str) -> AppResult<JobRun> {
    let run = insert_run(ctx, &job.id, "running", origin, None).await?;
    ctx.events.changed("jobs");
    let (c, run_id) = (ctx.clone(), run.id.clone());
    tokio::spawn(async move {
        let result = tokio::time::timeout(RUN_TIMEOUT, execute(&c, &job))
            .await
            .unwrap_or_else(|_| {
                Err(AppError::unavailable(
                    "stopped: did not finish within 15 minutes",
                ))
            });
        if let Err(e) = finish(&c, &job, &run_id, result).await {
            tracing::warn!(job = %job.id, error = %e, "save scheduled job result failed");
        }
    });
    Ok(run)
}

async fn finish(
    ctx: &Arc<Ctx>,
    job: &Job,
    run_id: &str,
    result: AppResult<(String, f64)>,
) -> AppResult<()> {
    let (state, output, error, cost) = match result {
        Ok((text, cost)) => (
            "done",
            Some(clip(&tting_task_manager_scrub::scrub(&text), OUTPUT_MAX)),
            None,
            Some(cost),
        ),
        Err(e) => ("failed", None, Some(e.to_string()), None),
    };
    let args = (
        run_id.to_owned(),
        state,
        output,
        error.clone(),
        cost,
        Ms::now(),
        job.id.clone(),
    );
    ctx.app_sqlite()?
        .write(move |tx| {
            let (run_id, state, output, error, cost, now, job_id) = args;
            exec(
                tx,
                "UPDATE batch_job_runs SET state=?2, output=?3, error=?4, cost_usd=?5, finished_at=?6 WHERE id=?1",
                params![run_id, state, output, error, cost, now],
            )?;
            exec(
                tx,
                "DELETE FROM batch_job_runs WHERE job_id = ?1 AND id NOT IN
                   (SELECT id FROM batch_job_runs WHERE job_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT ?2)",
                params![job_id, KEEP_RUNS],
            )
        })
        .await?;
    ctx.events.changed("jobs");
    if job.notify || state == "failed" {
        let (level, key, vars) = match &error {
            None => (
                NoticeLevel::Ok,
                "server.notice.job_done",
                json!({"title": job.title}),
            ),
            Some(e) => (
                NoticeLevel::Error,
                "server.notice.job_failed",
                json!({"title": job.title, "error": clip(e, NOTICE_CHARS)}),
            ),
        };
        ctx.events.notice(
            level,
            key,
            vars,
            Some(json!({"screen": "trigger", "tab": "scheduler"})),
        );
    }
    Ok(())
}

async fn set_last(db: &Store, id: &str, now: DateTime<Utc>) -> AppResult<()> {
    let args = (id.to_owned(), Ms(now));
    db.write(move |tx| exec(tx, "UPDATE batch_jobs SET last_at = ?2 WHERE id = ?1", args))
        .await?;
    Ok(())
}

/// 1분마다: 때가 된 작업을 돌리고, 제때 못 돈 회차는 건너뜀으로 남긴다.
pub async fn tick(ctx: &Arc<Ctx>, now: DateTime<Utc>) -> AppResult<usize> {
    let pool = ctx.app_sqlite()?;
    // 서버가 다시 떠서 끊긴 회차
    let stale = Utc::now() - (RUN_TIMEOUT + Duration::from_secs(300));
    let jobs = pool
        .write(move |tx| {
            exec(
                tx,
                "UPDATE batch_job_runs SET state='failed', error='interrupted by a server restart', finished_at=?1
                 WHERE state='running' AND started_at < ?2",
                params![Ms::now(), Ms(stale)],
            )?;
            all(
                tx,
                &format!("SELECT {JOB_COLS} FROM batch_jobs WHERE enabled"),
                [],
                Job::from_row,
            )
        })
        .await?;
    let mut fired = 0;
    for job in jobs {
        let action = job.recur.decide(job.baseline(), now);
        if action == Action::Wait {
            continue;
        }
        set_last(pool, &job.id, now).await?;
        if action == Action::Skip {
            insert_run(
                ctx,
                &job.id,
                "skipped",
                "schedule",
                Some("skipped: missed its scheduled time"),
            )
            .await?;
            ctx.events.changed("jobs");
        } else if !running(ctx, &job.id).await? {
            start(ctx, job, "schedule").await?;
            fired += 1;
        }
    }
    Ok(fired)
}

fn rules(ctx: &Ctx, job: &Job) -> AppResult<String> {
    let skills = ctx.skills.get();
    let tools = skills.section(
        SKILL,
        if job.tools == "read" {
            "tools-read"
        } else {
            "tools-none"
        },
    );
    skills.render(
        SKILL,
        "rules",
        &tting_task_manager_skills::slots! {
            "today" => tting_task_manager_base::time::today_kst().to_string(),
            "language" => ctx.lang_label(),
            "tools" => tools.unwrap_or_default(),
        },
    )
}

/// 읽기 도구를 가진 MCP 서버의 설정과 허락할 도구 이름. Slack · Figma 는 연결했을 때만 더하고, 플러그인은 읽기 도구만 허락한다.
pub(crate) fn read_servers(
    cfg: &Config,
    tools: &[&str],
    plugins: &[PluginServer],
) -> (Value, Vec<String>) {
    let (app, mem) = (cfg.ports.app_url(), cfg.ports.memory_mcp_url());
    let mut servers = json!({
        "tting-task-manager": {"type": "http", "url": format!("{app}/mcp/connect")},
        "tting-task-manager-memory": {"type": "http", "url": mem},
    });
    let mut tools: Vec<String> = tools.iter().map(|t| t.to_string()).collect();
    let mut add = |name: &str, path: &str, read: &[&str]| {
        servers[name] = json!({"type": "http", "url": format!("{app}{path}")});
        tools.extend(read.iter().map(|t| format!("mcp__{name}__{t}")));
    };
    if slack::connected(cfg) {
        add(slack::MCP_NAME, slack::MCP_PATH, &slack::READ_TOOLS);
    }
    if figma::connected(cfg) {
        add(figma::MCP_NAME, figma::MCP_PATH, &figma::READ_TOOLS);
    }
    for p in plugins {
        let read = p.tools.iter().filter(|t| t.read_only);
        let read: Vec<&str> = read.map(|t| t.name.as_str()).collect();
        if !read.is_empty() {
            add(&p.server_name(), &p.path(), &read);
        }
    }
    (json!({"mcpServers": servers}), tools)
}

/// 모델을 한 번 돌려 (본문, 비용) 을 돌려준다
async fn execute(ctx: &Arc<Ctx>, job: &Job) -> AppResult<(String, f64)> {
    let cfg = ctx.config();
    let model = job
        .model
        .clone()
        .unwrap_or_else(|| cfg.models.batch.clone());
    let model = catalog::resolve(&model);
    let system = rules(ctx, job)?;
    if engine_of_model(&model) == Engine::Agy {
        // agy 는 도구를 끄고 글 하나만 받는다
        let out = tting_task_manager_model::run_json(tting_task_manager_model::ModelCall {
            model: &model,
            system: &system,
            input: &job.prompt,
            schema: &crate::schema::JOB_RESULT,
            timeout: RUN_TIMEOUT,
            language: "",
        })
        .await?;
        let text = out
            .value
            .get("result")
            .and_then(Value::as_str)
            .unwrap_or_default();
        return Ok((text.to_string(), out.cost_usd));
    }
    let dir = tempfile::tempdir().map_err(AppError::internal)?;
    let mut args: Vec<String> = vec![
        "-p".into(),
        "--output-format".into(),
        "json".into(),
        "--system-prompt".into(),
        system,
        "--strict-mcp-config".into(),
        "--tools".into(),
        String::new(),
        "--permission-prompts".into(),
        "none".into(),
    ];
    let (id, own) = split_effort(&model);
    let effort = job.effort.as_deref().or(own).unwrap_or_default();
    let model = tting_task_manager_model::claude_model_args(id, effort);
    args.extend(model.into_iter().map(String::from));
    if job.tools == "read" {
        let mcp = dir.path().join("mcp.json");
        let (servers, tools) = read_servers(&ctx.config(), &READ_TOOLS, &ctx.plugin_servers());
        std::fs::write(&mcp, servers.to_string()).map_err(AppError::internal)?;
        args.extend(["--mcp-config".into(), mcp.to_string_lossy().to_string()]);
        args.extend(["--allowedTools".into(), tools.join(",")]);
    }
    let mut cmd = tokio::process::Command::new(tting_task_manager_chat::cli_bin(
        tting_task_manager_base::chat_models::Engine::Claude,
    ));
    tting_task_manager_platform::prepare_tokio_command(&mut cmd);
    let mut child = cmd
        .args(&args)
        .current_dir(dir.path())
        .env(
            "PATH",
            tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref()),
        )
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| AppError::unavailable(format!("claude CLI failed to start: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(job.prompt.as_bytes())
            .await
            .map_err(AppError::internal)?;
    }
    let out = child.wait_with_output().await.map_err(AppError::internal)?;
    parse_result(&out.stdout, &out.stderr).map_err(|e| {
        if out.status.success() {
            return e;
        }
        let exit = tting_task_manager_platform::describe_exit(&out.status);
        AppError::unavailable(clip(&format!("claude CLI {exit}: {}", e.text()), 500))
    })
}

/// `--output-format json` 결과 한 덩어리 → (본문, 비용)
fn parse_result(stdout: &[u8], stderr: &[u8]) -> AppResult<(String, f64)> {
    let text = String::from_utf8_lossy(stdout);
    let v: Value = serde_json::from_str(text.trim()).map_err(|_| {
        let err = String::from_utf8_lossy(stderr);
        AppError::unavailable(clip(
            if err.trim().is_empty() {
                text.trim()
            } else {
                err.trim()
            },
            500,
        ))
    })?;
    let result = v
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if v.get("is_error").and_then(Value::as_bool) == Some(true) {
        return Err(AppError::unavailable(clip(&result, 500)));
    }
    Ok((
        result,
        v.get("total_cost_usd")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scheduled_job_gets_only_what_a_plugin_lets_it_read() {
        use tting_task_manager_runtime::{Ask, PluginTool};
        let tool = |name: &str, read_only| PluginTool {
            name: name.into(),
            read_only,
            ask: Ask::Never,
        };
        let server = |id: &str, tools| PluginServer {
            id: id.into(),
            version: "0.1.0".into(),
            name: id.into(),
            about: String::new(),
            tools,
        };
        let on = [
            server(
                "shop",
                vec![tool("shop_orders", true), tool("edit_shop_order", false)],
            ),
            server("write-only", vec![tool("edit_it", false)]),
        ];
        let (servers, tools) = read_servers(&Config::default(), &[], &on);
        let of = &servers["mcpServers"];
        let url = of["plugin-shop"]["url"].as_str().unwrap();
        assert!(url.ends_with("/mcp/plugins/shop"), "{url}");
        assert!(of["plugin-write-only"].is_null());
        let ours: Vec<_> = tools.iter().filter(|t| t.contains("plugin-")).collect();
        assert_eq!(ours, ["mcp__plugin-shop__shop_orders"]);
    }

    #[test]
    fn parses_cli_result_and_errors() {
        let ok = r##"{"type":"result","subtype":"success","is_error":false,"result":"# 오늘\n- a","total_cost_usd":0.02}"##;
        assert_eq!(
            parse_result(ok.as_bytes(), b"").unwrap(),
            ("# 오늘\n- a".to_string(), 0.02)
        );
        let bad = br#"{"type":"result","is_error":true,"result":"rate limited"}"#;
        assert!(
            parse_result(bad, b"")
                .unwrap_err()
                .to_string()
                .contains("rate limited")
        );
        assert!(
            parse_result(b"", b"boom")
                .unwrap_err()
                .to_string()
                .contains("boom")
        );
    }
}
