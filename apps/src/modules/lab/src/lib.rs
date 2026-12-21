//! 프롬프트/스킬 테스트 (`lab.*`): 역할 · 영역의 프롬프트나 스킬의 후보를 모델마다 네 번씩 돌려, 평균이 목표 점수에 가장 가까운 것을 찾는다.
//!
//! 답은 도구 없이 글로만 받고, 기대하는 답에 견주어 판정 모델이 점수를 매긴다.

mod bench;
mod schema;
mod store;
mod subject;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures::{StreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::AbortHandle;
use tting_task_manager_base::text::clip;
use tting_task_manager_base::time::today_kst;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_db::Store;
use tting_task_manager_model::{CleanModel, JsonModel, ModelCall, TextCall, TextModel};
use tting_task_manager_runtime::Ctx;
use tting_task_manager_server_kit::{NoArgs, Rpc, require_screen};

pub use bench::{Candidate, Case, Patch};

use bench::{Bench, Shot};
use store::Answer;
use subject::{Subject, TEST};

const SCOPE: &str = "lab";
const ANSWER_TIMEOUT: Duration = Duration::from_secs(300);
const JUDGE_TIMEOUT: Duration = Duration::from_secs(180);
/// 한꺼번에 부르는 모델 수. 여러 실험이 함께 나눠 쓴다.
const PARALLEL: usize = 4;
/// 모델 호출은 한 번 더 해 본다.
const TRIES: u32 = 2;
/// 잇달아 이만큼 실패하면(사용량이 다 찼거나 로그아웃) 나머지를 부르지 않는다.
const GIVE_UP: u32 = 4;
const OUTPUT_CHARS: usize = 40_000;
const REASON_CHARS: usize = 2_000;
const ERROR_CHARS: usize = 400;

/// 모델을 부르는 자리. 시험은 가짜를 끼운다.
pub struct Models {
    pub answer: Arc<dyn TextModel>,
    pub judge: Arc<dyn JsonModel>,
}

struct Job {
    no: u64,
    done: usize,
    total: usize,
    task: AbortHandle,
}

pub struct Lab {
    ctx: Arc<Ctx>,
    models: Models,
    jobs: Mutex<HashMap<String, Job>>,
    last_job: AtomicU64,
    permits: Semaphore,
}

static LABS: OnceLock<Mutex<Vec<(usize, Arc<Lab>)>>> = OnceLock::new();

pub fn lab(ctx: &Arc<Ctx>) -> Arc<Lab> {
    lab_with(
        ctx,
        Models {
            answer: Arc::new(CleanModel),
            judge: Arc::new(CleanModel),
        },
    )
}

/// 이미 있으면 그것을 돌려준다.
pub fn lab_with(ctx: &Arc<Ctx>, models: Models) -> Arc<Lab> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = LABS
        .get_or_init(Default::default)
        .lock()
        .expect("labs lock");
    if let Some((_, l)) = all.iter().find(|(k, _)| *k == key) {
        return l.clone();
    }
    let l = Arc::new(Lab {
        ctx: ctx.clone(),
        models,
        jobs: Mutex::default(),
        last_job: AtomicU64::default(),
        permits: Semaphore::new(PARALLEL),
    });
    all.push((key, l.clone()));
    l
}

/// 한 번 누른 실행이 할 일.
struct Order {
    shots: Vec<Shot>,
    /// 후보 id → 시스템 프롬프트
    systems: BTreeMap<String, String>,
    effort: String,
    /// 남겨 둘 점수. 처음부터 다시 돌리면 비어 있다.
    keep: BTreeSet<String>,
    /// 기본 문제는 화면 언어를, 기본 모델은 설정을 따르므로 점수가 생길 때 굳힌다.
    settled: Patch,
}

impl Order {
    fn new(ctx: &Ctx, subject: &Subject, bench: &Bench) -> AppResult<Self> {
        let all = bench.shots();
        if all.is_empty() {
            return Err(AppError::invalid("add a model and a test first"));
        }
        let mut systems = BTreeMap::new();
        for c in bench.candidates() {
            systems.insert(c.id.clone(), subject.system(ctx, &c.text)?);
        }
        let missing = bench.missing();
        let (shots, keep) = if missing.is_empty() {
            (all.to_vec(), BTreeSet::new())
        } else {
            (missing, all.iter().map(|s| s.mark.clone()).collect())
        };
        Ok(Self {
            shots,
            systems,
            effort: subject.effort(&ctx.config()),
            keep,
            settled: Patch {
                models: Some(bench.models.clone()),
                cases: Some(bench.cases.clone()),
                ..Default::default()
            },
        })
    }
}

/// 끝나거나 멈추거나 죽어도 「도는 중」을 거둔다.
struct Ending {
    lab: Arc<Lab>,
    id: String,
    no: u64,
}

impl Drop for Ending {
    fn drop(&mut self) {
        let mut jobs = self.lab.jobs.lock().expect("lab jobs lock");
        if jobs.get(&self.id).is_some_and(|j| j.no == self.no) {
            jobs.remove(&self.id);
        }
        drop(jobs);
        self.lab.ctx.events.changed(SCOPE);
    }
}

async fn retry<T, F: Future<Output = AppResult<T>>>(call: impl Fn() -> F) -> AppResult<T> {
    let mut tries = 1;
    loop {
        match call().await {
            Err(_) if tries < TRIES => tries += 1,
            done => return done,
        }
    }
}

impl Lab {
    fn db(&self) -> AppResult<&Store> {
        self.ctx.app_sqlite()
    }

    async fn open(&self, subject: Subject) -> AppResult<Bench> {
        let (saved, runs) = store::load(self.db()?, &subject.id()).await?;
        Bench::build(&self.ctx, subject, saved, runs)
    }

    async fn bench(&self, id: &str) -> AppResult<Bench> {
        self.open(Subject::find(&self.ctx, id).await?).await
    }

    pub async fn list(&self) -> AppResult<Value> {
        let mut items = Vec::new();
        for s in Subject::all(&self.ctx).await? {
            items.push(self.open(s).await?.summary());
        }
        Ok(json!({ "items": items }))
    }

    pub async fn get(&self, id: &str) -> AppResult<Value> {
        let running = {
            let jobs = self.jobs.lock().expect("lab jobs lock");
            jobs.get(id).map(|j| (j.done, j.total))
        };
        let bench = self.bench(id).await?;
        Ok(bench.view(running))
    }

    pub async fn save(&self, id: &str, patch: Patch) -> AppResult<Value> {
        let subject = Subject::find(&self.ctx, id).await?;
        let patch = patch.checked(&self.ctx, &subject)?;
        store::patch(self.db()?, id, patch).await?;
        self.ctx.events.changed(SCOPE);
        self.get(id).await
    }

    /// 후보의 글을 실제로 쓰게 한다. 쓰던 글은 후보로 남는다.
    pub async fn apply(&self, id: &str, candidate: &str) -> AppResult<Value> {
        let subject = Subject::find(&self.ctx, id).await?;
        let bench = self.open(subject.clone()).await?;
        let picked = bench.candidates().iter().find(|c| c.id == candidate);
        let picked = picked.ok_or_else(|| AppError::not_found(format!("candidate {candidate}")))?;
        if picked.text.trim() == subject.now {
            return self.get(id).await;
        }
        let day = [("day".to_string(), json!(today_kst().to_string()))];
        let name = self.ctx.t("lab.was", &day.into_iter().collect());
        let patch = Patch {
            candidates: Some(bench.keeping_current(name)),
            ..Default::default()
        };
        store::patch(self.db()?, id, patch).await?;
        subject.apply(&self.ctx, &picked.text).await?;
        self.ctx.events.changed(SCOPE);
        self.get(id).await
    }

    /// 답과 채점 까닭은 길어서 하나씩 따로 준다.
    pub async fn answer(&self, a: &AnswerArgs) -> AppResult<Value> {
        let bench = self.bench(&a.id).await?;
        let missing = || AppError::not_found("this answer (run it again)");
        let s = bench
            .shot(&a.candidate, &a.model, &a.case, a.turn)
            .ok_or_else(missing)?;
        let found = store::answer(self.db()?, &a.id, s).await?;
        Ok(serde_json::to_value(found.ok_or_else(missing)?)?)
    }

    /// 점수가 없는 자리만 돌린다. 모두 있으면 처음부터 다시 돌린다.
    pub async fn run(self: &Arc<Self>, id: &str) -> AppResult<Value> {
        let subject = Subject::find(&self.ctx, id).await?;
        let bench = self.open(subject.clone()).await?;
        let order = Order::new(&self.ctx, &subject, &bench)?;
        {
            let mut jobs = self.jobs.lock().expect("lab jobs lock");
            if !jobs.contains_key(id) {
                let no = self.last_job.fetch_add(1, Ordering::Relaxed) + 1;
                let ending = Ending {
                    lab: self.clone(),
                    id: id.to_string(),
                    no,
                };
                let total = order.shots.len();
                let task = tokio::spawn(async move {
                    if let Err(e) = ending.lab.clone().work(&ending, order).await {
                        tracing::warn!(error = %e, id = ending.id, "prompt experiment stopped");
                    }
                });
                let job = Job {
                    no,
                    done: 0,
                    total,
                    task: task.abort_handle(),
                };
                jobs.insert(id.to_string(), job);
            }
        }
        self.get(id).await
    }

    async fn work(&self, job: &Ending, order: Order) -> AppResult<()> {
        let db = self.db()?;
        store::patch(db, &job.id, order.settled.clone()).await?;
        store::keep_only(db, &job.id, order.keep.clone()).await?;
        self.ctx.events.changed(SCOPE);
        let failed_in_a_row = AtomicU32::default();
        stream::iter(&order.shots)
            .for_each_concurrent(PARALLEL, |shot| {
                let (order, failed) = (&order, &failed_in_a_row);
                async move {
                    let _permit = self.permits.acquire().await;
                    if failed.load(Ordering::Relaxed) >= GIVE_UP {
                        return;
                    }
                    let a = self.shoot(order, shot).await;
                    match a.error {
                        Some(_) => failed.fetch_add(1, Ordering::Relaxed),
                        None => failed.swap(0, Ordering::Relaxed),
                    };
                    let saved = store::put(db, &job.id, shot, a).await;
                    if let Err(e) = saved {
                        tracing::warn!(error = %e, "experiment answer not saved");
                    }
                    if let Some(j) = self.jobs.lock().expect("lab jobs lock").get_mut(&job.id)
                        && j.no == job.no
                    {
                        j.done += 1;
                    }
                    self.ctx.events.changed(SCOPE);
                }
            })
            .await;
        Ok(())
    }

    /// 답 하나를 받아 채점한다. 실패도 답으로 남겨 화면에 까닭을 보인다.
    async fn shoot(&self, order: &Order, shot: &Shot) -> Answer {
        let mut out = Answer::default();
        let failed = |e: AppError| Some(clip(&e.to_string(), ERROR_CHARS));
        let ask = || {
            self.models.answer.answer(TextCall {
                model: &shot.model,
                system: &order.systems[&shot.candidate.id],
                input: &shot.case.input,
                effort: &order.effort,
                timeout: ANSWER_TIMEOUT,
            })
        };
        match retry(ask).await {
            Ok(text) => out.output = clip(&text, OUTPUT_CHARS),
            Err(e) => {
                out.error = failed(e);
                return out;
            }
        }
        match retry(|| self.judge(shot, &out.output)).await {
            Ok((score, reason)) => (out.score, out.reason) = (Some(score), reason),
            Err(e) => out.error = failed(e),
        }
        out
    }

    async fn judge(&self, shot: &Shot, output: &str) -> AppResult<(i64, String)> {
        let system = self
            .ctx
            .skills
            .get()
            .require_section(TEST, "judge")?
            .to_string();
        let model = self.ctx.config().models.judge;
        let lang = self.ctx.lang();
        let input = format!(
            "<message>\n{}\n</message>\n\n<good_answer_has>\n{}\n</good_answer_has>\n\n<answer>\n{}\n</answer>",
            shot.case.input, shot.case.expect, output
        );
        let call = ModelCall {
            model: &model,
            system: &system,
            input: &input,
            schema: &schema::VERDICT,
            timeout: JUDGE_TIMEOUT,
            language: &lang,
        };
        let value = self.models.judge.run(call).await?.value;
        let score = value["score"]
            .as_f64()
            .ok_or_else(|| AppError::unavailable("the judge model returned no score"))?;
        let reason = value["reason"].as_str().unwrap_or_default().trim();
        Ok((
            (score.round() as i64).clamp(0, schema::SCORE_MAX),
            clip(reason, REASON_CHARS),
        ))
    }

    /// 받은 답과 점수는 남는다. 다시 실행하면 이어서 돈다.
    pub async fn stop(&self, id: &str) -> AppResult<Value> {
        let job = self.jobs.lock().expect("lab jobs lock").remove(id);
        if let Some(j) = job {
            j.task.abort();
            self.ctx.events.changed(SCOPE);
        }
        self.get(id).await
    }
}

#[derive(Deserialize)]
struct IdArgs {
    id: String,
}

#[derive(Deserialize)]
struct SaveArgs {
    id: String,
    #[serde(flatten)]
    patch: Patch,
}

#[derive(Deserialize)]
struct ApplyArgs {
    id: String,
    candidate: String,
}

#[derive(Deserialize)]
pub struct AnswerArgs {
    pub id: String,
    pub candidate: String,
    pub model: String,
    pub case: String,
    pub turn: u32,
}

/// 데스크톱이 부르는 `/agent/call` RPC. 모델 사용량이 드는 실행과 파일을 바꾸는 일은 화면에서 사람이 누를 때만 한다.
pub fn rpc(ctx: Arc<Ctx>) -> Rpc {
    let mut r = Rpc::new();
    r.handle(&ctx, "lab.list", |c, _: NoArgs| async move {
        lab(&c).list().await
    });
    r.handle(&ctx, "lab.get", |c, a: IdArgs| async move {
        lab(&c).get(&a.id).await
    });
    r.handle(&ctx, "lab.save", |c, a: SaveArgs| async move {
        lab(&c).save(&a.id, a.patch).await
    });
    r.handle(&ctx, "lab.answer", |c, a: AnswerArgs| async move {
        lab(&c).answer(&a).await
    });
    r.handle(&ctx, "lab.run", |c, a: IdArgs| async move {
        require_screen()?;
        lab(&c).run(&a.id).await
    });
    r.handle(&ctx, "lab.apply", |c, a: ApplyArgs| async move {
        require_screen()?;
        lab(&c).apply(&a.id, &a.candidate).await
    });
    r.handle(&ctx, "lab.stop", |c, a: IdArgs| async move {
        lab(&c).stop(&a.id).await
    });
    r
}
