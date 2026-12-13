//! Watch: 링크 원문의 체크섬 감시와 변화 요약.
//!
//! Watch 는 할 일 상태·외부 출력·Run 을 절대 바꾸지 않는다. 하는 일은 댓글(`items.kind='comment'`) 붙이기,
//! `task.meta.watch` 갱신, `notice` 이벤트뿐이다.

mod fetch;
mod normalize;
mod state;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_os_base::refs::{parse_ref, to_ref};
use tting_os_base::{AppError, AppResult, ids::new_id};
use tting_os_db::db_err;
use tting_os_db::sqlx::{self, FromRow, PgPool};
use tting_os_mcp::ToolRegistry;
use tting_os_runtime::Ctx;
use tting_os_server_kit::Rpc;

use fetch::Fetched;
use state::{Due, Event};

/// 연속 실패 상한 → 그 대상 끔.
pub const FAILURE_CAP: i32 = 5;
/// 하루 모델 호출 기본 상한 (config `watch.daily_model_cap`).
pub const DAILY_MODEL_CAP: i64 = 40;
/// 한 회차에 요약할 새 링크 수.
const LINKS_PER_CHECK: usize = 3;
const SKILL: &str = "batch/watch-digest";
/// 모델에 넘기는 원문·차이 최대 글자 수.
const MODEL_INPUT_CHARS: usize = 12_000;
/// 실패 사유로 남기는 최대 글자 수.
const ERROR_CHARS: usize = 300;
/// 원문 하나에서 기록하는 링크 수.
const LINKS_PER_SOURCE: usize = 50;
const TICK_BATCH: i64 = 50;
const JUDGE_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Watch {
    pub id: String,
    pub task_id: String,
    pub schedule: String,
    pub state: String,
    pub auto: bool,
    pub next_due: Option<DateTime<Utc>>,
    pub last_checked: Option<DateTime<Utc>>,
    pub last_skipped: Option<DateTime<Utc>>,
    pub last_changed: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct WatchRef {
    pub watch_id: String,
    pub url: String,
    pub kind: String,
    pub checksum: Option<String>,
    #[serde(skip)]
    pub content: Option<String>,
    pub failures: i32,
    pub enabled: bool,
}

const W_COLS: &str = "id, task_id, schedule, state, auto, next_due, last_checked, last_skipped, last_changed, last_error, created_at";

pub async fn get(pool: &PgPool, id: &str) -> AppResult<Watch> {
    sqlx::query_as::<_, Watch>(&format!("SELECT {W_COLS} FROM watches WHERE id = $1"))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| AppError::not_found(format!("watch {id}")))
}

pub async fn for_task(pool: &PgPool, task_id: &str) -> AppResult<Option<Watch>> {
    sqlx::query_as::<_, Watch>(&format!("SELECT {W_COLS} FROM watches WHERE task_id = $1"))
        .bind(task_id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)
}

pub async fn refs(pool: &PgPool, watch_id: &str) -> AppResult<Vec<WatchRef>> {
    sqlx::query_as::<_, WatchRef>("SELECT watch_id, url, kind, checksum, content, failures, enabled FROM watch_refs WHERE watch_id = $1 ORDER BY url")
        .bind(watch_id)
        .fetch_all(pool)
        .await
        .map_err(db_err)
}

pub async fn list(pool: &PgPool, state: Option<&str>) -> AppResult<Vec<Watch>> {
    if let Some(s) = state
        && !state::STATES.contains(&s)
    {
        return Err(AppError::invalid(format!("unknown status: {s}")));
    }
    sqlx::query_as::<_, Watch>(&format!(
        "SELECT {W_COLS} FROM watches WHERE ($1::text IS NULL AND state <> 'delete') OR state = $1 ORDER BY created_at DESC LIMIT 500"
    ))
    .bind(state)
    .fetch_all(pool)
    .await
    .map_err(db_err)
}

async fn set_state(pool: &PgPool, id: &str, s: &str) -> AppResult<()> {
    sqlx::query("UPDATE watches SET state = $2, next_due = CASE WHEN $2 = 'wait' THEN COALESCE(next_due, now()) ELSE next_due END WHERE id = $1")
        .bind(id)
        .bind(s)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

async fn add_ref(pool: &PgPool, watch_id: &str, url: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO watch_refs (watch_id, url, kind) VALUES ($1,$2,$3) ON CONFLICT (watch_id, url) DO UPDATE SET enabled = true, failures = 0")
        .bind(watch_id)
        .bind(url)
        .bind(fetch::kind_of(url))
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 사람이 켬 / 링크 추가 (AddWatch).
pub async fn add(pool: &PgPool, task_id: &str, url: Option<&str>) -> AppResult<Watch> {
    let task = tting_os_app::tasks::get(pool, task_id).await?;
    if let Some(u) = url
        && !(u.starts_with("http://") || u.starts_with("https://"))
    {
        return Err(AppError::invalid("only http(s) links can be watched"));
    }
    let w = match for_task(pool, task_id).await? {
        Some(w) => {
            let mut s = state::next(&w.state, Event::HumanOn)
                .unwrap_or(w.state.as_str())
                .to_string();
            if s == "wait" && !task.is_open() {
                s = "done".into();
            }
            set_state(pool, &w.id, &s).await?;
            w.id
        }
        None => {
            let id = new_id();
            let s = if !task.is_open() { "done" } else { "wait" };
            sqlx::query("INSERT INTO watches (id, task_id, state, auto, next_due) VALUES ($1,$2,$3,false,now()) ON CONFLICT (task_id) DO NOTHING")
                .bind(&id)
                .bind(task_id)
                .bind(s)
                .execute(pool)
                .await
                .map_err(db_err)?;
            for_task(pool, task_id).await?.map(|w| w.id).unwrap_or(id)
        }
    };
    let mut urls: Vec<String> = url.map(|u| vec![u.to_string()]).unwrap_or_default();
    if urls.is_empty() {
        urls = links_of(&task);
    }
    for u in urls {
        add_ref(pool, &w, &u).await?;
    }
    get(pool, &w).await
}

fn links_of(task: &tting_os_app::tasks::Item) -> Vec<String> {
    task.meta
        .get("links")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// 사람의 상태 변경 (`wait`·`pause`·`delete`).
pub async fn set(pool: &PgPool, task_id: &str, want: &str) -> AppResult<Watch> {
    let w = for_task(pool, task_id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("watch of {}", to_ref(task_id))))?;
    let ev = match (want, w.state.as_str()) {
        ("pause", _) => Event::Pause,
        ("delete", _) => Event::Delete,
        ("wait", "delete") => Event::HumanOn,
        ("wait", _) => Event::Resume,
        _ => {
            return Err(AppError::invalid(format!(
                "watch.set state must be wait · pause · delete: {want}"
            )));
        }
    };
    let next = state::next(&w.state, ev)
        .ok_or_else(|| AppError::conflict(format!("cannot change {} → {want}", w.state)))?;
    let task = tting_os_app::tasks::get(pool, task_id).await?;
    let next = if next == "wait" && !task.is_open() {
        "done"
    } else {
        next
    };
    set_state(pool, &w.id, next).await?;
    if next == "delete" {
        // 아직 안 본 알림은 거둬들인다.
        sqlx::query("DELETE FROM items WHERE kind = 'comment' AND source = 'watch' AND meta->>'task_id' = $1 AND COALESCE(meta->'watch'->>'seen','false') <> 'true'")
            .bind(task_id)
            .execute(pool)
            .await
            .map_err(db_err)?;
    }
    get(pool, &w.id).await
}

/// 외부/Run 경로로 닫히거나 다시 열린 할 일의 Watch 를 맞춘다. (바뀐 수)
pub async fn sync_watch_states(pool: &PgPool) -> AppResult<u64> {
    let closed = sqlx::query(
        "UPDATE watches w SET state = 'done' FROM items i
         WHERE i.id = w.task_id AND w.state IN ('wait','pause')
           AND (i.status IN ('done','canceled') OR i.invalid_at IS NOT NULL)",
    )
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    let reopened = sqlx::query(
        "UPDATE watches w SET state = 'wait', next_due = now() FROM items i
         WHERE i.id = w.task_id AND w.state = 'done'
           AND COALESCE(i.status,'') NOT IN ('done','canceled') AND i.invalid_at IS NULL",
    )
    .execute(pool)
    .await
    .map_err(db_err)?
    .rows_affected();
    Ok(closed + reopened)
}

/// `meta.links` 가 있는 열린 할 일에 자동 Watch. 지운(DELETE) Watch 는 표에 남아 있어 되살아나지 않는다.
pub async fn ensure_auto_watches(pool: &PgPool) -> AppResult<usize> {
    let rows: Vec<(String, Value)> = sqlx::query_as(
        "SELECT i.id, i.meta->'links' FROM items i
         WHERE i.kind = 'task' AND jsonb_typeof(i.meta->'links') = 'array' AND jsonb_array_length(i.meta->'links') > 0
           AND COALESCE(i.status,'') NOT IN ('done','canceled') AND i.invalid_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM watches w WHERE w.task_id = i.id)
         LIMIT 200",
    )
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut n = 0;
    for (task_id, links) in rows {
        let id = new_id();
        let r = sqlx::query("INSERT INTO watches (id, task_id, state, auto, next_due) VALUES ($1,$2,'wait',true,now()) ON CONFLICT (task_id) DO NOTHING")
            .bind(&id)
            .bind(&task_id)
            .execute(pool)
            .await
            .map_err(db_err)?;
        if r.rows_affected() == 0 {
            continue;
        }
        for u in links
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            add_ref(pool, &id, u).await?;
        }
        n += 1;
    }
    Ok(n)
}

#[derive(Debug, Clone)]
pub struct JudgeCall {
    pub system: String,
    pub input: String,
    pub schema: Value,
}

pub type JudgeFuture = Pin<Box<dyn Future<Output = AppResult<Value>> + Send>>;
/// 무도구 JSON 모델 (시험에서는 가짜를 넣는다).
pub type Judge = Arc<dyn Fn(JudgeCall) -> JudgeFuture + Send + Sync>;

pub fn model_judge(ctx: Arc<Ctx>) -> Judge {
    Arc::new(move |c: JudgeCall| {
        let ctx = ctx.clone();
        Box::pin(async move {
            let model = ctx.config().models.judge.clone();
            let out = tting_os_model::run_json(tting_os_model::ModelCall {
                model: &model,
                system: &c.system,
                input: &c.input,
                schema: &c.schema,
                timeout: JUDGE_TIMEOUT,
            })
            .await?;
            Ok(out.value)
        })
    })
}

/// 감시 판정에 필요한 것 묶음.
#[derive(Clone)]
pub struct Watcher {
    pub ctx: Arc<Ctx>,
    pub judge: Judge,
}

fn daily_cap(ctx: &Ctx) -> i64 {
    ctx.config()
        .section("watch")
        .and_then(|v| v.get("daily_model_cap"))
        .and_then(|v| v.as_i64())
        .unwrap_or(DAILY_MODEL_CAP)
}

async fn models_used_today(pool: &PgPool) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(CASE WHEN model_used THEN 1 ELSE 0 END),0)::bigint FROM watch_checks
         WHERE checked_at >= date_trunc('day', now() AT TIME ZONE 'Asia/Seoul') AT TIME ZONE 'Asia/Seoul'",
    )
    .fetch_one(pool)
    .await
    .map_err(db_err)?;
    Ok(n)
}

/// 한 회차 결과.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckReport {
    pub watch: String,
    pub changed: usize,
    pub comments: usize,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
    pub model_calls: usize,
}

impl Watcher {
    pub fn new(ctx: Arc<Ctx>) -> Self {
        let judge = model_judge(ctx.clone());
        Self { ctx, judge }
    }

    fn prompt(&self, key: &str, slots: &tting_os_skills::Slots) -> AppResult<(String, Value)> {
        let skills = self.ctx.skills.get();
        let system = skills.render(SKILL, key, slots)?;
        let schema: Value =
            serde_json::from_str(skills.require_section(SKILL, &format!("{key}.schema"))?)
                .map_err(|e| AppError::internal(format!("{SKILL} {key}.schema: {e}")))?;
        Ok((system, schema))
    }

    /// 1분 루프 한 번.
    pub async fn tick(&self) -> AppResult<usize> {
        let pool = self.ctx.app()?;
        sync_watch_states(pool).await?;
        ensure_auto_watches(pool).await?;
        let now = Utc::now();
        let rows = sqlx::query_as::<_, Watch>(&format!(
            "SELECT {W_COLS} FROM watches WHERE state = 'wait' AND (next_due IS NULL OR next_due <= $1) ORDER BY next_due NULLS FIRST LIMIT $2"
        ))
        .bind(now)
        .bind(TICK_BATCH)
        .fetch_all(pool)
        .await
        .map_err(db_err)?;
        let mut ran = 0;
        for w in rows {
            match state::due(w.next_due, now) {
                Due::Wait => {}
                Due::Skip => {
                    sqlx::query(
                        "UPDATE watches SET last_skipped = now(), next_due = $2 WHERE id = $1",
                    )
                    .bind(&w.id)
                    .bind(state::next_after(&w.schedule, now))
                    .execute(pool)
                    .await
                    .map_err(db_err)?;
                }
                Due::Run => {
                    if let Err(e) = self.check(&w.id).await {
                        tracing::warn!(watch = %w.id, error = %e, "watch check failed");
                    }
                    ran += 1;
                }
            }
        }
        Ok(ran)
    }

    /// Watch 하나를 지금 확인한다 (`watch.check_now`).
    pub async fn check(&self, watch_id: &str) -> AppResult<CheckReport> {
        let pool = self.ctx.app()?;
        let w = get(pool, watch_id).await?;
        let task = tting_os_app::tasks::get(pool, &w.task_id).await?;
        let title = task.title.clone().unwrap_or_default();
        let cap = daily_cap(&self.ctx);
        let mut used = models_used_today(pool).await?;
        let mut rep = CheckReport {
            watch: w.id.clone(),
            ..Default::default()
        };
        let mut model_used = false;
        let mut capped = false;

        for r in refs(pool, &w.id).await?.into_iter().filter(|r| r.enabled) {
            let fetched = fetch::fetch(&self.ctx, &r.kind, &r.url).await;
            let raw = match fetched {
                Ok(Fetched::Content(c)) => c,
                Ok(Fetched::Skip(why)) => {
                    rep.skipped.push(format!("{}: {why}", r.url));
                    continue;
                }
                Err(e) => {
                    let msg = tting_os_scrub::scrubbed_line(&e.to_string(), ERROR_CHARS);
                    let fails = r.failures + 1;
                    let off = fails >= FAILURE_CAP;
                    sqlx::query("UPDATE watch_refs SET failures = $3, enabled = $4 WHERE watch_id = $1 AND url = $2")
                        .bind(&w.id)
                        .bind(&r.url)
                        .bind(fails)
                        .bind(!off)
                        .execute(pool)
                        .await
                        .map_err(db_err)?;
                    if off {
                        self.ctx.events.emit(
                            "notice",
                            json!({"text": format!("감시 대상을 껐습니다 (연속 {fails}회 실패): {}", r.url), "level": "warn", "route": format!("/check?task={}", to_ref(&w.task_id))}),
                        );
                    }
                    rep.errors.push(format!("{}: {msg}", r.url));
                    continue;
                }
            };
            let norm = tting_os_scrub::scrub(&normalize::normalize(&r.kind, &raw));
            let sum = tting_os_base::hash::sha256_hex(&norm);
            let first = r.checksum.is_none();
            let changed = r.checksum.as_deref() != Some(sum.as_str());
            sqlx::query("UPDATE watch_refs SET checksum = $3, content = $4, failures = 0 WHERE watch_id = $1 AND url = $2")
                .bind(&w.id)
                .bind(&r.url)
                .bind(&sum)
                .bind(&norm)
                .execute(pool)
                .await
                .map_err(db_err)?;
            // 첫 회차는 기준선이라 링크를 기록만 하고 요약하지 않는다.
            let new_links = self.record_links(pool, &w.id, &r.url, &norm, first).await?;
            if first || !changed {
                continue;
            }
            rep.changed += 1;
            // 하루 모델 상한에 닿으면 체크섬만 갱신한다.
            if used >= cap {
                capped = true;
                continue;
            }
            let diff =
                normalize::line_diff(r.content.as_deref().unwrap_or(""), &norm, MODEL_INPUT_CHARS);
            let (system, schema) = self.prompt(
                "diff",
                &tting_os_skills::slots! {"title" => title.as_str(), "url" => r.url.as_str(), "kind" => r.kind.as_str()},
            )?;
            used += 1;
            rep.model_calls += 1;
            model_used = true;
            let v = (self.judge)(JudgeCall {
                system,
                input: diff,
                schema,
            })
            .await?;
            let summary = v["summary"].as_str().unwrap_or("").trim().to_string();
            if v["material"] == false || summary.is_empty() {
                continue;
            }
            self.comment(&w, &task, &r.url, &summary, None).await?;
            rep.comments += 1;

            for link in new_links.into_iter().take(LINKS_PER_CHECK) {
                if used >= cap {
                    capped = true;
                    break;
                }
                used += 1;
                rep.model_calls += 1;
                match self.summarize_link(&title, &link).await {
                    Ok(s) if !s.is_empty() => {
                        sqlx::query("UPDATE watch_links SET read_at = now(), summary = $3 WHERE watch_id = $1 AND url = $2")
                            .bind(&w.id)
                            .bind(&link)
                            .bind(&s)
                            .execute(pool)
                            .await
                            .map_err(db_err)?;
                        self.comment(&w, &task, &r.url, &s, Some(&link)).await?;
                        rep.comments += 1;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        sqlx::query("UPDATE watch_links SET read_at = now(), error = $3 WHERE watch_id = $1 AND url = $2")
                            .bind(&w.id)
                            .bind(&link)
                            .bind(tting_os_scrub::scrubbed_line(&e.to_string(), ERROR_CHARS))
                            .execute(pool)
                            .await
                            .map_err(db_err)?;
                    }
                }
            }
        }

        let now = Utc::now();
        let note = [
            (!rep.errors.is_empty()).then(|| rep.errors.join(" | ")),
            (!rep.skipped.is_empty()).then(|| format!("건너뜀: {}", rep.skipped.join(" | "))),
            capped.then(|| "하루 모델 상한 — 체크섬만 갱신".to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        sqlx::query(
            "UPDATE watches SET last_checked = $2, next_due = $3, last_error = $4,
               last_changed = CASE WHEN $5 THEN $2 ELSE last_changed END WHERE id = $1",
        )
        .bind(&w.id)
        .bind(now)
        .bind(state::next_after(&w.schedule, now))
        .bind((!rep.errors.is_empty()).then(|| rep.errors.join(" | ")))
        .bind(rep.changed > 0)
        .execute(pool)
        .await
        .map_err(db_err)?;
        sqlx::query(
            "INSERT INTO watch_checks (watch_id, changed, model_used, note) VALUES ($1,$2,$3,$4)",
        )
        .bind(&w.id)
        .bind(rep.changed > 0)
        .bind(model_used)
        .bind((!note.is_empty()).then_some(note))
        .execute(pool)
        .await
        .map_err(db_err)?;
        Ok(rep)
    }

    /// 원문에서 처음 보는 링크를 기록하고, 요약할 것(기준선이 아닐 때)을 돌려준다. 감시 목록에는 넣지 않는다.
    async fn record_links(
        &self,
        pool: &PgPool,
        watch_id: &str,
        own: &str,
        text: &str,
        baseline: bool,
    ) -> AppResult<Vec<String>> {
        let mut fresh = Vec::new();
        for link in tting_os_app::links::extract(text)
            .into_iter()
            .filter(|l| l != own)
            .take(LINKS_PER_SOURCE)
        {
            let r = sqlx::query(
                "INSERT INTO watch_links (watch_id, url, read_at) VALUES ($1,$2, CASE WHEN $3 THEN now() END) ON CONFLICT DO NOTHING",
            )
            .bind(watch_id)
            .bind(&link)
            .bind(baseline)
            .execute(pool)
            .await
            .map_err(db_err)?;
            if r.rows_affected() > 0 && !baseline {
                fresh.push(link);
            }
        }
        Ok(fresh)
    }

    async fn summarize_link(&self, title: &str, link: &str) -> AppResult<String> {
        let kind = fetch::kind_of(link);
        let text = match fetch::fetch(&self.ctx, kind, link).await? {
            Fetched::Content(c) => tting_os_scrub::scrub(&normalize::normalize(kind, &c)),
            Fetched::Skip(why) => return Err(AppError::unavailable(why)),
        };
        let input: String = text.chars().take(MODEL_INPUT_CHARS).collect();
        let (system, schema) = self.prompt(
            "link",
            &tting_os_skills::slots! {"title" => title, "url" => link},
        )?;
        let v = (self.judge)(JudgeCall {
            system,
            input,
            schema,
        })
        .await?;
        Ok(v["summary"].as_str().unwrap_or("").trim().to_string())
    }

    async fn comment(
        &self,
        w: &Watch,
        task: &tting_os_app::tasks::Item,
        url: &str,
        summary: &str,
        link: Option<&str>,
    ) -> AppResult<()> {
        let pool = self.ctx.app()?;
        let now = Utc::now();
        let watch_meta =
            json!({"watch_id": w.id, "url": url, "link": link, "checked_at": now, "seen": false});
        let title = match link {
            Some(l) => format!("새 링크 요약: {}", l.chars().take(80).collect::<String>()),
            None => "원문이 바뀌었습니다".to_string(),
        };
        tting_os_app::tasks::create(
            pool,
            tting_os_app::tasks::NewTask {
                title,
                body: Some(summary.to_string()),
                source: Some("watch".into()),
                url: Some(link.unwrap_or(url).to_string()),
                kind: Some("comment".into()),
                meta: Some(json!({"task_id": task.id, "watch": watch_meta})),
                ..Default::default()
            },
        )
        .await?;
        // 할 일 상태는 건드리지 않고 변화 요약만 meta.watch 에 남긴다.
        if link.is_none() {
            tting_os_app::tasks::set_meta(
                pool,
                &task.id,
                "watch",
                Some(
                    json!({"watch_id": w.id, "last_changed": now, "url": url, "summary": summary}),
                ),
            )
            .await?;
        }
        self.ctx.events.emit(
            "notice",
            json!({"text": format!("{} — {}", task.title.as_deref().unwrap_or(""), summary.lines().next().unwrap_or("")), "level": "info", "route": format!("/tasks/{}", to_ref(&task.id))}),
        );
        self.ctx.events.emit("changed", json!({"scope": "tasks"}));
        Ok(())
    }
}

#[derive(Deserialize)]
struct ListArgs {
    state: Option<String>,
}
#[derive(Deserialize)]
struct SetArgs {
    r#ref: String,
    state: String,
}
#[derive(Deserialize)]
struct AddArgs {
    r#ref: String,
    url: Option<String>,
}
#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

async fn with_detail(pool: &PgPool, w: Watch) -> AppResult<Value> {
    let rs = refs(pool, &w.id).await?;
    let task = tting_os_app::tasks::get(pool, &w.task_id)
        .await
        .ok()
        .map(|t| t.to_json());
    let mut v = serde_json::to_value(&w)?;
    if let Value::Object(m) = &mut v {
        m.insert("task".into(), task.unwrap_or(Value::Null));
        m.insert("refs".into(), serde_json::to_value(rs)?);
    }
    Ok(v)
}

/// Watch id 또는 할 일 참조로 Watch 를 찾아 지금 확인한다.
async fn check_now(ctx: Arc<Ctx>, key: &str) -> AppResult<CheckReport> {
    let pool = ctx.app()?;
    let id = match get(pool, key).await {
        Ok(w) => w.id,
        Err(_) => {
            let t = parse_ref(key)?;
            for_task(pool, &t)
                .await?
                .ok_or_else(|| AppError::not_found(format!("watch {key}")))?
                .id
        }
    };
    Watcher::new(ctx).check(&id).await
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "watch.list", |c, a: ListArgs| async move {
        let pool = c.app()?;
        let mut items = Vec::new();
        for w in list(pool, a.state.as_deref()).await? {
            items.push(with_detail(pool, w).await?);
        }
        Ok(json!({"items": items}))
    });
    r.handle(&ctx, "watch.set", |c, a: SetArgs| async move {
        let pool = c.app()?;
        let w = set(pool, &parse_ref(&a.r#ref)?, &a.state).await?;
        c.events.emit("changed", json!({"scope": "watch"}));
        with_detail(pool, w).await
    });
    r.handle(&ctx, "watch.add", |c, a: AddArgs| async move {
        let pool = c.app()?;
        let w = add(pool, &parse_ref(&a.r#ref)?, a.url.as_deref()).await?;
        c.events.emit("changed", json!({"scope": "watch"}));
        with_detail(pool, w).await
    });
    r.handle(&ctx, "watch.check_now", |c, a: IdArgs| async move {
        check_now(c, &a.id).await
    });
    r
}

/// 앱 MCP 도구 없음 (Watch 는 화면·루프로만 움직인다).
pub fn tools(_ctx: Arc<Ctx>, _reg: &mut ToolRegistry) -> AppResult<()> {
    Ok(())
}

/// 설정 `loops.watch` 간격(기본 1분) 루프.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let w = Arc::new(Watcher::new(ctx.clone()));
    tting_os_runtime::every_setting(ctx, "watch", move || {
        let w = w.clone();
        async move { w.tick().await.map(|_| ()) }
    });
}
