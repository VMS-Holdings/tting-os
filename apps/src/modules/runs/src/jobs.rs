//! 예약 프롬프트 작업: 적어 둔 지시를 주기마다 모델로 돌리고 결과를 남긴다 (할 일 · Run 없이).
//! `tools = read` 면 tting-os 읽기 도구(`/mcp/connect` 의 get_ · list_ · search_ 와 memory)만 쓴다.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tting_os_base::chat_models::{Engine, engine_of_model};
use tting_os_base::{AppError, AppResult, ids::new_id, text::clip};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, types::Json};
use tting_os_runtime::Ctx;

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
const READ_TOOLS: [&str; 9] = [
    "mcp__tting-os__get_today",
    "mcp__tting-os__list_tasks",
    "mcp__tting-os__get_task",
    "mcp__tting-os__search_all",
    "mcp__tting-os__list_chats",
    "mcp__tting-os__get_chat",
    "mcp__tting-os__list_runs",
    "mcp__tting-os__get_run",
    "mcp__tting-os-memory",
];

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Job {
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub recur: Json<Recur>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub tools: String,
    pub notify: bool,
    pub enabled: bool,
    pub last_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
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
    fn baseline(&self) -> DateTime<Utc> {
        self.last_at.unwrap_or(self.created_at)
    }
}

/// 화면 모양: 작업 + 다음 회차 + 마지막 회차
fn view(job: &Job, last: Option<&JobRun>) -> Value {
    let mut v = json!(job);
    v["recur"] = json!(job.recur.0);
    v["next_at"] = json!(
        job.enabled
            .then(|| job.recur.0.next_after(job.baseline()))
            .flatten()
    );
    v["last"] = json!(last);
    v
}

pub async fn list(ctx: &Arc<Ctx>) -> AppResult<Vec<Value>> {
    let pool = ctx.app()?;
    let jobs = sqlx::query_as::<_, Job>(&format!(
        "SELECT {JOB_COLS} FROM batch_jobs ORDER BY created_at"
    ))
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let lasts = sqlx::query_as::<_, JobRun>(&format!(
        "SELECT DISTINCT ON (job_id) {RUN_COLS} FROM batch_job_runs ORDER BY job_id, started_at DESC"
    ))
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    Ok(jobs
        .iter()
        .map(|j| view(j, lasts.iter().find(|r| r.job_id == j.id)))
        .collect())
}

async fn get(ctx: &Arc<Ctx>, id: &str) -> AppResult<Job> {
    sqlx::query_as::<_, Job>(&format!("SELECT {JOB_COLS} FROM batch_jobs WHERE id = $1"))
        .bind(id)
        .fetch_optional(ctx.app()?)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found(format!("scheduled job {id}")))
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
        && !tting_os_base::chat_models::is_valid_model_setting(m)
    {
        return Err(AppError::invalid(format!("invalid model: {m}")));
    }
    let effort = a
        .effort
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty());
    if let Some(e) = &effort
        && !tting_os_config::EFFORTS.contains(&e.as_str())
    {
        return Err(AppError::invalid(format!("unknown effort: {e}")));
    }
    if !["none", "read"].contains(&a.tools.as_str()) {
        return Err(AppError::invalid("tools must be none or read"));
    }
    let pool = ctx.app()?;
    let id = match a.id {
        Some(id) => {
            let n = sqlx::query(
                "UPDATE batch_jobs SET title=$2, prompt=$3, recur=$4, model=$5, effort=$6, tools=$7, notify=$8, enabled=$9,
                   last_at = CASE WHEN recur = $4 THEN last_at ELSE now() END
                 WHERE id=$1",
            )
            .bind(&id)
            .bind(title)
            .bind(prompt)
            .bind(Json(&a.recur))
            .bind(&model)
            .bind(&effort)
            .bind(&a.tools)
            .bind(a.notify)
            .bind(a.enabled)
            .execute(pool)
            .await
            .map_err(db_err)?;
            if n.rows_affected() == 0 {
                return Err(AppError::not_found(format!("scheduled job {id}")));
            }
            id
        }
        None => {
            let id = new_id();
            sqlx::query(
                "INSERT INTO batch_jobs (id, title, prompt, recur, model, effort, tools, notify, enabled, created_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, now())",
            )
            .bind(&id)
            .bind(title)
            .bind(prompt)
            .bind(Json(&a.recur))
            .bind(&model)
            .bind(&effort)
            .bind(&a.tools)
            .bind(a.notify)
            .bind(a.enabled)
            .execute(pool)
            .await
            .map_err(db_err)?;
            id
        }
    };
    ctx.events.emit("changed", json!({"scope": "jobs"}));
    let job = get(ctx, &id).await?;
    Ok(view(&job, last_run(ctx, &id).await?.as_ref()))
}

pub async fn delete(ctx: &Arc<Ctx>, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM batch_jobs WHERE id = $1")
        .bind(id)
        .execute(ctx.app()?)
        .await
        .map_err(db_err)?;
    ctx.events.emit("changed", json!({"scope": "jobs"}));
    Ok(())
}

async fn last_run(ctx: &Arc<Ctx>, id: &str) -> AppResult<Option<JobRun>> {
    Ok(history(ctx, id, Some(1)).await?.into_iter().next())
}

pub async fn history(ctx: &Arc<Ctx>, id: &str, limit: Option<i64>) -> AppResult<Vec<JobRun>> {
    sqlx::query_as::<_, JobRun>(&format!(
        "SELECT {RUN_COLS} FROM batch_job_runs WHERE job_id = $1 ORDER BY started_at DESC LIMIT $2"
    ))
    .bind(id)
    .bind(limit.unwrap_or(HISTORY_DEFAULT).clamp(1, HISTORY_MAX))
    .fetch_all(ctx.app()?)
    .await
    .map_err(db_err)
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
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM batch_job_runs WHERE job_id = $1 AND state = 'running'",
    )
    .bind(id)
    .fetch_one(ctx.app()?)
    .await
    .map_err(db_err)?;
    Ok(n > 0)
}

async fn insert_run(
    ctx: &Arc<Ctx>,
    job: &str,
    state: &str,
    origin: &str,
    error: Option<&str>,
) -> AppResult<JobRun> {
    sqlx::query_as::<_, JobRun>(&format!(
        "INSERT INTO batch_job_runs (id, job_id, state, origin, error, started_at, finished_at)
         VALUES ($1,$2,$3,$4,$5, now(), CASE WHEN $3 = 'running' THEN NULL ELSE now() END) RETURNING {RUN_COLS}"
    ))
    .bind(new_id())
    .bind(job)
    .bind(state)
    .bind(origin)
    .bind(error)
    .fetch_one(ctx.app()?)
    .await
    .map_err(db_err)
}

async fn start(ctx: &Arc<Ctx>, job: Job, origin: &str) -> AppResult<JobRun> {
    let run = insert_run(ctx, &job.id, "running", origin, None).await?;
    ctx.events.emit("changed", json!({"scope": "jobs"}));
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
            tracing::warn!(job = %job.id, error = %e, "예약 작업 결과 저장 실패");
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
    let pool = ctx.app()?;
    let (state, output, error, cost) = match result {
        Ok((text, cost)) => (
            "done",
            Some(clip(&tting_os_scrub::scrub(&text), OUTPUT_MAX)),
            None,
            Some(cost),
        ),
        Err(e) => ("failed", None, Some(e.to_string()), None),
    };
    sqlx::query(
        "UPDATE batch_job_runs SET state=$2, output=$3, error=$4, cost_usd=$5, finished_at=now() WHERE id=$1",
    )
    .bind(run_id)
    .bind(state)
    .bind(&output)
    .bind(&error)
    .bind(cost)
    .execute(pool)
    .await
    .map_err(db_err)?;
    sqlx::query(
        "DELETE FROM batch_job_runs WHERE job_id = $1 AND id NOT IN
           (SELECT id FROM batch_job_runs WHERE job_id = $1 ORDER BY started_at DESC LIMIT $2)",
    )
    .bind(&job.id)
    .bind(KEEP_RUNS)
    .execute(pool)
    .await
    .map_err(db_err)?;
    ctx.events.emit("changed", json!({"scope": "jobs"}));
    if job.notify || state == "failed" {
        let text = match (&output, &error) {
            (Some(o), _) => format!(
                "예약 작업 「{}」: {}",
                job.title,
                clip(o.trim(), NOTICE_CHARS)
            ),
            (_, Some(e)) => format!(
                "예약 작업 「{}」 실패: {}",
                job.title,
                clip(e, NOTICE_CHARS)
            ),
            _ => format!("예약 작업 「{}」", job.title),
        };
        let level = if state == "done" { "info" } else { "error" };
        ctx.events.emit(
            "notice",
            json!({"text": text, "level": level, "route": {"screen": "settings", "tab": "batch"}}),
        );
    }
    Ok(())
}

/// 1분마다: 때가 된 작업을 돌리고, 제때 못 돈 회차는 건너뜀으로 남긴다.
pub async fn tick(ctx: &Arc<Ctx>, now: DateTime<Utc>) -> AppResult<usize> {
    let pool = ctx.app()?;
    // 서버가 다시 떠서 끊긴 회차
    sqlx::query(
        "UPDATE batch_job_runs SET state='failed', error='서버가 다시 시작돼 끊김', finished_at=now()
         WHERE state='running' AND started_at < now() - make_interval(secs => $1)",
    )
    .bind((RUN_TIMEOUT + Duration::from_secs(300)).as_secs_f64())
    .execute(pool)
    .await
    .map_err(db_err)?;
    let jobs =
        sqlx::query_as::<_, Job>(&format!("SELECT {JOB_COLS} FROM batch_jobs WHERE enabled"))
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    let mut fired = 0;
    for job in jobs {
        let action = job.recur.0.decide(job.baseline(), now);
        if action == Action::Wait {
            continue;
        }
        sqlx::query("UPDATE batch_jobs SET last_at = $2 WHERE id = $1")
            .bind(&job.id)
            .bind(now)
            .execute(pool)
            .await
            .map_err(db_err)?;
        if action == Action::Skip {
            insert_run(
                ctx,
                &job.id,
                "skipped",
                "schedule",
                Some("제때 돌지 못해 건너뜀"),
            )
            .await?;
            ctx.events.emit("changed", json!({"scope": "jobs"}));
        } else if !running(ctx, &job.id).await? {
            start(ctx, job, "schedule").await?;
            fired += 1;
        }
    }
    Ok(fired)
}

fn rules(ctx: &Ctx, job: &Job) -> AppResult<String> {
    let cfg = ctx.config();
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
        &tting_os_skills::slots! {
            "today" => tting_os_base::time::today_kst().to_string(),
            "language" => cfg.language(),
            "tools" => tools.unwrap_or_default(),
        },
    )
}

/// 모델을 한 번 돌려 (본문, 비용) 을 돌려준다
async fn execute(ctx: &Arc<Ctx>, job: &Job) -> AppResult<(String, f64)> {
    let cfg = ctx.config();
    let model = job
        .model
        .clone()
        .unwrap_or_else(|| cfg.models.batch.clone());
    let system = rules(ctx, job)?;
    if engine_of_model(&model) == Engine::Agy {
        // agy 는 도구를 끄고 글 하나만 받는다
        let schema = json!({"type": "object", "properties": {"result": {"type": "string"}}, "required": ["result"]});
        let out = tting_os_model::run_json(tting_os_model::ModelCall {
            model: &model,
            system: &system,
            input: &job.prompt,
            schema: &schema,
            timeout: RUN_TIMEOUT,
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
        "--model".into(),
        model,
        "--system-prompt".into(),
        system,
        "--strict-mcp-config".into(),
        "--tools".into(),
        String::new(),
        "--permission-prompts".into(),
        "none".into(),
    ];
    if let Some(e) = job.effort.as_ref().filter(|e| !e.is_empty()) {
        args.extend(["--effort".into(), e.clone()]);
    }
    if job.tools == "read" {
        let mcp = dir.path().join("mcp.json");
        let app = tting_os_base::ports::app_base_url();
        let mem = tting_os_base::ports::memory_base_url();
        std::fs::write(
            &mcp,
            json!({"mcpServers": {
                "tting-os": {"type": "http", "url": format!("{app}/mcp/connect")},
                "tting-os-memory": {"type": "http", "url": format!("{mem}/mcp")},
            }})
            .to_string(),
        )
        .map_err(AppError::internal)?;
        args.extend(["--mcp-config".into(), mcp.to_string_lossy().to_string()]);
        args.extend(["--allowedTools".into(), READ_TOOLS.join(",")]);
    }
    // 대화 엔진과 같은 덮어쓰기 (시험 · 다른 설치 경로)
    let bin = std::env::var("TTING_OS_CLAUDE_BIN")
        .ok()
        .filter(|p| !p.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| tting_os_model::resolve_cli_bin("claude"));
    let mut cmd = tokio::process::Command::new(bin);
    tting_os_platform::prepare_tokio_command(&mut cmd);
    let mut child = cmd
        .args(&args)
        .current_dir(dir.path())
        .env(
            "PATH",
            tting_os_model::with_user_path(std::env::var("PATH").ok().as_deref()),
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
    parse_result(&out.stdout, &out.stderr)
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
