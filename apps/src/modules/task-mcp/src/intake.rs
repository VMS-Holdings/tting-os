//! 받은 것이 할 일인지 정하기(`task_intake`). 배정된 일은 여기를 지나지 않는다.
//! AI 가 판정하고 애매한 것은 사용자가 정한다. 사용자가 정한 것은 AI 가 바꾸지 않으며 다음 판정의 본보기가 된다.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_app::tasks::{self, Item};
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::ids::new_id;
use tting_task_manager_base::text::{clip, clip_line};
use tting_task_manager_base::{AppError, AppResult, refs};
use tting_task_manager_collect::work::Work;
use tting_task_manager_db::rusqlite::{Connection, Row, Transaction, params};
use tting_task_manager_db::{Json, Ms, all, exec, first};
use tting_task_manager_model::{JsonModel, ModelCall};
use tting_task_manager_runtime::Ctx;

use crate::schema::VERDICTS;
use crate::sync::{self, Place, Round};

const SKILL: &str = "batch/task-intake";
const JUDGE_TIMEOUT: Duration = Duration::from_secs(180);
const BATCH: usize = 20;
/// 한 회차에 판정하는 수. 나머지는 다음 회차에 이어서 한다.
const ROUND_MAX: usize = 60;
const EXAMPLES_MAX: usize = 20;
const LIST_MAX: usize = 200;
const TEXT_CHARS: usize = 20_000;
const INPUT_CHARS: usize = 1_500;
const EXAMPLE_CHARS: usize = 300;
const LINE_CHARS: usize = 200;
/// 원본에 안 보인 지 이만큼 지나면 지운다.
const KEEP_DAYS: i64 = 30;

const COLS: &str =
    "id, work, hash, verdict, decided_by, reason, received_at, source, account, source_id";

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub id: String,
    pub work: Work,
    hash: String,
    verdict: String,
    by: Option<String>,
    reason: Option<String>,
    received_at: DateTime<Utc>,
    source: String,
    pub account: String,
    source_id: String,
}

fn entry(r: &Row<'_>) -> tting_task_manager_db::rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        work: r.get::<_, Json<Work>>(1)?.0,
        hash: r.get(2)?,
        verdict: r.get(3)?,
        by: r.get(4)?,
        reason: r.get(5)?,
        received_at: r.get::<_, Ms>(6)?.0,
        source: r.get(7)?,
        account: r.get(8)?,
        source_id: r.get(9)?,
    })
}

/// 화면에 보이는 한 줄.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub id: String,
    pub account: String,
    pub source: String,
    pub title: String,
    pub text: Option<String>,
    /// 받은 내 계정 (워크스페이스와 사람)
    pub owner: Option<String>,
    pub from: Option<String>,
    pub url: Option<String>,
    pub origin: Option<Value>,
    pub verdict: String,
    /// `ai` · `me` · `thread`(같은 대화의 할 일에 댓글로 붙음) · `digest`(변경을 모은 알림이라 판정하지 않음)
    pub by: Option<String>,
    pub reason: Option<String>,
    pub at: DateTime<Utc>,
    pub task: Option<String>,
}

impl Entry {
    fn shown(self, task: Option<Item>) -> Shown {
        Shown {
            id: self.id,
            account: self.account,
            source: self.source,
            title: self.work.title,
            text: self.work.body,
            owner: None,
            from: self.work.from,
            url: self.work.url,
            origin: self.work.origin,
            verdict: self.verdict,
            by: self
                .by
                .or_else(|| self.work.digest.then(|| "digest".into())),
            reason: self.reason,
            at: self.work.updated_at.unwrap_or(self.received_at),
            task: task.map(|t| refs::to_ref(&t.id)),
        }
    }
}

fn by_source(c: &Connection, source: &str, id: &str) -> AppResult<Option<Entry>> {
    first(
        c,
        &format!("SELECT {COLS} FROM task_intake WHERE source = ?1 AND source_id = ?2"),
        [source, id],
        entry,
    )
}

fn decided(
    tx: &Transaction<'_>,
    id: &str,
    verdict: &str,
    by: &str,
    reason: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<()> {
    exec(
        tx,
        "UPDATE task_intake SET verdict = ?2, decided_by = ?3, reason = ?4, decided_at = ?5 WHERE id = ?1",
        params![id, verdict, by, reason, Ms(now)],
    )?;
    Ok(())
}

/// 할 일인지 모르는 것을 받아 둔다. 이미 할 일이면 그 할 일을 따라가는 쪽에서 다룬다.
pub(crate) fn receive(
    tx: &Transaction<'_>,
    p: &Place,
    found: Vec<Work>,
    now: DateTime<Utc>,
) -> AppResult<()> {
    for mut w in found {
        let old = by_source(tx, &p.source, &w.id)?;
        if let Some(e) = &old {
            let sql = "UPDATE task_intake SET seen_at = ?2 WHERE id = ?1";
            exec(tx, sql, params![e.id, Ms(now)])?;
        }
        if w.status_only || !sync::is_open(&w.status) {
            continue;
        }
        w.title = clip_line(&tting_task_manager_scrub::scrub(&w.title), LINE_CHARS);
        w.body = w
            .body
            .map(|b| tting_task_manager_scrub::scrub(&clip(&b, TEXT_CHARS)));
        w.comments = vec![];
        // 제목은 보강이 나중에 다듬기도 해서 본문으로 가른다
        let hash = sha256_hex(w.body.as_deref().unwrap_or(&w.title));
        match old {
            Some(e) if e.hash == hash => {
                w.title = e.work.title;
                w.due = w.due.or(e.work.due);
                let sql = "UPDATE task_intake SET work = ?2 WHERE id = ?1";
                exec(tx, sql, params![e.id, Json(&w)])?;
            }
            // 내용이 바뀌었으면 다시 판정한다
            Some(e) if e.by.as_deref() != Some("me") => {
                exec(
                    tx,
                    "UPDATE task_intake SET work = ?2, hash = ?3, verdict = 'pending', decided_by = NULL, reason = NULL, received_at = ?4 WHERE id = ?1",
                    params![e.id, Json(&w), hash, Ms(now)],
                )?;
            }
            Some(_) => {}
            None => {
                let id = new_id();
                let verdict = if w.digest { "not_task" } else { "pending" };
                exec(
                    tx,
                    "INSERT INTO task_intake (id, source, source_id, account, work, hash, verdict, received_at, seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                    params![
                        id,
                        p.source,
                        w.id,
                        p.account,
                        Json(&w),
                        hash,
                        verdict,
                        Ms(now)
                    ],
                )?;
                if sync::open_in_thread(tx, &p.source, w.thread.as_deref())? {
                    decided(tx, &id, "not_task", "thread", None, now)?;
                }
            }
        }
    }
    exec(
        tx,
        "UPDATE task_intake SET verdict = 'not_task', decided_by = 'me', reason = NULL, decided_at = ?2
         WHERE account = ?1 AND verdict = 'task'
           AND EXISTS (SELECT 1 FROM task_tombstones t
                       WHERE t.source = task_intake.source AND t.source_id = task_intake.source_id AND t.reason = 'deleted')",
        params![p.account, Ms(now)],
    )?;
    exec(
        tx,
        "DELETE FROM task_intake WHERE account = ?1 AND seen_at < ?2",
        params![p.account, Ms(now - chrono::Duration::days(KEEP_DAYS))],
    )?;
    Ok(())
}

/// 없어진 연결에서 받은 것을 지운다.
pub(crate) fn prune(tx: &Transaction<'_>, accounts: &[String]) -> AppResult<()> {
    exec(
        tx,
        "DELETE FROM task_intake WHERE account NOT IN (SELECT value FROM json_each(?1))",
        [Json(accounts)],
    )?;
    Ok(())
}

/// 배정된 일이 된 것은 더 판정하지 않는다.
pub(crate) fn forget(tx: &Transaction<'_>, source: &str, id: &str) -> AppResult<()> {
    exec(
        tx,
        "DELETE FROM task_intake WHERE source = ?1 AND source_id = ?2",
        [source, id],
    )?;
    Ok(())
}

/// 사용자가 기준을 고치면 AI 가 할 일이 아니라고 했거나 애매해하던 것을 다시 판정한다.
pub(crate) fn judge_again(tx: &Transaction<'_>, account: &str) -> AppResult<()> {
    exec(
        tx,
        "UPDATE task_intake SET verdict = 'pending', decided_by = NULL, reason = NULL
         WHERE account = ?1 AND decided_by = 'ai' AND verdict IN ('not_task', 'unsure')",
        [account],
    )?;
    Ok(())
}

fn of_verdict(c: &Connection, account: &str, filter: &str, limit: usize) -> AppResult<Vec<Entry>> {
    all(
        c,
        &format!("SELECT {COLS} FROM task_intake WHERE account = ?1 AND {filter} LIMIT {limit}"),
        [account],
        entry,
    )
}

#[derive(Debug, Deserialize)]
struct Answer {
    i: usize,
    verdict: String,
    reason: String,
    title: Option<String>,
    due: Option<String>,
}

fn brief(w: &Work, chars: usize) -> Value {
    json!({
        "from": w.from, "title": w.title, "at": w.updated_at,
        "text": w.body.as_deref().map(|b| clip(b, chars)),
    })
}

/// 아직 판정하지 않은 것을 모델에 묻고 결과를 적는다. 모델을 못 쓰면 그대로 두고 다음 회차에 다시 묻는다.
pub(crate) async fn judge(
    ctx: &Arc<Ctx>,
    model: &dyn JsonModel,
    p: &Arc<Place>,
    criteria: Option<&str>,
) -> AppResult<Round> {
    let db = ctx.app_sqlite()?;
    let account = p.account.clone();
    let (pending, decided) = db
        .read(move |c| {
            let pending = "verdict = 'pending' ORDER BY received_at, rowid";
            let mine = "decided_by = 'me' ORDER BY decided_at DESC";
            Ok((
                of_verdict(c, &account, pending, ROUND_MAX)?,
                of_verdict(c, &account, mine, EXAMPLES_MAX)?,
            ))
        })
        .await?;
    let mut round = Round::default();
    if pending.is_empty() {
        return Ok(round);
    }
    let cfg = ctx.config();
    let me = cfg.me().map(|m| m.name.clone().unwrap_or(m.handle.clone()));
    let system = ctx.skills.get().render(
        SKILL,
        "system",
        &tting_task_manager_skills::slots! {
            "me" => me.unwrap_or_else(|| "the user".into()),
            "today" => tting_task_manager_base::time::today_kst().to_string(),
            "criteria" => criteria.map(str::to_string),
        },
    )?;
    let decided: Vec<Value> = decided
        .iter()
        .map(|e| {
            let mut v = brief(&e.work, EXAMPLE_CHARS);
            v["verdict"] = json!(e.verdict);
            v
        })
        .collect();
    let lang = ctx.lang();
    for batch in pending.chunks(BATCH) {
        let items: Vec<Value> = batch
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut v = brief(&e.work, INPUT_CHARS);
                v["i"] = json!(i);
                v["service"] = json!(e.source);
                v["thread"] = json!(e.work.thread);
                v
            })
            .collect();
        let input = json!({"decided": decided, "items": items}).to_string();
        let call = ModelCall {
            model: &cfg.models.judge,
            system: &system,
            input: &input,
            schema: &VERDICTS,
            timeout: JUDGE_TIMEOUT,
            language: &lang,
        };
        let answer = model.run(call).await?.value;
        let answers: Vec<Answer> = serde_json::from_value(answer["items"].clone())
            .map_err(|e| AppError::unavailable(format!("unreadable verdicts: {e}")))?;
        let (p, batch) = (p.clone(), batch.to_vec());
        round += db
            .write(move |tx| settle(tx, &p, &batch, answers, Utc::now()))
            .await?;
    }
    Ok(round)
}

fn settle(
    tx: &Transaction<'_>,
    p: &Place,
    batch: &[Entry],
    answers: Vec<Answer>,
    now: DateTime<Utc>,
) -> AppResult<Round> {
    let mut answers: HashMap<usize, Answer> = answers.into_iter().map(|a| (a.i, a)).collect();
    let mut round = Round::default();
    for (i, e) in batch.iter().enumerate() {
        // 묻는 사이 사용자가 정했거나 원본이 바뀐 것은 손대지 않는다
        let current = by_source(tx, &e.source, &e.source_id)?;
        if !current.is_some_and(|c| c.verdict == "pending" && c.hash == e.hash) {
            continue;
        }
        let Some(a) = answers.remove(&i) else {
            decided(tx, &e.id, "unsure", "ai", None, now)?;
            continue;
        };
        let reason = clip_line(a.reason.trim(), LINE_CHARS);
        decided(tx, &e.id, &a.verdict, "ai", Some(&reason), now)?;
        if a.verdict == "not_task" {
            continue;
        }
        let w = suggested(e.work.clone(), &a);
        let sql = "UPDATE task_intake SET work = ?2 WHERE id = ?1";
        exec(tx, sql, params![e.id, Json(&w)])?;
        if a.verdict == "task" {
            round.created += usize::from(sync::adopt(tx, p, &w, now)?);
        } else {
            round.unsure += 1;
        }
    }
    Ok(round)
}

/// 모델이 다듬은 제목과 글에 적힌 기한.
fn suggested(mut w: Work, a: &Answer) -> Work {
    let title = a.title.as_deref().map(str::trim).unwrap_or_default();
    if !title.is_empty() {
        w.title = clip_line(title, LINE_CHARS);
    }
    let due = a.due.as_deref().and_then(|d| d.parse::<NaiveDate>().ok());
    w.due = w.due.or(due);
    w
}

pub(crate) fn get(c: &Connection, id: &str) -> AppResult<Entry> {
    first(
        c,
        &format!("SELECT {COLS} FROM task_intake WHERE id = ?1"),
        [id],
        entry,
    )?
    .ok_or_else(|| AppError::not_found(format!("received item {id}")))
}

/// 사용자가 정한다. 할 일이면 만들고(지웠던 것은 되살린다), 아니면 만들어 둔 할 일을 지운다.
pub(crate) fn decide(
    tx: &Transaction<'_>,
    p: &Place,
    id: &str,
    task: bool,
    now: DateTime<Utc>,
) -> AppResult<Shown> {
    let e = get(tx, id)?;
    let verdict = if task { "task" } else { "not_task" };
    decided(tx, id, verdict, "me", None, now)?;
    if task {
        sync::revive(tx, p, &e.work, now)?;
    } else if let Some(item) = sync::task(tx, &e.source, &e.source_id)? {
        tasks::delete_in(tx, &item.id)?;
    }
    one(tx, id)
}

fn shown(c: &Connection, e: Entry) -> AppResult<Shown> {
    let task = sync::task(c, &e.source, &e.source_id)?;
    Ok(e.shown(task))
}

pub(crate) fn one(c: &Connection, id: &str) -> AppResult<Shown> {
    shown(c, get(c, id)?)
}

/// 계정 하나가 받은 것. 정할 것이 먼저, 그다음 최근 것부터.
pub(crate) fn list(c: &Connection, account: &str) -> AppResult<Vec<Shown>> {
    let filter = "true ORDER BY verdict = 'unsure' DESC, received_at DESC, rowid DESC";
    let rows = of_verdict(c, account, filter, LIST_MAX)?;
    rows.into_iter().map(|e| shown(c, e)).collect()
}

pub(crate) fn unsure(c: &Connection) -> AppResult<Vec<Shown>> {
    let rows = all(
        c,
        &format!(
            "SELECT {COLS} FROM task_intake WHERE verdict = 'unsure' ORDER BY received_at DESC"
        ),
        [],
        entry,
    )?;
    rows.into_iter().map(|e| shown(c, e)).collect()
}

/// 계정마다 사용자가 정할 것의 수.
pub(crate) fn unsure_counts(c: &Connection) -> AppResult<HashMap<String, i64>> {
    let sql = "SELECT account, count(*) FROM task_intake WHERE verdict = 'unsure' GROUP BY account";
    let rows = all(c, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::sync::tests::place;
    use tting_task_manager_base::chat_models::Engine;
    use tting_task_manager_model::ModelOutput;
    use tting_task_manager_testkit::TestCtx;

    /// 본문에 든 낱말로 답한다. 받은 지시와 입력을 남긴다.
    #[derive(Default)]
    struct Fake {
        seen: Mutex<Vec<(String, Value)>>,
        broken: bool,
    }

    #[async_trait::async_trait]
    impl JsonModel for Fake {
        async fn run(&self, call: ModelCall<'_>) -> AppResult<ModelOutput> {
            let input: Value = serde_json::from_str(call.input).unwrap();
            self.seen
                .lock()
                .unwrap()
                .push((call.system.into(), input.clone()));
            if self.broken {
                return Err(AppError::unavailable("not signed in"));
            }
            let items = input["items"].as_array().unwrap().iter().filter_map(|v| {
                let text = v["text"].as_str().unwrap();
                let (verdict, title) = match text {
                    t if t.contains("부탁") => ("task", json!("검토하기")),
                    t if t.contains("혹시") => ("unsure", json!("물어보기")),
                    t if t.contains("빠뜨림") => return None,
                    _ => ("not_task", Value::Null),
                };
                Some(json!({"i": v["i"], "verdict": verdict, "reason": "글에 그렇게 적혀 있다", "title": title, "due": "2026-12-20"}))
            });
            Ok(ModelOutput {
                value: json!({"items": items.collect::<Vec<_>>()}),
                cost_usd: 0.0,
                engine: Engine::Claude,
            })
        }
    }

    struct Rig {
        t: TestCtx,
        p: Arc<Place>,
        model: Fake,
    }

    impl Rig {
        async fn new() -> Self {
            Self {
                t: TestCtx::sqlite("people: [{handle: jin, name: Jin, me: true}]").await,
                p: Arc::new(place()),
                model: Fake::default(),
            }
        }

        async fn write<T: Send + 'static>(
            &self,
            f: impl FnOnce(&Transaction<'_>, &Place) -> AppResult<T> + Send + 'static,
        ) -> T {
            let p = self.p.clone();
            let db = self.t.ctx.app_sqlite().unwrap();
            db.write(move |tx| f(tx, &p)).await.unwrap()
        }

        async fn receive(&self, found: Vec<Work>) {
            self.write(move |tx, p| receive(tx, p, found, Utc::now()))
                .await;
        }

        async fn judge(&self, criteria: Option<&str>) -> AppResult<Round> {
            judge(&self.t.ctx, &self.model, &self.p, criteria).await
        }

        async fn decide(&self, id: &str, task: bool) -> Shown {
            let id = id.to_string();
            self.write(move |tx, p| decide(tx, p, &id, task, Utc::now()))
                .await
        }

        async fn of(&self, text: &str) -> Shown {
            let rows = self.write(|tx, p| list(tx, &p.account)).await;
            rows.into_iter()
                .find(|r| r.text.as_deref() == Some(text))
                .unwrap()
        }
    }

    fn message(id: &str, text: &str) -> Work {
        Work {
            id: id.into(),
            title: text.into(),
            body: Some(text.into()),
            status: "todo".into(),
            judge: true,
            from: Some("Bob".into()),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn the_model_sorts_and_the_user_settles_what_is_unclear() {
        let r = Rig::new().await;
        let all = vec![
            message("1", "검토 부탁해요"),
            message("2", "혹시 시간 되세요?"),
            message("3", "배포했습니다"),
            message("4", "빠뜨림"),
        ];
        r.receive(all.clone()).await;
        let round = r.judge(Some("배포 소식은 할 일이 아니다")).await.unwrap();
        assert_eq!((round.created, round.unsure), (1, 1));
        let (system, _) = r.model.seen.lock().unwrap()[0].clone();
        assert!(system.contains("task for Jin") && system.contains("배포 소식은"));

        let asked = r.of("검토 부탁해요").await;
        assert_eq!(
            (asked.verdict.as_str(), asked.title.as_str()),
            ("task", "검토하기")
        );
        assert!(asked.task.is_some() && asked.reason.is_some());
        let item = r
            .write(|tx, _| sync::task(tx, "linear", "1"))
            .await
            .unwrap();
        assert_eq!(item.due, NaiveDate::from_ymd_opt(2026, 12, 20));
        assert_eq!(r.of("배포했습니다").await.verdict, "not_task");
        let missed = r.of("빠뜨림").await;
        assert_eq!(
            missed.verdict, "unsure",
            "모델이 답하지 않은 것은 사용자가 정한다"
        );

        let unclear = r.of("혹시 시간 되세요?").await;
        assert_eq!((unclear.verdict.as_str(), unclear.task), ("unsure", None));
        let made = r.decide(&unclear.id, true).await;
        assert_eq!(
            (made.by.as_deref(), made.task.is_some()),
            (Some("me"), true)
        );
        assert_eq!(r.decide(&missed.id, false).await.verdict, "not_task");

        r.receive(all).await;
        assert_eq!(r.judge(None).await.unwrap(), Round::default());
        assert_eq!(
            r.model.seen.lock().unwrap().len(),
            1,
            "그대로면 다시 묻지 않는다"
        );

        r.receive(vec![message("5", "이것도 부탁해요")]).await;
        r.judge(None).await.unwrap();
        let (system, input) = r.model.seen.lock().unwrap()[1].clone();
        assert!(!system.contains("criteria"), "기준이 없으면 그 줄을 뺀다");
        let decided = input["decided"].as_array().unwrap();
        assert_eq!(decided.len(), 2, "내가 정한 것만 본보기가 된다");
    }

    #[tokio::test]
    async fn a_digest_waits_in_the_list_without_being_judged() {
        let r = Rig::new().await;
        let digest = Work {
            digest: true,
            ..message("1", "검토 부탁해요")
        };
        r.receive(vec![digest.clone()]).await;
        assert_eq!(r.judge(None).await.unwrap(), Round::default());
        assert!(r.model.seen.lock().unwrap().is_empty());
        let shown = r.of("검토 부탁해요").await;
        assert_eq!(
            (shown.verdict.as_str(), shown.by.as_deref()),
            ("not_task", Some("digest"))
        );
        r.write(|tx, p| judge_again(tx, &p.account)).await;
        r.receive(vec![digest]).await;
        assert_eq!(r.of("검토 부탁해요").await.verdict, "not_task");
        let made = r.decide(&shown.id, true).await;
        assert_eq!(
            (made.by.as_deref(), made.task.is_some()),
            (Some("me"), true)
        );
    }

    #[tokio::test]
    async fn the_users_choice_wins_over_the_model() {
        let r = Rig::new().await;
        r.receive(vec![message("1", "검토 부탁해요"), message("2", "소식")])
            .await;
        r.judge(None).await.unwrap();
        let made = r.of("검토 부탁해요").await;
        assert!(
            r.decide(&made.id, false).await.task.is_none(),
            "할 일을 지운다"
        );
        r.receive(vec![message("1", "검토 부탁해요 (고침)")]).await;
        assert_eq!(r.judge(None).await.unwrap(), Round::default());
        assert!(
            r.decide(&made.id, true).await.task.is_some(),
            "지운 것도 되살린다"
        );

        let item = r
            .write(|tx, _| sync::task(tx, "linear", "1"))
            .await
            .unwrap();
        let db = r.t.ctx.app_sqlite().unwrap();
        tasks::delete(db, &item.id).await.unwrap();
        r.receive(vec![]).await;
        let now = r.of("검토 부탁해요").await;
        assert_eq!(
            (now.verdict.as_str(), now.by.as_deref()),
            ("not_task", Some("me")),
            "할 일을 지운 것도 내가 정한 것이다"
        );

        r.write(|tx, p| judge_again(tx, &p.account)).await;
        assert_eq!(r.of("소식").await.verdict, "pending");
        assert_eq!(r.of("검토 부탁해요").await.verdict, "not_task");
    }

    #[tokio::test]
    async fn what_changed_is_judged_again_and_a_failed_model_keeps_it_waiting() {
        let mut r = Rig::new().await;
        r.receive(vec![message("1", "소식")]).await;
        r.model.broken = true;
        assert!(r.judge(None).await.is_err());
        assert_eq!(r.of("소식").await.verdict, "pending");
        r.model.broken = false;
        r.judge(None).await.unwrap();
        assert_eq!(r.of("소식").await.verdict, "not_task");
        r.receive(vec![message("1", "확인 부탁해요")]).await;
        assert_eq!(r.judge(None).await.unwrap().created, 1);

        let mut reply = message("2", "하나 더 부탁해요");
        reply.thread = Some("t".into());
        let mut first = message("3", "먼저 부탁해요");
        first.thread = Some("t".into());
        r.receive(vec![first]).await;
        r.judge(None).await.unwrap();
        r.receive(vec![reply]).await;
        let joined = r.of("하나 더 부탁해요").await;
        assert_eq!(
            (joined.verdict.as_str(), joined.by.as_deref()),
            ("not_task", Some("thread")),
            "같은 대화의 열린 할 일에 댓글로 붙는다"
        );
        r.write(|tx, _| prune(tx, &["other".into()])).await;
        let left = r.write(|tx, p| list(tx, &p.account)).await;
        assert!(left.is_empty(), "연결을 지우면 받은 것도 지운다");
    }
}
