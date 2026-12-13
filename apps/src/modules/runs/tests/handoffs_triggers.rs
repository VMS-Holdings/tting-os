//! Slack 🤖 맡기기 · 자동 트리거 DB 시험. `TTING_OS_TEST_PG_URL` 일 때만. 엔진·memory 피드는 가짜.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::{Value, json};
use tting_os_base::AppResult;
use tting_os_config::{Config, Paths};
use tting_os_db::Db;
use tting_os_db::sqlx;
use tting_os_mcp::{ToolCtx, ToolRegistry};
use tting_os_runs::triggers::{self, Feed};
use tting_os_runs::{Driver, model, service};
use tting_os_runtime::Ctx;
use tting_os_testkit::repo_root;

#[derive(Default)]
struct Fake {
    sends: Mutex<Vec<(String, String)>>,
}

#[async_trait]
impl Driver for Fake {
    async fn send(&self, session: &str, text: &str, _meta: Value) -> AppResult<()> {
        self.sends
            .lock()
            .unwrap()
            .push((session.into(), text.into()));
        Ok(())
    }
    fn stop(&self, _s: &str) -> bool {
        true
    }
    fn is_busy(&self, _s: &str) -> bool {
        false
    }
    async fn restart(&self, _s: &str, _m: Option<&str>) -> AppResult<bool> {
        Ok(false)
    }
    async fn handoff(&self, _s: &str, _m: &str) -> AppResult<()> {
        Ok(())
    }
}

struct Env {
    ctx: Arc<Ctx>,
    fake: Arc<Fake>,
    reg: ToolRegistry,
    _tmp: tempfile::TempDir,
}

async fn env(auto: bool) -> Option<Env> {
    let pool = tting_os_db::testing_db(Db::App).await?;
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::at(tmp.path().join("home"), repo_root());
    let mut cfg = Config::default();
    if auto {
        cfg.extra.insert(
            "runs".into(),
            serde_yaml::from_str("auto_triggers: true").unwrap(),
        );
    }
    let ctx = Ctx::for_test(paths, cfg, Some(pool), None, None);
    let fake = Arc::new(Fake::default());
    service(&ctx).set_driver(fake.clone());
    let mut reg = ToolRegistry::new("tting-os", &["app-sessions/app-mcp-tools-runs"]);
    tting_os_runs::tools(ctx.clone(), &mut reg).unwrap();
    Some(Env {
        ctx,
        fake,
        reg,
        _tmp: tmp,
    })
}

async fn handoff(e: &Env, args: Value) -> AppResult<Value> {
    e.reg
        .call("slack_handoff", args, ToolCtx::default())
        .await
        .map(|o| o.result)
}

async fn count(e: &Env, sql: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(sql)
        .fetch_one(e.ctx.app().unwrap())
        .await
        .unwrap();
    n
}

#[tokio::test]
async fn slack_handoff_idempotent_outcomes() {
    let Some(e) = env(false).await else { return };
    let msg = json!({"channel": "C100", "ts": "1765500000.000100", "url": "https://x.slack.com/archives/C100/p1765500000000100",
                     "text": "배포 스크립트 로그 경로 좀 고쳐 주세요\n자세한 건 스레드", "author": "Bob"});
    // queued: 할 일 + Run(origin slack, 명세 = 글)
    let a = handoff(&e, msg.clone()).await.unwrap();
    assert_eq!(a["outcome"], "queued");
    assert_eq!(a["duplicate"], false);
    let task_id = a["task_id"].as_str().unwrap().to_string();
    let run = model::get(e.ctx.app().unwrap(), a["run"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(run.origin, "slack");
    assert!(
        run.note
            .as_deref()
            .unwrap()
            .contains("배포 스크립트 로그 경로")
    );
    let task = tting_os_app::tasks::get(e.ctx.app().unwrap(), &task_id)
        .await
        .unwrap();
    assert_eq!(task.source, "slack");
    assert_eq!(task.source_id, "C100:1765500000.000100");
    assert_eq!(
        task.title.as_deref(),
        Some("배포 스크립트 로그 경로 좀 고쳐 주세요")
    );
    // 같은 글 다시 → 처음 결과, Run 은 하나
    let b = handoff(&e, msg.clone()).await.unwrap();
    assert_eq!(b["outcome"], "queued");
    assert_eq!(b["duplicate"], true);
    assert_eq!(b["run"], a["run"]);
    assert_eq!(count(&e, "SELECT count(*) FROM runs").await, 1);
    assert_eq!(count(&e, "SELECT count(*) FROM slack_handoffs WHERE key = 'C100/1765500000.000100' AND outcome = 'queued'").await, 1);

    // 시작 메시지: 같은 경로(run-start-message) — 명세 · 참조 슬롯이 채워진다
    service(&e.ctx).tick().await.unwrap();
    let sends = e.fake.sends.lock().unwrap().clone();
    let (_, first) = sends
        .iter()
        .find(|(_, m)| m.contains(&run.id))
        .expect("시작 메시지");
    assert!(
        first.contains("원문 참조: slack:C100/1765500000.000100"),
        "{first}"
    );
    assert!(first.contains("배포 스크립트 로그 경로"));
    assert!(first.contains("출처: slack"));

    // baseline: 기록만
    let c = handoff(
        &e,
        json!({"channel": "C100", "ts": "1.0", "text": "옛 글", "baseline": true}),
    )
    .await
    .unwrap();
    assert_eq!(c["outcome"], "baseline");
    assert!(c["task"].is_null());
    assert_eq!(count(&e, "SELECT count(*) FROM runs").await, 1);

    // direct: 그 글의 할 일에 살아 있는 Run 이 있으면 거기로 넘긴다
    let t2 = tting_os_app::tasks::create(
        e.ctx.app().unwrap(),
        tting_os_app::tasks::NewTask {
            title: "이미 있는 일".into(),
            source: Some("slack".into()),
            source_id: Some("C200:2.0".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let live = service(&e.ctx)
        .request(tting_os_runs::NewRun {
            task_id: t2.id.clone(),
            note: "기존 명세".into(),
            origin: "app".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    service(&e.ctx).tick().await.unwrap();
    let before = e.fake.sends.lock().unwrap().len();
    let d = handoff(
        &e,
        json!({"channel": "C200", "ts": "2.0", "text": "이것도 같이 봐 주세요", "author": "Bob"}),
    )
    .await
    .unwrap();
    assert_eq!(d["outcome"], "direct");
    assert_eq!(d["run"], json!(live.id));
    let sends = e.fake.sends.lock().unwrap().clone();
    assert_eq!(sends.len(), before + 1);
    assert!(sends.last().unwrap().1.contains("이것도 같이 봐 주세요"));
    assert_eq!(count(&e, "SELECT count(*) FROM runs").await, 2);

    // DM 거부 · 차지 풀림(실패 뒤 다시 가능)
    assert!(
        handoff(&e, json!({"channel": "D1", "ts": "3.0", "text": "x"}))
            .await
            .is_err()
    );
    assert_eq!(
        count(
            &e,
            "SELECT count(*) FROM slack_handoffs WHERE outcome = 'pending'"
        )
        .await,
        0
    );
}

/// `list_activities target=me after=` 를 흉내.
struct FakeFeed {
    rows: Mutex<Vec<Value>>,
    calls: Mutex<usize>,
}

#[async_trait]
impl Feed for FakeFeed {
    async fn activities(&self, after: i64, limit: i64) -> AppResult<(Vec<Value>, i64)> {
        *self.calls.lock().unwrap() += 1;
        let rows: Vec<Value> = self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r["seq"].as_i64().unwrap() > after)
            .take(limit as usize)
            .cloned()
            .collect();
        let next = rows
            .last()
            .map(|r| r["seq"].as_i64().unwrap())
            .unwrap_or(after);
        Ok((rows, next))
    }
}

fn act(seq: i64, verb: &str, source_id: &str, title: &str, hours_ago: i64, status: &str) -> Value {
    json!({"seq": seq, "id": format!("act{seq}"), "verb": verb, "source": "github",
           "occurred_at": (Utc::now() - Duration::hours(hours_ago)).to_rfc3339(),
           "object_id": format!("mem-{source_id}"), "object_kind": "issue", "object_source": "github",
           "object_source_id": source_id, "object_title": title, "object_status": status,
           "object_url": format!("https://github.com/{source_id}"), "object_body": "PR 본문: 캐시 키 변경"})
}

#[tokio::test]
async fn auto_triggers_queue_delayed_runs() {
    // 꺼져 있으면 피드를 읽지도 않는다
    let Some(off) = env(false).await else { return };
    let feed = FakeFeed {
        rows: Mutex::new(vec![act(1, "review_requested", "o/r#1", "x", 0, "open")]),
        calls: Mutex::new(0),
    };
    let r = triggers::tick(&off.ctx, &feed, Utc::now()).await.unwrap();
    assert_eq!(r.read, 0);
    assert_eq!(*feed.calls.lock().unwrap(), 0);

    let Some(e) = env(true).await else { return };
    let pool = e.ctx.app().unwrap().clone();
    let feed = FakeFeed {
        rows: Mutex::new(vec![
            act(
                10,
                "review_requested",
                "org/api#7",
                "캐시 키 변경",
                1,
                "open",
            ),
            act(11, "assigned", "org/api#8", "오래된 배정", 48, "open"), // 첫 회차 24시간 밖 → 건너뜀
            act(12, "post", "org/api#9", "상관없는 활동", 0, "open"),
            act(13, "assigned", "org/api#10", "이미 닫힘", 0, "closed"),
        ]),
        calls: Mutex::new(0),
    };
    let now = Utc::now();
    let r = triggers::tick(&e.ctx, &feed, now).await.unwrap();
    assert_eq!(r.read, 4);
    assert_eq!(r.queued.len(), 1);
    assert_eq!(triggers::get_cursor(&pool).await.unwrap(), Some(13));
    let run = model::get(&pool, &r.queued[0]).await.unwrap();
    assert_eq!(run.origin, "trigger");
    assert_eq!(run.state, "queued");
    let delay = run.start_after.unwrap() - now;
    assert!(
        delay > Duration::seconds(100) && delay <= Duration::seconds(130),
        "{delay}"
    );
    assert!(run.note.as_deref().unwrap().contains("리뷰"));
    let task = tting_os_app::tasks::get(&pool, &run.task_id).await.unwrap();
    assert_eq!(task.source_id, "org/api#7");
    assert_eq!(task.meta["source_ref"], "memory:issue/mem-org/api#7");
    let (kind, outcome, run_id): (String, String, Option<String>) =
        sqlx::query_as("SELECT kind, outcome, run_id FROM run_triggers WHERE task_id = $1")
            .bind(&task.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((kind.as_str(), outcome.as_str()), ("review", "queued"));
    assert_eq!(run_id.as_deref(), Some(run.id.as_str()));
    // 2분 전에는 시작하지 않는다
    service(&e.ctx).tick().await.unwrap();
    assert!(e.fake.sends.lock().unwrap().is_empty());

    // 다음 회차: 커서 뒤만. 같은 할 일에 또 오면 살아 있는 Run 이 있어 건너뜀
    feed.rows
        .lock()
        .unwrap()
        .push(act(14, "assigned", "org/api#7", "캐시 키 변경", 0, "open"));
    let r = triggers::tick(&e.ctx, &feed, Utc::now()).await.unwrap();
    assert_eq!(r.read, 1);
    assert!(r.queued.is_empty());
    let (outcome, reason): (String, Option<String>) =
        sqlx::query_as("SELECT outcome, reason FROM run_triggers WHERE task_id = $1")
            .bind(&task.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(outcome, "skipped");
    assert!(reason.unwrap().contains("살아 있는 Run"));

    // 시간이 되면 같은 시작 경로: 원문 참조 · 원문(데이터) 슬롯
    sqlx::query("UPDATE runs SET start_after = now() - interval '1 second' WHERE id = $1")
        .bind(&run.id)
        .execute(&pool)
        .await
        .unwrap();
    service(&e.ctx).tick().await.unwrap();
    let sends = e.fake.sends.lock().unwrap().clone();
    assert_eq!(sends.len(), 1);
    let m = &sends[0].1;
    assert!(m.contains("원문 참조: memory:issue/mem-org/api#7"), "{m}");
    assert!(m.contains("PR 본문: 캐시 키 변경"));
    assert!(m.contains("링크: https://github.com/org/api#7"));

    // 끝난 할 일이면 건너뜀
    tting_os_app::finish::move_to(&pool, &task.id, "done")
        .await
        .unwrap();
    feed.rows.lock().unwrap().push(act(
        15,
        "review_requested",
        "org/api#7",
        "캐시 키 변경",
        0,
        "open",
    ));
    let r = triggers::tick(&e.ctx, &feed, Utc::now()).await.unwrap();
    assert!(r.queued.is_empty());
    let (outcome,): (String,) =
        sqlx::query_as("SELECT outcome FROM run_triggers WHERE task_id = $1")
            .bind(&task.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(outcome, "skipped");
    assert_eq!(triggers::get_cursor(&pool).await.unwrap(), Some(15));
}
