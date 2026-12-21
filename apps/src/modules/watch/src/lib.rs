//! Watch: 링크 원문의 체크섬 감시와 변화 요약.
//!
//! Watch 는 할 일 상태·외부 출력·Run 을 절대 바꾸지 않는다. 하는 일은 댓글(`items.kind='comment'`) 붙이기,
//! `task.meta.watch` 갱신, `notice` 이벤트뿐이다.

mod fetch;
mod model;
mod normalize;
mod schema;
mod state;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::refs::{parse_ref, to_ref};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult, ids::new_id};
use tting_task_manager_db::Store;
use tting_task_manager_model::{JsonModel, LiveModel, ModelCall};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoticeLevel, Rpc};

use fetch::Read;
pub use model::{Watch, WatchRef, for_task, get, refs, sync_watch_states};
use model::{add_ref, models_used_today, set_state};
use state::{Due, Event};

/// 연속 실패 상한 → 그 대상 끔.
pub const FAILURE_CAP: i64 = 5;

/// 계정 · 키 저장소 장애는 링크 탓이 아니라 실패 횟수에 넣지 않는다(쌓이면 멀쩡한 링크가 꺼진다).
fn is_link_fault(e: &AppError) -> bool {
    !e.key()
        .and_then(|k| k.strip_prefix("server.error."))
        .is_some_and(|k| k.starts_with("account_") || k.starts_with("keyring_"))
}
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
const JUDGE_TIMEOUT: Duration = Duration::from_secs(120);
/// `watch.check_now` 가 결과를 기다리는 시간. 넘으면 확인은 뒤에서 이어지고 끝날 때 `changed` 를 낸다.
const CHECK_WAIT: Duration = Duration::from_secs(20);

/// 사람이 켬 / 링크 추가 (AddWatch).
pub async fn add(pool: &Store, task_id: &str, url: Option<&str>) -> AppResult<Watch> {
    let task = tting_task_manager_app::tasks::get(pool, task_id).await?;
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
            model::insert(pool, &id, task_id, s, false).await?;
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

fn links_of(task: &tting_task_manager_app::tasks::Item) -> Vec<String> {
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
pub async fn set(pool: &Store, task_id: &str, want: &str) -> AppResult<Watch> {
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
    let task = tting_task_manager_app::tasks::get(pool, task_id).await?;
    let next = if next == "wait" && !task.is_open() {
        "done"
    } else {
        next
    };
    set_state(pool, &w.id, next).await?;
    if next == "delete" {
        tting_task_manager_app::tasks::delete_unseen_watch_comments(pool, task_id).await?;
    }
    get(pool, &w.id).await
}

/// 감시 판정에 필요한 것 묶음.
pub struct Watcher {
    ctx: Arc<Ctx>,
    model: Arc<dyn JsonModel>,
    running: Arc<Mutex<HashSet<String>>>,
}

static WATCHERS: OnceLock<Mutex<Vec<(usize, Arc<Watcher>)>>> = OnceLock::new();

/// Ctx 하나에 Watcher 하나. 루프와 `watch.check_now` 가 같은 진행 표를 봐야 같은 Watch 를 겹쳐 확인하지 않는다.
pub fn watcher(ctx: &Arc<Ctx>) -> Arc<Watcher> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = WATCHERS
        .get_or_init(Default::default)
        .lock()
        .expect("watchers lock");
    if let Some((_, w)) = all.iter().find(|(k, _)| *k == key) {
        return w.clone();
    }
    let w = Arc::new(Watcher::with_model(ctx.clone(), Arc::new(LiveModel)));
    all.push((key, w.clone()));
    w
}

struct Claim {
    running: Arc<Mutex<HashSet<String>>>,
    id: String,
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.running
            .lock()
            .expect("watch running lock")
            .remove(&self.id);
    }
}

fn daily_cap(ctx: &Ctx) -> i64 {
    ctx.config()
        .watch
        .daily_model_cap
        .unwrap_or(DAILY_MODEL_CAP)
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
    pub fn with_model(ctx: Arc<Ctx>, model: Arc<dyn JsonModel>) -> Self {
        Self {
            ctx,
            model,
            running: Default::default(),
        }
    }

    fn claim(&self, id: &str) -> Option<Claim> {
        let fresh = self
            .running
            .lock()
            .expect("watch running lock")
            .insert(id.to_string());
        fresh.then(|| Claim {
            running: self.running.clone(),
            id: id.to_string(),
        })
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.running
            .lock()
            .expect("watch running lock")
            .contains(id)
    }

    async fn judge(&self, system: &str, input: &str, schema: &Value) -> AppResult<Value> {
        let model = self.ctx.config().models.judge;
        let lang = self.ctx.lang();
        let call = ModelCall {
            model: &model,
            system,
            input,
            schema,
            timeout: JUDGE_TIMEOUT,
            language: &lang,
        };
        Ok(self.model.run(call).await?.value)
    }

    fn prompt(&self, key: &str, slots: &tting_task_manager_skills::Slots) -> AppResult<String> {
        self.ctx.skills.get().render(SKILL, key, slots)
    }

    /// 1분 루프 한 번.
    pub async fn tick(&self) -> AppResult<usize> {
        let pool = self.ctx.app_sqlite()?;
        sync_watch_states(pool).await?;
        model::ensure_auto_watches(pool).await?;
        let now = Utc::now();
        let rows = model::due(pool, now, TICK_BATCH).await?;
        let mut ran = 0;
        for w in rows {
            match state::due(w.next_due, now) {
                Due::Wait => {}
                Due::Skip => {
                    model::skip(pool, &w.id, state::next_after(&w.schedule, now)).await?;
                }
                Due::Run => match self.check(&w.id).await {
                    Ok(_) => ran += 1,
                    Err(e) if e.code() == "conflict" => {
                        tracing::debug!(watch = %w.id, "watch check already running");
                    }
                    Err(e) => {
                        tracing::warn!(watch = %w.id, error = %e, "watch check failed");
                        ran += 1;
                    }
                },
            }
        }
        Ok(ran)
    }

    /// Watch 하나를 지금 확인한다. 같은 Watch 를 이미 확인 중이면 `conflict`.
    pub async fn check(&self, watch_id: &str) -> AppResult<CheckReport> {
        let _claim = self.claim(watch_id).ok_or_else(|| {
            AppError::conflict(format!("watch {watch_id} is already being checked"))
        })?;
        let pool = self.ctx.app_sqlite()?;
        let w = get(pool, watch_id).await?;
        let task = tting_task_manager_app::tasks::get(pool, &w.task_id).await?;
        let title = task.title.clone().unwrap_or_default();
        let cap = daily_cap(&self.ctx);
        let mut used = models_used_today(pool).await?;
        let mut rep = CheckReport {
            watch: w.id.clone(),
            ..Default::default()
        };
        let mut model_used = false;
        let mut capped = false;

        for mut r in refs(pool, &w.id).await?.into_iter().filter(|r| r.enabled) {
            let kind = fetch::kind_of(&r.url);
            if r.kind != kind {
                model::set_ref_kind(pool, &w.id, &r.url, kind).await?;
                r.kind = kind.to_string();
                r.checksum = None;
                r.content = None;
            }
            let fetched = fetch::fetch(&self.ctx, &r.kind, &r.url).await;
            let raw = match fetched {
                Ok(Read::Content(c)) => c,
                Ok(Read::Skip(why)) => {
                    rep.skipped.push(format!("{}: {why}", r.url));
                    continue;
                }
                Err(e) => {
                    let msg = tting_task_manager_scrub::scrubbed_line(&e.to_string(), ERROR_CHARS);
                    if !is_link_fault(&e) {
                        rep.errors.push(format!("{}: {msg}", r.url));
                        continue;
                    }
                    let fails = r.failures + 1;
                    let off = fails >= FAILURE_CAP;
                    model::set_ref_failures(pool, &w.id, &r.url, fails, !off).await?;
                    if off {
                        self.ctx.events.notice(
                            NoticeLevel::Warn,
                            "server.notice.watch_ref_disabled",
                            json!({"failures": fails, "url": r.url}),
                            Some(json!({"screen": "trigger"})),
                        );
                    }
                    rep.errors.push(format!("{}: {msg}", r.url));
                    continue;
                }
            };
            let norm = tting_task_manager_scrub::scrub(&normalize::normalize(&r.kind, &raw));
            let sum = tting_task_manager_base::hash::sha256_hex(&norm);
            let first = r.checksum.is_none();
            let changed = r.checksum.as_deref() != Some(sum.as_str());
            model::set_ref_content(pool, &w.id, &r.url, &sum, &norm).await?;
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
            let system = self.prompt(
                "diff",
                &tting_task_manager_skills::slots! {"title" => title.as_str(), "url" => r.url.as_str(), "kind" => r.kind.as_str()},
            )?;
            used += 1;
            rep.model_calls += 1;
            model_used = true;
            let v = self.judge(&system, &diff, &schema::DIFF).await?;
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
                        model::link_read(pool, &w.id, &link, Ok(&s)).await?;
                        self.comment(&w, &task, &r.url, &s, Some(&link)).await?;
                        rep.comments += 1;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let msg =
                            tting_task_manager_scrub::scrubbed_line(&e.to_string(), ERROR_CHARS);
                        model::link_read(pool, &w.id, &link, Err(&msg)).await?;
                    }
                }
            }
        }

        let now = Utc::now();
        let note = [
            (!rep.errors.is_empty()).then(|| rep.errors.join(" | ")),
            (!rep.skipped.is_empty()).then(|| format!("skipped: {}", rep.skipped.join(" | "))),
            capped.then(|| "daily model cap reached, checksums only".to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let error = (!rep.errors.is_empty()).then(|| rep.errors.join(" | "));
        let next_due = state::next_after(&w.schedule, now);
        model::checked(pool, &w.id, now, next_due, error, rep.changed > 0).await?;
        let note = (!note.is_empty()).then_some(note);
        model::insert_check(pool, &w.id, rep.changed > 0, model_used, note).await?;
        Ok(rep)
    }

    /// 원문에서 처음 보는 링크를 기록하고, 요약할 것(기준선이 아닐 때)을 돌려준다. 감시 목록에는 넣지 않는다.
    async fn record_links(
        &self,
        pool: &Store,
        watch_id: &str,
        own: &str,
        text: &str,
        baseline: bool,
    ) -> AppResult<Vec<String>> {
        let mut fresh = Vec::new();
        for link in tting_task_manager_app::links::extract(text)
            .into_iter()
            .filter(|l| l != own)
            .take(LINKS_PER_SOURCE)
        {
            if model::insert_link(pool, watch_id, &link, baseline).await? && !baseline {
                fresh.push(link);
            }
        }
        Ok(fresh)
    }

    async fn summarize_link(&self, title: &str, link: &str) -> AppResult<String> {
        let kind = fetch::kind_of(link);
        let text = match fetch::fetch(&self.ctx, kind, link).await? {
            Read::Content(c) => tting_task_manager_scrub::scrub(&normalize::normalize(kind, &c)),
            Read::Skip(why) => return Err(AppError::unavailable(why)),
        };
        let input = clip(&text, MODEL_INPUT_CHARS);
        let system = self.prompt(
            "link",
            &tting_task_manager_skills::slots! {"title" => title, "url" => link},
        )?;
        let v = self.judge(&system, &input, &schema::LINK).await?;
        Ok(v["summary"].as_str().unwrap_or("").trim().to_string())
    }

    async fn comment(
        &self,
        w: &Watch,
        task: &tting_task_manager_app::tasks::Item,
        url: &str,
        summary: &str,
        link: Option<&str>,
    ) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        let now = Utc::now();
        let watch_meta =
            json!({"watch_id": w.id, "url": url, "link": link, "checked_at": now, "seen": false});
        let title = match link {
            Some(l) => format!("새 링크 요약: {}", clip(l, 80)),
            None => "원문이 바뀌었습니다".to_string(),
        };
        tting_task_manager_app::tasks::create(
            pool,
            tting_task_manager_app::tasks::NewTask {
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
            tting_task_manager_app::tasks::set_meta(
                pool,
                &task.id,
                "watch",
                Some(
                    json!({"watch_id": w.id, "last_changed": now, "url": url, "summary": summary}),
                ),
            )
            .await?;
        }
        self.ctx.events.notice(
            NoticeLevel::Info,
            "server.notice.watch_changed",
            json!({"title": task.title.as_deref().unwrap_or(""), "summary": summary.lines().next().unwrap_or("")}),
            Some(json!({"screen": "rooms", "task": to_ref(&task.id)})),
        );
        self.ctx.events.changed("tasks");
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

/// 지켜보기마다 할 일 · 링크를 붙인 것 (`watch.list`).
pub async fn list(pool: &Store, state: Option<&str>) -> AppResult<Vec<Value>> {
    let mut items = Vec::new();
    for w in model::list(pool, state).await? {
        items.push(with_detail(pool, w).await?);
    }
    Ok(items)
}

async fn with_detail(pool: &Store, w: Watch) -> AppResult<Value> {
    let rs = refs(pool, &w.id).await?;
    let task = match tting_task_manager_app::tasks::get(pool, &w.task_id).await {
        Ok(t) => Some(t.to_json()),
        Err(AppError::NotFound(_)) => None,
        Err(e) => return Err(e),
    };
    let mut v = serde_json::to_value(&w)?;
    if let Value::Object(m) = &mut v {
        m.insert("task".into(), task.unwrap_or(Value::Null));
        m.insert("refs".into(), serde_json::to_value(rs)?);
    }
    Ok(v)
}

/// `check_now` 가 기다리는 시간 안에 끝나지 않았거나 이미 확인 중일 때의 답.
#[derive(Serialize)]
struct Running {
    watch: String,
    running: bool,
}

/// Watch id 또는 할 일 참조로 Watch 를 찾아 확인한다. 확인은 RPC 와 떨어져 돌아, 호출이 끊겨도 끝까지 간다.
async fn check_now(ctx: Arc<Ctx>, key: &str) -> AppResult<Value> {
    let pool = ctx.app_sqlite()?;
    let id = match get(pool, key).await {
        Ok(w) => w.id,
        Err(AppError::NotFound(_)) => {
            let t = parse_ref(key)?;
            for_task(pool, &t)
                .await?
                .ok_or_else(|| AppError::not_found(format!("watch {key}")))?
                .id
        }
        Err(e) => return Err(e),
    };
    let w = watcher(&ctx);
    let running = || {
        serde_json::to_value(Running {
            watch: id.clone(),
            running: true,
        })
        .map_err(AppError::internal)
    };
    if w.is_running(&id) {
        return running();
    }
    let job = {
        let (w, id, ctx) = (w.clone(), id.clone(), ctx.clone());
        tokio::spawn(async move {
            let r = w.check(&id).await;
            match &r {
                Err(e) if e.code() == "conflict" => return r,
                Err(e) => tracing::warn!(watch = %id, error = %e, "watch check failed"),
                Ok(_) => {}
            }
            ctx.events.changed("watch");
            r
        })
    };
    match tokio::time::timeout(CHECK_WAIT, job).await {
        Ok(joined) => match joined.map_err(AppError::internal)? {
            Ok(rep) => serde_json::to_value(rep).map_err(AppError::internal),
            Err(e) if e.code() == "conflict" => running(),
            Err(e) => Err(e),
        },
        Err(_) => running(),
    }
}

/// 데스크톱이 부르는 `/agent/call` RPC.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "watch.list", |c, a: ListArgs| async move {
        Ok(json!({"items": list(c.app_sqlite()?, a.state.as_deref()).await?}))
    });
    r.handle(&ctx, "watch.set", |c, a: SetArgs| async move {
        let pool = c.app_sqlite()?;
        let w = set(pool, &parse_ref(&a.r#ref)?, &a.state).await?;
        c.events.changed("watch");
        with_detail(pool, w).await
    });
    r.handle(&ctx, "watch.add", |c, a: AddArgs| async move {
        let pool = c.app_sqlite()?;
        let w = add(pool, &parse_ref(&a.r#ref)?, a.url.as_deref()).await?;
        c.events.changed("watch");
        with_detail(pool, w).await
    });
    r.handle(&ctx, "watch.check_now", |c, a: IdArgs| async move {
        check_now(c, &a.id).await
    });
    r
}

/// 설정 `loops.watch` 간격(기본 1분) 루프.
pub fn spawn_loops(ctx: Arc<Ctx>) {
    let w = watcher(&ctx);
    tting_task_manager_runtime::every_setting(ctx, "watch", move || {
        let w = w.clone();
        async move { w.tick().await.map(|_| ()) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_and_keyring_errors_are_not_link_faults() {
        let keyring = AppError::unavailable("x")
            .with_key("server.error.keyring_timed_out", Default::default());
        let account = AppError::unavailable("x")
            .with_key("server.error.account_needs_reauth", Default::default());
        assert!(!is_link_fault(&keyring));
        assert!(!is_link_fault(&account));
        assert!(is_link_fault(&AppError::unavailable("web HTTP 500")));
    }
}
