//! 사용량을 스스로 새로 읽기 — 가짜 실행기(지어낸 `claude` · `agy` 출력)와 멈춘 시계. 실제 CLI 는 부르지 않는다.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::time::sleep;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_chat::testing::{providers_view, spawn_usage};
use tting_task_manager_chat::{Accounts, AuthOutcome, Authorizer, Home, Out, PollPlan, Runner};
use tting_task_manager_chat::{UsageCache, UsagePoller, engine_with};
use tting_task_manager_config::Config;
use tting_task_manager_secrets::MemoryStore;
use tting_task_manager_testkit::TestCtx;

const CLAUDE_OUT: &str = "\
You are currently using your subscription to power your Claude Code usage

Current week (all models): 62% used · day 5 of 7 · resets Mar 9 at 6am (Asia/Seoul)
Current week (Quartz): 8% used · resets Mar 9 at 6am (Asia/Seoul)

What's contributing to your usage?
Last 24h · 412 requests · 9 sessions
  88%  Start fresh when you switch tasks · run /clear
";
const CLAUDE_CHANGED: &str =
    "Usage\n  62 of 100 units · week 5/7\n  88%  Start fresh · run /clear\n";

fn agy_out() -> String {
    json!({
        "conversation_id": "",
        "status": "SUCCESS",
        "response": "Model Group A\tWeekly Limit Remaining\t35%\t2026-03-10T08:15:00Z\nModel Group B\tWeekly Limit Remaining\t100%\t\n",
    })
    .to_string()
}

/// 한 번 부르는 데 `took` 이 걸리는 가짜 CLI. `out` 에 없는 실행 파일은 실패한다.
struct Cli {
    bins: Vec<&'static str>,
    out: Mutex<BTreeMap<&'static str, String>>,
    calls: Mutex<Vec<String>>,
    took: Duration,
    active: AtomicUsize,
    peak: AtomicUsize,
}

impl Cli {
    fn new(bins: &[&'static str]) -> Arc<Self> {
        Self::taking(bins, Duration::from_secs(3))
    }
    fn taking(bins: &[&'static str], took: Duration) -> Arc<Self> {
        Arc::new(Self {
            bins: bins.to_vec(),
            out: Mutex::new(BTreeMap::from([
                ("claude", CLAUDE_OUT.to_string()),
                ("agy", agy_out()),
            ])),
            calls: Mutex::default(),
            took,
            active: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        })
    }
    fn set(&self, bin: &'static str, out: Option<&str>) {
        let mut m = self.out.lock().unwrap();
        match out {
            Some(s) => m.insert(bin, s.to_string()),
            None => m.remove(bin),
        };
    }
    fn count(&self, bin: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls
            .iter()
            .filter(|c| c.split(' ').next() == Some(bin))
            .count()
    }
}

#[async_trait]
impl Runner for Cli {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        _stdin: Option<&str>,
        _t: Duration,
    ) -> AppResult<Out> {
        if args.first().is_some_and(|a| a == "login") {
            return Ok(Out::default());
        }
        let line = format!("{bin} {}", args.join(" "));
        self.calls.lock().unwrap().push(line.clone());
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
        sleep(self.took).await;
        self.active.fetch_sub(1, Ordering::SeqCst);
        match self.out.lock().unwrap().get(bin) {
            Some(s) => Ok(Out {
                ok: true,
                stdout: s.clone(),
                stderr: String::new(),
            }),
            None => Err(AppError::unavailable(format!("fake: {line}"))),
        }
    }
    fn has(&self, bin: &str) -> bool {
        self.bins.contains(&bin)
    }
}

struct Kit {
    _tmp: tempfile::TempDir,
    cli: Arc<Cli>,
    acc: Accounts,
    usage: Arc<UsagePoller>,
    cache_file: std::path::PathBuf,
}

fn kit(bins: &[&'static str]) -> Kit {
    let tmp = tempfile::tempdir().unwrap();
    let cli = Cli::new(bins);
    let acc = Accounts::new(
        Home::new(tmp.path().join("home")),
        cli.clone(),
        Arc::new(MemoryStore::default()),
    );
    let cache_file = tmp.path().join("data/agent-usage.json");
    let cache = UsageCache {
        path: cache_file.clone(),
    };
    let usage = Arc::new(UsagePoller::new(Arc::new(acc.clone()), cache));
    Kit {
        _tmp: tmp,
        cli,
        acc,
        usage,
        cache_file,
    }
}

fn start(k: &Kit) -> Arc<AtomicUsize> {
    let changed = Arc::new(AtomicUsize::new(0));
    let (usage, n) = (k.usage.clone(), changed.clone());
    tokio::spawn(async move {
        let bump = move || {
            n.fetch_add(1, Ordering::SeqCst);
        };
        usage.run(PollPlan::default(), bump).await
    });
    changed
}

fn cached(k: &Kit) -> Value {
    serde_json::from_str(&std::fs::read_to_string(&k.cache_file).unwrap()).unwrap()
}

#[tokio::test(start_paused = true)]
async fn reads_soon_after_start_then_every_ten_minutes() {
    let k = kit(&["claude", "agy"]);
    let changed = start(&k);
    sleep(Duration::from_secs(19)).await;
    assert!(
        k.cli.calls.lock().unwrap().is_empty(),
        "시작하자마자 부르지 않는다"
    );
    assert!(!k.cache_file.exists());
    sleep(Duration::from_secs(11)).await; // 30초
    assert_eq!(
        *k.cli.calls.lock().unwrap(),
        [
            "claude -p /usage --no-session-persistence --strict-mcp-config",
            "agy usage --json"
        ],
        "설치 안 된 codex 는 건너뛴다"
    );
    assert_eq!(changed.load(Ordering::SeqCst), 1);
    let c = cached(&k);
    assert_eq!(c["claude"]["current"]["windows"][0]["percent"], 62.0);
    assert_eq!(c["antigravity"]["current"]["windows"][0]["percent"], 65.0);
    sleep(Duration::from_secs(590)).await; // 620초: 지난 읽기(26초)에서 10분이 안 됐다
    assert_eq!(k.cli.count("claude"), 1);
    sleep(Duration::from_secs(20)).await; // 640초
    assert_eq!((k.cli.count("claude"), k.cli.count("agy")), (2, 2));
    assert_eq!(changed.load(Ordering::SeqCst), 2);
    assert_eq!(k.cli.peak.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn finished_work_is_read_once_two_minutes_after_the_last_read() {
    let k = kit(&["claude"]);
    start(&k);
    sleep(Duration::from_secs(30)).await; // 첫 읽기는 23초에 끝났다
    assert_eq!(k.cli.count("claude"), 1);
    for _ in 0..5 {
        k.usage.work_finished();
        sleep(Duration::from_secs(10)).await;
    }
    sleep(Duration::from_secs(55)).await; // 135초
    assert_eq!(k.cli.count("claude"), 1, "지난 읽기에서 2분이 지나기 전");
    sleep(Duration::from_secs(15)).await; // 150초
    assert_eq!(k.cli.count("claude"), 2, "신호 다섯 번이 한 번으로 묶인다");
    sleep(Duration::from_secs(250)).await; // 400초
    assert_eq!(
        k.cli.count("claude"),
        2,
        "새 신호가 없으면 다시 읽지 않는다"
    );
    k.usage.work_finished();
    sleep(Duration::from_secs(10)).await;
    assert_eq!(k.cli.count("claude"), 3, "2분이 이미 지났으면 바로 읽는다");
}

#[tokio::test(start_paused = true)]
async fn only_one_read_runs_and_waiters_reuse_it() {
    let k = kit(&["claude", "agy"]);
    let all = ["claude", "antigravity", "codex"];
    let (a, b, c) = tokio::join!(
        k.usage.refresh(&all),
        k.usage.refresh(&["claude"]),
        k.usage.refresh(&["antigravity"]),
    );
    assert_eq!(a.keys().collect::<Vec<_>>(), ["agy", "claude"]);
    assert!(
        b.is_empty() && c.is_empty(),
        "기다린 쪽은 다시 부르지 않는다"
    );
    assert_eq!((k.cli.count("claude"), k.cli.count("agy")), (1, 1));
    assert_eq!(k.cli.peak.load(Ordering::SeqCst), 1);
    sleep(Duration::from_secs(1)).await;
    assert_eq!(k.usage.refresh(&["claude"]).await.len(), 1);
    assert_eq!(k.cli.count("claude"), 2);
}

#[tokio::test(start_paused = true)]
async fn unreadable_or_failed_reads_keep_the_previous_cache() {
    let k = kit(&["claude", "agy"]);
    let first = k.usage.refresh(&["claude", "antigravity"]).await;
    assert_eq!(first["claude"]["usage"].as_array().unwrap().len(), 2);
    assert_eq!(
        first["claude"]["usage"][0]["resets_at"]
            .as_str()
            .map(|s| &s[10..]),
        Some("T21:00:00Z")
    );
    let before = cached(&k);
    sleep(Duration::from_secs(1)).await;

    // 형식이 달라졌다: 빈 목록이 아니라 오류, 캐시는 그대로
    k.cli.set("claude", Some(CLAUDE_CHANGED));
    k.cli.set(
        "agy",
        Some("{\"status\":\"SUCCESS\",\"response\":\"quota view moved\"}"),
    );
    let out = k.usage.refresh(&["claude", "antigravity"]).await;
    assert_eq!(out["claude"]["error"], "unreadable");
    assert_eq!(out["agy"]["error"], "unreadable");
    assert!(out["claude"].get("usage").is_none());
    assert_eq!(cached(&k), before);
    sleep(Duration::from_secs(1)).await;

    k.cli.set("claude", None);
    k.cli.set("agy", Some("not json"));
    let out = k.usage.refresh(&["claude", "antigravity"]).await;
    assert_eq!(out["claude"]["error"], "failed");
    assert_eq!(out["agy"]["error"], "unreadable");
    assert_eq!(cached(&k), before);

    let view = providers_view(&k.acc, k.usage.cache());
    let claude = view.iter().find(|p| p["id"] == "claude").unwrap();
    assert_eq!(claude["usage"], before["claude"]["current"]["windows"]);
    assert_eq!(claude["usage_at"], before["claude"]["current"]["as_of"]);
}

#[tokio::test(start_paused = true)]
async fn a_failed_round_does_not_announce_a_change() {
    let k = kit(&["claude"]);
    k.cli.set("claude", Some(CLAUDE_CHANGED));
    let changed = start(&k);
    sleep(Duration::from_secs(30)).await;
    assert_eq!(k.cli.count("claude"), 1);
    assert_eq!(changed.load(Ordering::SeqCst), 0);
    assert!(!k.cache_file.exists());
}

struct NoAuth;

#[async_trait]
impl Authorizer for NoAuth {
    async fn authorize(
        &self,
        _cfg: &Config,
        source: &str,
        _account: Option<&str>,
    ) -> AppResult<AuthOutcome> {
        Err(AppError::unavailable(format!(
            "no authorizer here: {source}"
        )))
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("기다렸지만 오지 않았다: {what}");
}

/// 서버의 이벤트 버스에 붙였을 때: 대화 턴 · Run 이 끝났다는 이벤트만 새로 읽게 하고, 읽으면 화면에 알린다.
#[tokio::test(flavor = "multi_thread")]
async fn turn_and_run_endings_on_the_event_bus_ask_for_a_read() {
    let t = TestCtx::sqlite("{}").await;
    let ctx = t.ctx.clone();
    let tmp = tempfile::tempdir().unwrap();
    let cli = Cli::taking(&["claude"], Duration::ZERO);
    let acc = Accounts::new(
        Home::new(tmp.path().join("home")),
        cli.clone(),
        Arc::new(MemoryStore::default()),
    );
    engine_with(&ctx, acc, Arc::new(NoAuth));
    let mut rx = ctx.events.subscribe();
    let plan = PollPlan {
        first: Duration::from_millis(10),
        every: Duration::from_secs(3600),
        gap: Duration::from_millis(30),
    };
    spawn_usage(&ctx, plan);
    until("첫 읽기", || cli.count("claude") == 1).await;
    // 시작할 때도 한 번 알리므로, 캐시를 쓴 뒤에 온 알림을 기다린다.
    let cache = ctx.paths.data_dir().join("agent-usage.json");
    let after_read = async {
        loop {
            let ev = rx.recv().await.unwrap();
            if cache.is_file() {
                break ev;
            }
        }
    };
    let ev = tokio::time::timeout(Duration::from_secs(5), after_read).await;
    let ev = ev.expect("읽은 뒤 알림");
    assert_eq!(
        (ev.kind.as_str(), &ev.data["scope"]),
        ("changed", &json!("agents"))
    );

    ctx.events.emit(
        "chat",
        json!({"type": "done", "sessionId": "s1", "text": ""}),
    );
    until("턴이 끝난 뒤 읽기", || cli.count("claude") == 2).await;

    ctx.events.emit(
        "chat",
        json!({"type": "text", "sessionId": "s1", "text": "…"}),
    );
    ctx.events.emit(
        "run",
        json!({"run": "r1", "task": "#T1", "state": "working"}),
    );
    sleep(Duration::from_millis(300)).await;
    assert_eq!(cli.count("claude"), 2);

    ctx.events
        .emit("run", json!({"run": "r1", "task": "#T1", "state": "done"}));
    until("Run 이 끝난 뒤 읽기", || cli.count("claude") == 3).await;
}
