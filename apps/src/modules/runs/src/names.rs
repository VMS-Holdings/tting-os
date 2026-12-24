//! Run 이름: 하는 일을 짧은 말로 지어 탭과 머리에서 A · B · C 대신 보인다. 만들 때와 목표를 고쳤을 때 뒤에서 모델로 짓는다.
//! 짓지 못하면 그대로 둔다: 화면은 지난 이름이나 A · B · C 를 쓴다.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::rusqlite::params;
use tting_task_manager_db::{Store, all, exec};
use tting_task_manager_model::{ModelCall, catalog};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_scrub::scrub;
use tting_task_manager_server_kit::ServerEvent;

use crate::model::touched;
use crate::schema::RUN_NAME;

const SKILL: &str = "batch/run-name";
const TIMEOUT: Duration = Duration::from_secs(90);
const BOOT_WAIT: Duration = Duration::from_secs(3);
const GOAL_MAX: usize = 4_000;
const AT_ONCE: usize = 3;

/// 이름의 최대 글자 수. 한 글자가 한 음절 · 한 낱말인 언어는 짧게 잡는다.
pub fn max_chars(lang: &str) -> usize {
    match lang {
        "ko" | "ja" | "zh-Hans" => 10,
        _ => 24,
    }
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    pub goal: String,
    pub task: String,
    pub others: Vec<String>,
}

/// 모델을 부르는 자리. 시험은 가짜를 끼운다.
#[async_trait]
pub trait Namer: Send + Sync {
    /// `too_long`: 앞서 지은 이름이 `max` 를 넘었다.
    async fn name(
        &self,
        ctx: &Arc<Ctx>,
        job: &Job,
        max: usize,
        too_long: Option<&str>,
    ) -> AppResult<String>;
}

pub struct LiveNamer;

#[async_trait]
impl Namer for LiveNamer {
    async fn name(
        &self,
        ctx: &Arc<Ctx>,
        job: &Job,
        max: usize,
        too_long: Option<&str>,
    ) -> AppResult<String> {
        let model = catalog::resolve(&ctx.config().models.batch);
        let system = ctx.skills.get().render(
            SKILL,
            "system",
            &tting_task_manager_skills::slots! {
                "language" => ctx.lang_label(),
                "max" => max.to_string(),
            },
        )?;
        let mut input = json!({"goal": clip(&job.goal, GOAL_MAX), "task": job.task, "others": job.others, "write_in": ctx.lang_label()});
        if let Some(name) = too_long {
            input["too_long"] = json!(name);
        }
        let out = tting_task_manager_model::run_json(ModelCall {
            model: &model,
            system: &system,
            input: &input.to_string(),
            schema: &RUN_NAME,
            timeout: TIMEOUT,
            language: "",
        })
        .await?;
        Ok(out.value["name"].as_str().unwrap_or_default().to_string())
    }
}

async fn due(db: &Store) -> AppResult<Vec<Job>> {
    db.read(|c| {
        let mut jobs = all(
            c,
            "SELECT r.id, r.note, i.title, r.task_id FROM runs r JOIN items i ON i.id = r.task_id
             WHERE r.name_due = 1 AND r.deleted_at IS NULL AND trim(COALESCE(r.note, '')) <> ''
             ORDER BY r.started_at LIMIT 20",
            [],
            |r| {
                Ok((
                    Job {
                        id: r.get(0)?,
                        goal: r.get(1)?,
                        task: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        others: vec![],
                    },
                    r.get::<_, String>(3)?,
                ))
            },
        )?;
        for (job, task) in &mut jobs {
            job.others = all(
                c,
                "SELECT name FROM runs WHERE task_id = ?1 AND id <> ?2 AND deleted_at IS NULL AND name IS NOT NULL",
                [task.as_str(), job.id.as_str()],
                |r| r.get(0),
            )?;
        }
        Ok(jobs.into_iter().map(|(job, _)| job).collect())
    })
    .await
}

/// 목표의 언어를 따라 썼다: 앱 언어에 없는 한글 · 가나가 있다.
fn foreign(lang: &str, name: &str) -> bool {
    let has = |from: char, to: char| name.chars().any(|c| (from..=to).contains(&c));
    (lang != "ko" && has('가', '힣')) || (lang != "ja" && has('ぁ', 'ヺ'))
}

async fn ask(ctx: &Arc<Ctx>, namer: &dyn Namer, job: &Job) -> AppResult<String> {
    let lang = ctx.lang();
    let max = max_chars(&lang);
    let tidy = |s: String| {
        let quotes = |c: char| matches!(c, '"' | '\'' | '`' | '“' | '”' | '「' | '」' | '.' | '。');
        scrub(
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .trim_matches(quotes),
        )
    };
    let mut name = tidy(namer.name(ctx, job, max, None).await?);
    let long = (name.chars().count() > max).then(|| name.clone());
    if long.is_some() || foreign(&lang, &name) {
        name = tidy(namer.name(ctx, job, max, long.as_deref()).await?);
    }
    if name.is_empty() {
        return Err(AppError::unavailable("the model returned no name"));
    }
    Ok(clip_line(&name, max))
}

/// 짓는 사이 목표가 또 바뀌었으면 적지 않고 다시 짓게 둔다.
async fn one(ctx: &Arc<Ctx>, namer: &dyn Namer, job: Job) -> AppResult<()> {
    let name = match ask(ctx, namer, &job).await {
        Ok(n) => Some(n),
        Err(e) => {
            tracing::warn!(run = %job.id, error = %e, "name run failed");
            None
        }
    };
    ctx.app_sqlite()?
        .write(move |tx| {
            exec(
                tx,
                "UPDATE runs SET name = COALESCE(?2, name), name_due = 0 WHERE id = ?1 AND note = ?3",
                params![job.id, name, job.goal],
            )?;
            touched(tx, &job.id)
        })
        .await?;
    ctx.events.changed("runs");
    Ok(())
}

/// 이름을 기다리는 Run 이 없을 때까지 짓고 그 수를 돌려준다. 목표가 비지 않은 것만 센다.
pub async fn drain(ctx: &Arc<Ctx>, namer: &Arc<dyn Namer>) -> AppResult<usize> {
    let mut n = 0;
    loop {
        let jobs = due(ctx.app_sqlite()?).await?;
        if jobs.is_empty() {
            return Ok(n);
        }
        let mut set = tokio::task::JoinSet::new();
        // 같은 할 일의 이름이 겹치지 않게, 한 번에 도는 것은 할 일마다 하나다
        let mut tasks: Vec<String> = vec![];
        for job in jobs {
            if set.len() < AT_ONCE && !tasks.contains(&job.task) {
                tasks.push(job.task.clone());
                let (c, t) = (ctx.clone(), namer.clone());
                set.spawn(async move { one(&c, t.as_ref(), job).await });
            }
        }
        while let Some(end) = set.join_next().await {
            end.map_err(AppError::internal)??;
            n += 1;
        }
    }
}

/// Run 이 생기거나 바뀔 때까지 기다린다. 버스가 닫히면 `false`.
async fn woken(rx: &mut Receiver<ServerEvent>) -> bool {
    loop {
        match rx.recv().await {
            Ok(e) if e.kind == "run" => return true,
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => return true,
            Err(RecvError::Closed) => return false,
        }
    }
}

pub(crate) fn spawn(ctx: Arc<Ctx>) {
    if tting_task_manager_runtime::loops_disabled() {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(BOOT_WAIT).await;
        let mut rx = ctx.events.subscribe();
        let namer: Arc<dyn Namer> = Arc::new(LiveNamer);
        loop {
            if let Err(e) = drain(&ctx, &namer).await {
                tracing::warn!(error = %e, "save run names failed");
            }
            if !woken(&mut rx).await {
                return;
            }
        }
    });
}
