//! ChatEngine — 모델 접두사로 `claude -p` / `agy acp` 를 골라 띄우고, 두 엔진의 출력을 같은 `ChatEvent` 로 정규화한다.
//!
//! 권한 카드는 `kind='app'` 의 ASK 도구만 띄우고 나머지·Run 세션은 바로 허락한다.
//! `cut` 이 선 채 끝난 프로세스(멈춤·Restart session·계정 전환)는 `error`/`done` 을 내지 않는다.
//!
//! CLI 는 앱 서버가 아니라 호스트(`cli-host`)의 자식이다. 앱 서버가 다시 뜨면 `attach` 가 돌던 CLI 에 붙는다.

mod attach;

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Notify, oneshot, watch};
use tting_task_manager_base::chat_models::{Engine, engine_model_id};
use tting_task_manager_base::text::clip;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_cli_host::{Conn, Exit, Hosts, Spawn, Why};
use tting_task_manager_runtime::{Approved, Card, Ctx, PluginServer, plugin_tool};

use crate::acp::{self, AcpIn};
use crate::authorize::{Authorizer, LocalAuthorizer};
use crate::claude::{self, Parsed, StreamParser};
use crate::cli_accounts::{Accounts, CliUpdates, Holder, LiveWeb, UsageCache, UsagePoller};
use crate::command_files::Ran;
use crate::events::ChatEvent;
use crate::files::{self, File, Image};
use crate::loop_guard::{LoopGuard, Trip};
use crate::made_files;
use crate::store::{self, At, Cost, Session};
use crate::tokens::{self, Context, Spent};
use attach::{Adopted, Info, Parsers};

/// 유휴 프로세스 회수 기준. 프로세스 하나가 ~300MB 라 오래 두지 않는다.
pub(crate) fn idle_after() -> Duration {
    Duration::from_secs(
        std::env::var("TTING_TASK_MANAGER_CHAT_IDLE_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(600),
    )
}
const ACP_TIMEOUT: Duration = Duration::from_secs(90);
const TITLE_CHARS: usize = 40;
const TERM_GRACE: Duration = Duration::from_secs(10);
/// 끊은 턴의 비용을 기다리는 시간. 실제 CLI 는 0.1초 안에 낸다
const INTERRUPT_WITHIN: Duration = Duration::from_secs(1);
/// 쓰고 있는 문단을 저장하는 간격
const DRAFT_EVERY: Duration = Duration::from_secs(1);
/// 앱이 꺼져 끊긴 답을 스스로 이어 가는 횟수. 넘으면 끊긴 채로 두고 사용자가 고른다.
const MAX_RESUMES: i64 = 3;
/// 이어 갈 때 건네는 쓰던 글의 끝부분
const CUT_TEXT_CHARS: usize = 12_000;
const LEFT_FOR: Duration = Duration::from_secs(60 * 60);

/// 세션을 띄울 때 더하는 것 (Run 세션은 runs 크레이트가 채운다).
#[derive(Debug, Clone, Default)]
pub struct SessionExtras {
    pub rules: Option<String>,
    pub headers: Vec<(String, String)>,
    pub cwd: Option<String>,
    pub model: Option<String>,
    /// 비우면 영역(`work.<영역>.effort`) 기본
    pub effort: Option<String>,
}

pub(crate) type ExtrasFuture =
    Pin<Box<dyn Future<Output = AppResult<Option<SessionExtras>>> + Send>>;
pub type ExtrasHook = Arc<dyn Fn(Session) -> ExtrasFuture + Send + Sync>;
/// CLI 를 맡던 호스트가 죽어 끊긴 대화를 받는다 (Run 의 대화는 Run 이 이어 간다).
pub type LostHook = Arc<dyn Fn(Session) + Send + Sync>;

/// 엔진에 보낼 한 마디: 글과 그림 그대로 보내는 첨부.
#[derive(Serialize, Deserialize)]
struct Prompt {
    seq: i64,
    text: String,
    images: Vec<Image>,
}

#[derive(Debug, Serialize, Deserialize)]
enum Pending {
    Claude { input: Value },
    Acp { id: Value, options: Value },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingApproval {
    pub request_id: String,
    pub tool: String,
    pub input: Value,
    pub description: Option<String>,
    /// 플러그인이 자기 자료로 만든 카드 글. `description` 은 그 제목이다
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
}

/// 도구 호출을 어떻게 할지.
enum Gate {
    Refuse,
    Pass,
    Ask(Option<Card>),
}

/// 앱 서버가 바뀌어도 이어지게 호스트에 맡기는 상태. `skip` 은 이 앱 서버 안에서만 뜻이 있다.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct RunState {
    /// 말을 받을 수 있다 (Antigravity 는 인사와 세션 준비가 끝난 뒤)
    ready: bool,
    busy: bool,
    /// CLI 에 건넨 마지막 말의 순번
    sent: i64,
    #[serde(skip)]
    last: Option<Instant>,
    #[serde(skip)]
    cut: bool,
    /// 끊고 곧 이어 간다 (계정 전환 · 다시 띄우기): 턴이 끝난 것으로 치지 않는다
    #[serde(skip)]
    moving: bool,
    #[serde(skip)]
    tripped: bool,
    approvals: HashMap<String, (Pending, PendingApproval)>,
    turn_text: String,
    /// 아직 메시지로 남지 않은 문단과 마지막으로 저장한 때
    draft: String,
    #[serde(skip)]
    draft_saved: Option<Instant>,
    /// 저장한 마지막 문맥 (Antigravity 는 턴 중에 같은 값을 여러 번 알린다)
    context: Option<(i64, i64)>,
    queue: VecDeque<Prompt>,
    next_id: u64,
    #[serde(skip)]
    waiters: HashMap<u64, oneshot::Sender<Result<Value, Value>>>,
    prompt_id: Option<u64>,
    acp_session: Option<String>,
    /// agy 가 그림을 받는다 (`initialize` 의 `promptCapabilities.image`)
    acp_images: bool,
    background: usize,
    names: HashMap<String, String>,
    commands: HashMap<String, Ran>,
    command_dir: Option<PathBuf>,
    command_ended: Option<SystemTime>,
    /// 뒤에서 도는 명령: 파일은 나중 턴이 끝날 때 다시 찾는다
    left: Vec<(String, Ran)>,
    /// `authorize` 성공 → 턴 끝에 새 `--mcp-config` 로 다시 띄운다.
    reconnect: bool,
    /// 프로세스가 스스로 끝났을 때의 까닭(종료 코드). 끝내라고 해서 끝났으면 없다.
    #[serde(skip)]
    exit: Option<String>,
}

pub struct Running {
    pub session_id: String,
    pub kind: String,
    pub engine: Engine,
    pub model: String,
    /// 이 대화방 영역의 승인 · 막기 도구 (띄울 때의 설정)
    pub ask: Vec<String>,
    pub deny: Vec<String>,
    /// 띄울 때의 앱 언어. 규칙은 띄울 때 한 번만 준다
    lang: String,
    /// 띄울 때의 앱 서버 주소. CLI 의 MCP 설정에 적혀 있다
    url: String,
    /// 띄울 때 켜져 있던 플러그인 (`plugin_mark`)
    plugins: String,
    pub pid: Option<u32>,
    pub started: Instant,
    cwd: PathBuf,
    /// 이 CLI 를 맡은 호스트
    host: Arc<Conn>,
    /// CLI 를 띄울 때마다 새로 정하는 값
    launch: String,
    /// 다음에 저장할 것의 자리 (`store::At`)
    pos: AtomicI64,
    /// 지금 상태를 호스트에 맡긴다
    save: Notify,
    /// 턴을 끊었다. 그 뒤에 나오는 것은 비용만 본다
    interrupted: AtomicBool,
    interrupted_cost: Notify,
    ended: watch::Sender<bool>,
    st: Mutex<RunState>,
}

impl Running {
    /// CLI 에 한 줄. 상태를 바꾼 잠금 안에서 부른다: 맡긴 상태가 보낸 줄보다 앞서지 않는다.
    fn write(&self, line: String, tag: Value) {
        self.host.write(&self.session_id, line, tag);
    }
    /// 승인 요청 등 CLI 가 물은 것에 답한다.
    fn answer(&self, id: &str, line: String) {
        self.write(line, json!({"answer": id}));
    }
    fn kill(self: &Arc<Self>, why: Why) {
        let loses_cost = tting_task_manager_platform::KILL_IS_ABRUPT
            && self.engine == Engine::Claude
            && why == Why::Stop
            && self.busy();
        if !loses_cost {
            return self.host.kill(&self.session_id, TERM_GRACE, why);
        }
        self.interrupted.store(true, Ordering::Relaxed);
        self.write(claude::interrupt(), Value::Null);
        let r = self.clone();
        tokio::spawn(async move {
            let mut ended = r.ended.subscribe();
            tokio::select! {
                _ = ended.wait_for(|e| *e) => return,
                () = r.interrupted_cost.notified() => {}
                () = tokio::time::sleep(INTERRUPT_WITHIN) => {}
            }
            r.host.kill(&r.session_id, TERM_GRACE, why);
        });
    }
    /// 저장할 것 하나의 자리.
    fn at(&self) -> At {
        At {
            launch: self.launch.clone(),
            pos: self.pos.fetch_add(1, Ordering::Relaxed),
        }
    }
    pub fn busy(&self) -> bool {
        self.st.lock().expect("st lock").busy
    }
    /// 답하는 중이거나 뒤에서 도는 명령이 있다.
    fn occupied(&self) -> bool {
        let st = self.st.lock().expect("st lock");
        st.busy || st.background > 0
    }
    fn touch(&self) {
        self.st.lock().expect("st lock").last = Some(Instant::now());
    }
    fn ran_since(&self, at: SystemTime) -> bool {
        let st = self.st.lock().expect("st lock");
        !st.commands.is_empty() || st.command_ended.is_some_and(|t| t >= at)
    }
    fn idle_for(&self) -> Duration {
        self.st
            .lock()
            .expect("st lock")
            .last
            .map(|t| t.elapsed())
            .unwrap_or_else(|| self.started.elapsed())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessInfo {
    pub session: String,
    pub kind: String,
    pub engine: Engine,
    pub model: String,
    pub pid: Option<u32>,
    pub busy: bool,
    pub idle_secs: u64,
    pub age_secs: u64,
    pub approvals: Vec<PendingApproval>,
}

/// 켜진 플러그인과 판. 바뀌면 CLI 를 다시 띄워야 도구가 따라온다.
fn plugin_mark(plugins: &[PluginServer]) -> String {
    let one = |p: &PluginServer| format!("{}@{}", p.id, p.version);
    plugins.iter().map(one).collect::<Vec<_>>().join(" ")
}

fn approval_subject(session_id: &str, request_id: &str) -> String {
    format!("approval:{session_id}:{request_id}")
}

pub struct ChatEngine {
    pub ctx: Arc<Ctx>,
    running: Mutex<HashMap<String, Arc<Running>>>,
    /// 맵에서 뗐지만 아직 끝나지 않은 프로세스. 다 끝난 뒤에야 같은 대화의 CLI 를 새로 띄운다
    leaving: Mutex<HashMap<String, Arc<Running>>>,
    hosts: Hosts,
    /// 켤 때 다시 붙었고, 밀린 줄은 아직 처리하지 않은 CLI
    adopted: Mutex<Vec<Adopted>>,
    lost: RwLock<Vec<LostHook>>,
    guards: Mutex<HashMap<String, LoopGuard>>,
    hooks: RwLock<Vec<ExtrasHook>>,
    spawn_lock: tokio::sync::Mutex<()>,
    accounts: Arc<Accounts>,
    usage: Arc<UsagePoller>,
    updates: Arc<CliUpdates>,
    /// 업데이트하고 있는 CLI 와, 그동안 답하다 끝난 프로세스. 업데이트가 끝나면 이어 간다
    updating: Mutex<Vec<(Engine, Vec<Arc<Running>>)>>,
    authorizer: Arc<dyn Authorizer>,
}

static ENGINES: OnceLock<Mutex<Vec<(usize, Arc<ChatEngine>)>>> = OnceLock::new();

/// Ctx 하나에 엔진 하나.
pub fn engine(ctx: &Arc<Ctx>) -> Arc<ChatEngine> {
    engine_with(
        ctx,
        Accounts::live_in(ctx.paths.data_dir(), ctx.secrets.clone()),
        Arc::new(LocalAuthorizer(ctx.clone())),
    )
}

/// 계정 경계 · 인가를 정해 엔진을 만든다(시험은 임시 HOME · 가짜 인가). 이미 있으면 그것을 돌려준다.
pub fn engine_with(
    ctx: &Arc<Ctx>,
    accounts: Accounts,
    authorizer: Arc<dyn Authorizer>,
) -> Arc<ChatEngine> {
    let key = Arc::as_ptr(ctx) as usize;
    let mut all = ENGINES
        .get_or_init(Default::default)
        .lock()
        .expect("engines lock");
    if let Some((_, e)) = all.iter().find(|(k, _)| *k == key) {
        return e.clone();
    }
    let accounts = Arc::new(accounts);
    let usage = UsageCache {
        path: ctx.paths.data_dir().join("agent-usage.json"),
    };
    let e = Arc::new(ChatEngine {
        ctx: ctx.clone(),
        running: Mutex::new(HashMap::new()),
        leaving: Mutex::new(HashMap::new()),
        hosts: Hosts::new(ctx.paths.runtime_dir()),
        adopted: Mutex::new(Vec::new()),
        lost: RwLock::new(Vec::new()),
        guards: Mutex::new(HashMap::new()),
        hooks: RwLock::new(Vec::new()),
        spawn_lock: tokio::sync::Mutex::new(()),
        usage: Arc::new(UsagePoller::new(accounts.clone(), usage)),
        updates: Arc::new(CliUpdates::new(
            accounts.clone(),
            ctx.paths.data_dir().join("cli-updates.json"),
            Arc::new(LiveWeb::default()),
        )),
        updating: Mutex::new(Vec::new()),
        accounts,
        authorizer,
    });
    all.push((key, e.clone()));
    e
}

/// CLI 에 물려줄 환경. 호스트는 이 앱 서버보다 먼저 떴을 수 있어 그 환경을 쓰지 않는다.
fn cli_env() -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(k, _)| !k.eq_ignore_ascii_case("PATH"))
        .collect();
    let path = tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref());
    env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    // 스킬의 파이썬 스크립트가 앱 묶음 안에 `__pycache__` 를 남기지 않게 한다
    env.push(("PYTHONDONTWRITEBYTECODE".into(), "1".into()));
    env
}

fn area_of(s: &Session) -> tting_task_manager_config::WorkArea {
    tting_task_manager_config::WorkArea::of_session(&s.kind, s.task_id.is_some())
}

fn gone() -> AppError {
    AppError::conflict("the conversation was deleted")
}

/// 엔진 CLI. `TTING_TASK_MANAGER_CLAUDE_BIN` · `TTING_TASK_MANAGER_AGY_BIN` 이 있으면 그것(시험 · 다른 설치 경로).
pub fn cli_bin(engine: Engine) -> std::path::PathBuf {
    let (var, name) = match engine {
        Engine::Claude => ("TTING_TASK_MANAGER_CLAUDE_BIN", "claude"),
        Engine::Agy => ("TTING_TASK_MANAGER_AGY_BIN", "agy"),
    };
    match std::env::var(var) {
        Ok(p) if !p.is_empty() => p.into(),
        _ => tting_task_manager_platform::resolve_bin(name),
    }
}

/// 마지막 줄이 JSON 이면 그 안의 할 일 id.
/// claude CLI 가 이미 있는 세션을 `--session-id` 로 다시 만들려 할 때 내는 오류에서 세션 id 를 꺼낸다.
fn session_in_use(stderr: &str) -> Option<&str> {
    let rest = stderr.split("Session ID ").nth(1)?;
    let (id, _) = rest.split_once(" is already in use")?;
    Some(id.trim()).filter(|id| !id.is_empty() && !id.contains(' '))
}

fn task_made_by(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text.lines().last()?.trim()).ok()?;
    let r = v
        .get("task")
        .or_else(|| v.get("ref"))
        .or_else(|| v.get("id"))
        .and_then(Value::as_str)?;
    tting_task_manager_base::refs::parse_ref(r).ok()
}

impl ChatEngine {
    fn emit(&self, ev: ChatEvent) {
        self.ctx.events.emit("chat", ev);
    }

    pub fn accounts(&self) -> Arc<Accounts> {
        self.accounts.clone()
    }
    pub fn usage(&self) -> Arc<UsagePoller> {
        self.usage.clone()
    }
    pub fn updates(&self) -> Arc<CliUpdates> {
        self.updates.clone()
    }
    pub fn authorizer(&self) -> Arc<dyn Authorizer> {
        self.authorizer.clone()
    }

    /// 이 CLI 를 업데이트하는 동안 답하다 끝난 프로세스는 실패로 적지 않고 모아 둔다.
    pub fn begin_update(&self, engine: Engine) {
        let mut all = self.updating.lock().expect("updating lock");
        if !all.iter().any(|(e, _)| *e == engine) {
            all.push((engine, Vec::new()));
        }
    }

    /// 모아 둔 대화와 Run 을 새 CLI 로 이어 간다. 이어 간 수.
    pub async fn end_update(&self, engine: Engine) -> usize {
        let parked = {
            let mut all = self.updating.lock().expect("updating lock");
            let at = all.iter().position(|(e, _)| *e == engine);
            at.map(|i| all.remove(i).1).unwrap_or_default()
        };
        for r in &parked {
            self.pick_up(r).await;
        }
        parked.len()
    }

    fn park_for_update(&self, r: &Arc<Running>) -> bool {
        let mut all = self.updating.lock().expect("updating lock");
        match all.iter_mut().find(|(e, _)| *e == r.engine) {
            Some((_, parked)) => {
                parked.push(r.clone());
                true
            }
            None => false,
        }
    }

    /// 다시 인가된 세션: 턴이 끝나면 프로세스를 새로 띄운다. 실행 중이 아니면 false
    /// (다음 발화가 어차피 새 `--mcp-config` 로 뜬다).
    pub fn mark_reconnect(&self, session_id: &str) -> bool {
        match self.get(session_id) {
            Some(r) => {
                r.st.lock().expect("st lock").reconnect = true;
                true
            }
            None => false,
        }
    }

    /// Run 세션 등 다른 크레이트가 규칙·헤더를 채운다.
    pub fn add_hook(&self, h: ExtrasHook) {
        self.hooks.write().expect("hooks lock").push(h);
    }

    /// 호스트가 죽어 끊긴 대화를 이어 갈 크레이트가 단다.
    pub fn on_lost(&self, h: LostHook) {
        self.lost.write().expect("lost lock").push(h);
    }

    /// 돌고 있으면 일하는 중인지, 없으면 `None`.
    pub fn working(&self, session_id: &str) -> Option<bool> {
        self.get(session_id).map(|r| r.occupied())
    }

    pub fn get(&self, session_id: &str) -> Option<Arc<Running>> {
        self.running
            .lock()
            .expect("running lock")
            .get(session_id)
            .cloned()
    }

    pub fn is_busy(&self, session_id: &str) -> bool {
        self.get(session_id).is_some_and(|r| r.busy())
    }

    pub fn processes(&self) -> Vec<ProcessInfo> {
        let all: Vec<Arc<Running>> = self
            .running
            .lock()
            .expect("running lock")
            .values()
            .cloned()
            .collect();
        all.iter()
            .map(|r| {
                let st = r.st.lock().expect("st lock");
                ProcessInfo {
                    session: r.session_id.clone(),
                    kind: r.kind.clone(),
                    engine: r.engine,
                    model: r.model.clone(),
                    pid: r.pid,
                    busy: st.busy,
                    idle_secs: st
                        .last
                        .map(|t| t.elapsed())
                        .unwrap_or_else(|| r.started.elapsed())
                        .as_secs(),
                    age_secs: r.started.elapsed().as_secs(),
                    approvals: st.approvals.values().map(|(_, p)| p.clone()).collect(),
                }
            })
            .collect()
    }

    pub fn approvals(&self, session_id: &str) -> Vec<PendingApproval> {
        self.get(session_id)
            .map(|r| {
                r.st.lock()
                    .expect("st lock")
                    .approvals
                    .values()
                    .map(|(_, p)| p.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn detach(&self, session_id: &str) -> Option<Arc<Running>> {
        let mut m = self.running.lock().expect("running lock");
        let r = m.remove(session_id)?;
        self.leaving
            .lock()
            .expect("leaving lock")
            .insert(session_id.into(), r.clone());
        Some(r)
    }

    fn detach_if_same(&self, r: &Arc<Running>) {
        let mut m = self.running.lock().expect("running lock");
        if m.get(&r.session_id).is_some_and(|x| Arc::ptr_eq(x, r)) {
            m.remove(&r.session_id);
            self.leaving
                .lock()
                .expect("leaving lock")
                .insert(r.session_id.clone(), r.clone());
        }
    }

    /// 프로세스가 끝났고 그 끝도 다 처리했다.
    fn left(&self, r: &Arc<Running>) {
        let mut m = self.leaving.lock().expect("leaving lock");
        if m.get(&r.session_id).is_some_and(|x| Arc::ptr_eq(x, r)) {
            m.remove(&r.session_id);
        }
        drop(m);
        r.ended.send_replace(true);
    }

    /// 멈춘 프로세스가 끝날 때까지 기다린다.
    async fn wait_left(&self, session_id: &str) {
        let r = self
            .leaving
            .lock()
            .expect("leaving lock")
            .get(session_id)
            .cloned();
        if let Some(r) = r {
            let mut ended = r.ended.subscribe();
            let _ =
                tokio::time::timeout(TERM_GRACE + Duration::from_secs(8), ended.wait_for(|v| *v))
                    .await;
        }
    }

    /// 사용자 발화 (또는 Run 의 자동 지시). 저장 → `turn` → 프로세스에 전달.
    pub async fn send(
        self: &Arc<Self>,
        session_id: &str,
        text: &str,
        meta: Value,
    ) -> AppResult<()> {
        self.send_with(session_id, text, meta, &[]).await
    }

    /// 첨부와 함께 보낸다. 읽을 수 있는 그림은 그대로, 그 밖은 사본의 경로로 모델에게 알린다.
    pub async fn send_with(
        self: &Arc<Self>,
        session_id: &str,
        text: &str,
        mut meta: Value,
        file_ids: &[String],
    ) -> AppResult<()> {
        let text = text.trim();
        if text.is_empty() && file_ids.is_empty() {
            return Err(AppError::invalid("empty message"));
        }
        let pool = self.ctx.app_sqlite()?.clone();
        let s = store::get(&pool, session_id).await?;
        if s.deleted_at.is_some() {
            return Err(gone());
        }
        let files = files::claim(&pool, file_ids, Some(session_id), s.task_id.as_deref()).await?;
        let images = self.images_of(&files);
        if !files.is_empty() {
            // 경로는 싣지 않는다: 대화를 읽는 플러그인에게 첨부 자리를 알리지 않는다
            meta["files"] = files
                .iter()
                .map(|f| {
                    let mut v = json!(f);
                    v["inline"] = json!(images.iter().any(|(id, _)| *id == f.id));
                    v
                })
                .collect();
            self.ctx.events.changed("files");
        }
        let seq = store::add_message(&pool, session_id, "user", Some(text), meta).await?;
        // 프로세스를 띄우다 앱이 꺼져도 이어 가도록 먼저 적는다
        store::begin_turn(&pool, session_id, seq).await?;
        if s.kind == "app" {
            let first = text.lines().next().filter(|l| !l.trim().is_empty());
            let first = first.or(files.first().map(|f| f.name.as_str()));
            let t = clip(first.unwrap_or(""), TITLE_CHARS);
            store::set_title_if_empty(&pool, session_id, &t).await?;
        }
        self.emit(ChatEvent::Turn {
            session_id: session_id.into(),
        });
        let r = match self.ensure(session_id, seq).await {
            Ok(r) => r,
            Err(e) => {
                store::end_turn(&pool, session_id).await?;
                return Err(e);
            }
        };
        let prompt = self
            .prompt_for(&r, session_id, seq, text, &files, images)
            .await?;
        // 기다리는 사이 앞 턴이 끝나 지웠을 수 있다
        store::begin_turn(&pool, session_id, seq).await?;
        if !self.dispatch(&r, prompt) {
            // 띄우고 건네기 전에 멈췄다. 곧 이어 가려고 끊은 것이면 잇는 쪽이 턴을 맡는다
            let moving = r.st.lock().expect("st lock").moving;
            if !moving && self.get(session_id).is_none() {
                self.give_up(session_id).await;
            }
        } else {
            // `turn` 은 프로세스가 일을 받기 전에 나간다: 그때 읽은 화면은 아직 「작업 중」을 못 본다. 받은 뒤에 다시 읽게 한다
            self.ctx.events.changed("chat");
        }
        Ok(())
    }

    /// 그림 그대로 보낼 첨부.
    fn images_of(&self, files: &[File]) -> Vec<(String, Image)> {
        files
            .iter()
            .filter_map(|f| {
                let image = files::inline(&files::path_of(&self.ctx, f), f.size)?;
                Some((f.id.clone(), image))
            })
            .collect()
    }

    async fn prompt_for(
        &self,
        r: &Running,
        session_id: &str,
        seq: i64,
        text: &str,
        files: &[File],
        images: Vec<(String, Image)>,
    ) -> AppResult<Prompt> {
        let takes_images = r.engine == Engine::Claude || r.st.lock().expect("st lock").acp_images;
        let images = if takes_images { images } else { vec![] };
        let text = self.with_files(text, files, &images)?;
        Ok(Prompt {
            seq,
            text: self.compose_prompt(session_id, &text).await?,
            images: images.into_iter().map(|(_, i)| i).collect(),
        })
    }

    /// 앱이 꺼져 끊긴 답을 모두 「끊김」으로 적고, 스스로 이어 갈 대화를 돌려준다. 여러 번 이어도 끝나지 못한 답은 사람을 기다린다.
    /// 호스트에서 아직 도는 대화에는 먼저 붙고, 그것은 끊긴 것으로 치지 않는다.
    /// 요청을 받기 전에 부른다: 그 뒤에 시작한 답과 섞이지 않는다.
    pub async fn settle(self: &Arc<Self>) -> AppResult<Vec<String>> {
        self.adopt().await?;
        let pool = self.ctx.app_sqlite()?;
        let mut again = Vec::new();
        for (id, resumes) in store::cut_off(pool).await? {
            if !self.is_adopted(&id) && self.settle_one(&id, resumes).await? {
                again.push(id);
            }
        }
        Ok(again)
    }

    /// 끊긴 답 하나를 「끊김」으로 적는다. 스스로 이어 가도 되면 `true`.
    async fn settle_one(&self, id: &str, resumes: i64) -> AppResult<bool> {
        store::settle_cut_off(self.ctx.app_sqlite()?, id).await?;
        if resumes >= MAX_RESUMES {
            tracing::info!(session = %id, resumes, "left an interrupted answer to the user");
        }
        Ok(resumes < MAX_RESUMES)
    }

    /// `settle` 이 돌려준 대화를 이어 가고, 꺼지기 전에 끝났지만 전하지 못한 맡긴 일의 답을 전한다.
    pub async fn recover(self: &Arc<Self>, ids: Vec<String>) -> AppResult<usize> {
        let mut n = 0;
        for id in ids {
            match self.resume_turn(&id).await {
                Ok(on) => n += usize::from(on),
                Err(e) => {
                    tracing::warn!(session = %id, error = %e, "resume interrupted answer failed")
                }
            }
        }
        for id in store::unreported(self.ctx.app_sqlite()?).await? {
            crate::delegate::on_turn_end(&self.ctx, &id);
        }
        self.ctx.events.changed("chat");
        Ok(n)
    }

    /// 끊긴 답을 한 번 이어 간다. 이미 이어 가고 있으면 `false`.
    pub(crate) async fn resume_turn(self: &Arc<Self>, session_id: &str) -> AppResult<bool> {
        let pool = self.ctx.app_sqlite()?;
        let mut said = Vec::new();
        for (text, meta) in store::unanswered(pool, session_id).await? {
            let files = files::in_message(&meta);
            said.push(self.with_files(&text, &files, &[])?);
        }
        let cut = store::cut_text(pool, session_id).await?;
        let from = cut.chars().count().saturating_sub(CUT_TEXT_CHARS);
        let msg = {
            let skills = self.ctx.skills.get();
            let wrote = if cut.is_empty() {
                String::new()
            } else {
                skills.render(
                    "app-sessions/chat-resume-after-restart",
                    "wrote",
                    &tting_task_manager_skills::slots! {"text" => cut.chars().skip(from).collect::<String>()},
                )?
            };
            skills.render(
                "app-sessions/chat-resume-after-restart",
                "message",
                &tting_task_manager_skills::slots! {"said" => said.join("\n\n"), "wrote" => wrote},
            )?
        };
        if !store::claim_resume(pool, session_id).await? {
            return Ok(false);
        }
        if let Err(e) = self.send(session_id, &msg, json!({"auto": "resume"})).await {
            store::settle_cut_off(pool, session_id).await?;
            return Err(e);
        }
        Ok(true)
    }

    /// 발화 뒤에 첨부의 경로 목록을 붙인다.
    fn with_files(
        &self,
        text: &str,
        files: &[File],
        images: &[(String, Image)],
    ) -> AppResult<String> {
        if files.is_empty() {
            return Ok(text.to_string());
        }
        let shown: Vec<String> = images.iter().map(|(id, _)| id.clone()).collect();
        let list = self.ctx.skills.get().render(
            "app-sessions/app-mcp-instructions",
            "attached-files",
            &tting_task_manager_skills::slots! {"files" => files::listing(&self.ctx, files, &shown)},
        )?;
        Ok(if text.is_empty() {
            list
        } else {
            format!("{text}\n\n{list}")
        })
    }

    /// 이월 기록 · 병합 요약 · 알릴 글(`tell_next`)을 앞에 붙인다 (한 번만).
    async fn compose_prompt(&self, session_id: &str, text: &str) -> AppResult<String> {
        let pool = self.ctx.app_sqlite()?;
        let s = store::get(pool, session_id).await?;
        let mut parts: Vec<String> = Vec::new();
        if s.carry_over {
            let mut rows = store::messages(pool, session_id, None, 1000).await?;
            rows.pop(); // 방금 넣은 발화
            for m in &mut rows {
                let sent = files::in_message(&m.meta);
                if !sent.is_empty() {
                    let list = files::listing(&self.ctx, &sent, &[]);
                    m.text = Some(format!(
                        "{}\n[Attached files]\n{list}",
                        m.text.as_deref().unwrap_or("")
                    ));
                }
            }
            let transcript = store::render_transcript(&rows, 60_000);
            if !transcript.is_empty() {
                let m = self.ctx.skills.get().render(
                    "delegated-runs/session-carry-over",
                    "message",
                    &tting_task_manager_skills::slots! {"transcript" => transcript},
                )?;
                parts.push(m);
            }
            store::set_carry_over(pool, session_id, false).await?;
        }
        let merged = store::unsent_merged_summaries(pool, &s).await?;
        if !merged.is_empty() {
            {
                let skills = self.ctx.skills.get();
                for (_, title, summary) in &merged {
                    parts.push(skills.render(
                        "app-sessions/task-chat-room-rules",
                        "merged-summary",
                        &tting_task_manager_skills::slots! {"title" => title.as_str(), "summary" => summary.as_str()},
                    )?);
                }
            }
            let ids: Vec<String> = merged.into_iter().map(|m| m.0).collect();
            store::mark_merged_sent(pool, session_id, &ids).await?;
        }
        parts.extend(store::take_tell_next(pool, session_id).await?);
        if parts.is_empty() {
            return Ok(text.to_string());
        }
        parts.push(text.to_string());
        Ok(parts.join("\n\n---\n\n"))
    }

    /// 끊은 프로세스면 건네지 않고 `false`.
    fn dispatch(&self, r: &Arc<Running>, prompt: Prompt) -> bool {
        let mut st = r.st.lock().expect("st lock");
        if st.cut {
            return false;
        }
        st.last = Some(Instant::now());
        if st.busy {
            st.queue.push_back(prompt);
            r.save.notify_one();
            return true;
        }
        st.busy = true;
        st.sent = st.sent.max(prompt.seq);
        st.turn_text.clear();
        st.draft.clear();
        st.draft_saved = None;
        match r.engine {
            Engine::Claude => r.write(
                claude::user_line(&prompt.text, &prompt.images),
                json!({"prompt": prompt.seq}),
            ),
            Engine::Agy => {
                st.next_id += 1;
                let id = st.next_id;
                st.prompt_id = Some(id);
                let sid = st.acp_session.clone().unwrap_or_default();
                r.write(
                    acp::request(
                        id,
                        "session/prompt",
                        acp::prompt_params(&sid, &prompt.text, &prompt.images),
                    ),
                    json!({"prompt": prompt.seq, "id": id}),
                );
            }
        }
        true
    }

    async fn extras(&self, s: &Session) -> AppResult<SessionExtras> {
        let hooks: Vec<ExtrasHook> = self.hooks.read().expect("hooks lock").clone();
        for h in hooks {
            if let Some(x) = h(s.clone()).await? {
                return Ok(x);
            }
        }
        Ok(SessionExtras {
            rules: Some(self.app_rules(s)?),
            ..Default::default()
        })
    }

    /// 앱 대화 규칙: app-mcp-instructions (+ Task Chat 이면 task-chat-room-rules) + 사람이 볼 HTML 의 규칙.
    pub fn app_rules(&self, s: &Session) -> AppResult<String> {
        let skills = self.ctx.skills.get();
        let cfg = self.ctx.config();
        let me = cfg.me().map(|p| p.handle.clone());
        let mut out = vec![skills.render(
            "app-sessions/app-mcp-instructions",
            "rules",
            &tting_task_manager_skills::slots! {"today" => tting_task_manager_base::time::today_kst().to_string(), "me" => me, "language" => self.ctx.lang_label()},
        )?];
        if s.parent_session_id.is_some() {
            out.push(skills.render(
                "app-sessions/delegated-chat-rules",
                "rules",
                &tting_task_manager_skills::Slots::new(),
            )?);
        }
        if let (Some(task), "app") = (&s.task_id, s.kind.as_str()) {
            let slots = tting_task_manager_skills::slots! {
                "ref" => tting_task_manager_base::refs::to_ref(task),
                "roles" => skills.role_choices(&self.ctx.config().role_offers()),
            };
            out.push(skills.render("app-sessions/task-chat-room-rules", "rules", &slots)?);
        }
        out.push(skills.page_rules()?);
        Ok(out.join("\n\n"))
    }

    fn default_model(&self, s: &Session) -> String {
        match s.model.as_deref().filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => self.ctx.config().area_model(area_of(s)),
        }
    }

    /// 말을 보낼 수 있는 프로세스. 쉬는 동안 앱 언어 · 앱 서버 주소(CLI 의 MCP 설정) · 켜진 플러그인이 바뀌었으면 없는 것으로 친다.
    fn usable(&self, session_id: &str) -> Option<Arc<Running>> {
        let (lang, url) = (self.ctx.lang(), self.ctx.config().ports.app_url());
        let plugins = plugin_mark(&self.ctx.plugin_servers());
        self.get(session_id)
            .filter(|r| (r.lang == lang && r.url == url && r.plugins == plugins) || r.occupied())
    }

    /// 켜진 플러그인을 알리는 규칙. 적어 주지 않으면 모델이 앱 도구만 뒤진다.
    fn plugin_rules(&self, plugins: &[PluginServer]) -> AppResult<Option<String>> {
        if plugins.is_empty() {
            return Ok(None);
        }
        let line = |p: &PluginServer| format!("- `{}` — {}: {}", p.server_name(), p.name, p.about);
        let list: Vec<String> = plugins.iter().map(line).collect();
        let slots = tting_task_manager_skills::slots! {"plugins" => list.join("\n")};
        let skills = self.ctx.skills.get();
        skills
            .render("app-sessions/app-mcp-instructions", "plugins", &slots)
            .map(Some)
    }

    /// 살아 있는 프로세스를 돌려주거나, `seq` 의 말을 받을 프로세스를 새로 띄운다.
    async fn ensure(self: &Arc<Self>, session_id: &str, seq: i64) -> AppResult<Arc<Running>> {
        if let Some(r) = self.usable(session_id) {
            return Ok(r);
        }
        // 다른 대화까지 기다리지 않게 잠그기 전에 기다린다
        self.wait_left(session_id).await;
        let _g = self.spawn_lock.lock().await;
        if let Some(r) = self.usable(session_id) {
            return Ok(r);
        }
        self.cut_and_wait(session_id).await;
        let pool = self.ctx.app_sqlite()?.clone();
        let s = store::get(&pool, session_id).await?;
        if s.deleted_at.is_some() {
            return Err(gone());
        }
        let mut x = self.extras(&s).await?;
        let plugins = self.ctx.plugin_servers();
        if let Some(more) = self.plugin_rules(&plugins)? {
            x.rules = Some(match x.rules.take() {
                Some(r) => format!("{r}\n\n{more}"),
                None => more,
            });
        }
        let wanted = x.model.clone().unwrap_or_else(|| self.default_model(&s));
        let list = tting_task_manager_model::catalog::current();
        let model = if s.engine_started {
            list.same_engine(&wanted)
        } else {
            list.resolve(&wanted)
        };
        if s.model.as_ref() == Some(&wanted) && model != wanted {
            store::set_model(&pool, &s.id, &model).await?;
        }
        let cfg = self.ctx.config();
        let area = area_of(&s);
        let policy = cfg.work.area(area).clone();
        let effort = x
            .effort
            .clone()
            .filter(|e| tting_task_manager_config::EFFORTS.contains(&e.as_str()))
            .or_else(|| cfg.effort_for(area, None));
        let cwd = x.cwd.or_else(|| s.cwd.clone()).unwrap_or_else(|| {
            self.ctx
                .paths
                .workspaces_root()
                .to_string_lossy()
                .to_string()
        });
        let _ = std::fs::create_dir_all(&cwd);
        let mut headers = vec![("x-tting-task-manager-session".to_string(), s.id.clone())];
        headers.extend(x.headers);
        let servers = claude::servers(&self.ctx.config(), &headers, &plugins);
        let engine = tting_task_manager_base::chat_models::engine_of_model(&model);
        self.settle_usage(engine, &s.id).await;
        let launch = tting_task_manager_base::ids::new_id();
        let (args, temp) = match engine {
            Engine::Claude => {
                // 호스트가 CLI 가 끝난 뒤에 지운다: 앱 서버의 임시 폴더에 두면 CLI 보다 먼저 사라진다
                let dir = self.mcp_dir().join(&launch);
                let cfg_path = dir.join("mcp.json");
                std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
                tting_task_manager_platform::set_private_permissions(&dir)?;
                std::fs::write(&cfg_path, claude::mcp_config(&servers).to_string())
                    .map_err(AppError::internal)?;
                let args = claude::chat_args(&claude::SpawnSpec {
                    model: model.clone(),
                    claude_session_id: s.claude_session_id.clone(),
                    resume: s.engine_started,
                    mcp_config_path: cfg_path.to_string_lossy().to_string(),
                    rules: x.rules.clone(),
                    effort: effort.clone(),
                    ask: policy.ask.clone(),
                    deny: policy.deny.clone(),
                    plugins: plugins.clone(),
                });
                (args, Some(dir))
            }
            Engine::Agy => (vec!["acp".to_string()], None),
        };
        let info = Info {
            launch,
            kind: s.kind.clone(),
            engine,
            model: model.clone(),
            ask: policy.ask,
            deny: policy.deny,
            lang: self.ctx.lang(),
            url: self.ctx.config().ports.app_url(),
            plugins: plugin_mark(&plugins),
            cwd: PathBuf::from(&cwd),
            temp: temp.clone(),
        };
        let st = RunState {
            ready: engine == Engine::Claude,
            sent: seq - 1,
            ..Default::default()
        };
        let spawn = Spawn {
            id: s.id.clone(),
            program: cli_bin(engine).to_string_lossy().into_owned(),
            args,
            env: cli_env(),
            cwd: cwd.clone(),
            temp: temp.as_ref().map(|t| t.to_string_lossy().into_owned()),
            info: json!(info),
            state: self.snapshot(&s.id, &st, &Parsers::default()),
        };
        let host = self.hosts.current().await;
        let r = match host.spawn(spawn).await {
            Ok(a) => self.start_process(&s.id, host, info, st, a),
            Err(e) => {
                if let Some(t) = temp {
                    let _ = std::fs::remove_dir_all(t);
                }
                return Err(AppError::unavailable(format!(
                    "{engine:?} CLI failed to start: {}",
                    e.text()
                )));
            }
        };
        self.running
            .lock()
            .expect("running lock")
            .insert(s.id.clone(), r.clone());
        // 지우기는 표시한 뒤 멈춘다: 띄우는 사이에 지웠으면 그 멈춤은 이 프로세스를 못 봤다
        if store::get(&pool, session_id).await?.deleted_at.is_some() {
            self.stop(session_id);
            return Err(gone());
        }
        if engine == Engine::Agy
            && let Err(e) = self
                .acp_handshake(&r, &s, &cwd, &model, x.rules.as_deref(), &servers)
                .await
        {
            self.detach_if_same(&r);
            r.st.lock().expect("st lock").cut = true;
            r.kill(Why::Stop);
            return Err(e);
        }
        r.st.lock().expect("st lock").ready = true;
        r.save.notify_one();
        Ok(r)
    }

    async fn acp_handshake(
        &self,
        r: &Arc<Running>,
        s: &Session,
        cwd: &str,
        model: &str,
        rules: Option<&str>,
        servers: &[claude::Server],
    ) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        let unavailable = |e: Value| {
            AppError::unavailable(format!(
                "agy acp: {}",
                e.get("message").and_then(Value::as_str).unwrap_or("error")
            ))
        };
        let hello = self
            .acp_call(r, "initialize", acp::initialize_params())
            .await
            .map_err(unavailable)?;
        r.st.lock().expect("st lock").acp_images = hello
            .pointer("/agentCapabilities/promptCapabilities/image")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mcp = acp::mcp_servers(servers);
        let mut sid: Option<String> = None;
        if s.engine_started {
            match self
                .acp_call(
                    r,
                    "session/resume",
                    acp::session_params(cwd, &mcp, rules, Some(&s.claude_session_id)),
                )
                .await
            {
                Ok(_) => sid = Some(s.claude_session_id.clone()),
                Err(e) if acp::is_lost_session(&e) => {
                    tracing::info!(session = %s.id, "agy session lost; starting a new session with carry-over");
                    store::set_carry_over(pool, &s.id, true).await?;
                }
                Err(e) => return Err(unavailable(e)),
            }
        }
        let sid = match sid {
            Some(x) => x,
            None => {
                let v = self
                    .acp_call(
                        r,
                        "session/new",
                        acp::session_params(cwd, &mcp, rules, None),
                    )
                    .await
                    .map_err(unavailable)?;
                let id = v
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AppError::internal("no agy sessionId"))?
                    .to_string();
                store::set_engine_session(pool, &s.id, &id).await?;
                id
            }
        };
        r.st.lock().expect("st lock").acp_session = Some(sid.clone());
        self.acp_call(
            r,
            "session/set_model",
            json!({"sessionId": sid, "modelId": engine_model_id(model)}),
        )
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn acp_call(
        &self,
        r: &Arc<Running>,
        method: &str,
        params: Value,
    ) -> Result<Value, Value> {
        let (tx, rx) = oneshot::channel();
        let id = {
            let mut st = r.st.lock().expect("st lock");
            st.next_id += 1;
            let id = st.next_id;
            st.waiters.insert(id, tx);
            id
        };
        r.write(acp::request(id, method, params), json!({"call": id}));
        match tokio::time::timeout(ACP_TIMEOUT, rx).await {
            Ok(Ok(v)) => v,
            Ok(Err(_)) => {
                let exit = r.st.lock().expect("st lock").exit.clone();
                let message = exit.map_or_else(
                    || "the process exited".to_string(),
                    |e| format!("the process exited ({e})"),
                );
                Err(json!({ "message": message }))
            }
            Err(_) => Err(json!({"message": format!("{method} timed out")})),
        }
    }

    /// 턴 중간에 끝난 CLI 는 쓴 비용과 토큰을 `result` 로 알리지 못하고 기록 파일에만 남긴다. 그것을 더한다.
    /// 띄우기 직전에도 부른다: 앱과 함께 꺼진 CLI 의 것을 더하고, 새 CLI 가 이어 셀 누적을 적어 둔다.
    async fn settle_usage(&self, engine: Engine, session_id: &str) {
        if engine != Engine::Claude {
            return;
        }
        let settled = async {
            let pool = self.ctx.app_sqlite()?;
            let sid = store::get(pool, session_id).await?.claude_session_id;
            let (last, counted) = tokens::read_record(sid).await?;
            let total = last.as_ref().and_then(|c| c["totalCostUSD"].as_f64());
            store::settle_cost(pool, session_id, total.unwrap_or(0.0)).await?;
            store::settle_tokens(pool, session_id, counted).await
        };
        match settled.await {
            Ok(true) => self.ctx.events.changed("chat"),
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(session = %session_id, error = %e, "cost and tokens not settled")
            }
        }
    }

    async fn on_exit(&self, r: &Arc<Running>, end: Exit) {
        self.detach_if_same(r);
        let exit = end.status;
        let (cut, tripped, busy, open, waiters) = {
            let mut st = r.st.lock().expect("st lock");
            st.exit = exit.clone();
            (
                st.cut,
                st.tripped,
                st.busy,
                (st.busy || st.background > 0) && !st.moving,
                std::mem::take(&mut st.waiters),
            )
        };
        drop(waiters); // 기다리던 ACP 호출은 실패로 끝난다
        let failed = busy && !cut && !tripped;
        if failed && self.park_for_update(r) {
            tracing::info!(session = %r.session_id, "cli ended during its update; resumes after");
            return self.emit(ChatEvent::Closed {
                session_id: r.session_id.clone(),
            });
        }
        if open {
            // 끊고 곧바로 다시 띄웠으면 그 턴의 것이라 건드리지 않는다
            if self.get(&r.session_id).is_none()
                && let Ok(pool) = self.ctx.app_sqlite()
                && let Err(e) = if failed && r.kind == "app" {
                    // 쓰던 글을 남기고 다시 답 받기를 기다린다
                    store::settle_cut_off(pool, &r.session_id).await
                } else {
                    store::end_turn(pool, &r.session_id).await
                }
            {
                tracing::warn!(session = %r.session_id, error = %e, "turn end not saved");
            }
            crate::delegate::on_turn_end(&self.ctx, &r.session_id);
        }
        if failed {
            let detail = tting_task_manager_scrub::scrubbed_line(&end.stderr.join(" "), 400);
            let mut message = "엔진 프로세스가 응답 중에 끝났습니다".to_string();
            if let Some(e) = &exit {
                message.push_str(&format!(" ({e})"));
            }
            if !detail.is_empty() {
                message.push_str(&format!(": {detail}"));
            }
            if let Ok(pool) = self.ctx.app_sqlite() {
                // 첫 턴 중에 앱이 다시 켜져 `--session-id` 로 다시 만들려다 막힌 세션은 다음부터 잇는다
                if let Some(sid) = session_in_use(&detail) {
                    let _ = store::mark_engine_started(pool, &r.session_id, sid).await;
                }
                let _ = store::add_message_at(
                    pool,
                    &r.session_id,
                    "system",
                    &message,
                    json!({"is_error": true}),
                    r.at(),
                )
                .await;
            }
            self.emit(ChatEvent::Error {
                session_id: r.session_id.clone(),
                message,
            });
        }
        self.emit(ChatEvent::Closed {
            session_id: r.session_id.clone(),
        });
    }

    fn guard<T>(&self, session_id: &str, f: impl FnOnce(&mut LoopGuard) -> T) -> T {
        let mut g = self.guards.lock().expect("guards lock");
        f(g.entry(session_id.to_string()).or_default())
    }

    async fn trip(&self, r: &Arc<Running>, t: Trip) -> AppResult<()> {
        {
            let mut st = r.st.lock().expect("st lock");
            if st.tripped {
                return Ok(());
            }
            st.tripped = true;
        }
        self.guards
            .lock()
            .expect("guards lock")
            .remove(&r.session_id);
        let message = t.message();
        store::add_message_at(
            self.ctx.app_sqlite()?,
            &r.session_id,
            "system",
            &message,
            json!({"is_error": true, "loop_break": true}),
            r.at(),
        )
        .await?;
        self.emit(ChatEvent::Error {
            session_id: r.session_id.clone(),
            message,
        });
        self.detach_if_same(r);
        r.kill(Why::Stop);
        Ok(())
    }

    async fn on_tool(
        &self,
        r: &Arc<Running>,
        id: String,
        name: String,
        input: Value,
        parent: Option<String>,
    ) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        r.note_tool(&id, &name, &input);
        let line = claude::step_line(&name, &input);
        let scrubbed: Value =
            serde_json::from_str(&tting_task_manager_scrub::scrub(&input.to_string()))
                .unwrap_or(Value::Null);
        let small = if scrubbed.to_string().len() <= 2000 {
            scrubbed.clone()
        } else if let Some(path) = scrubbed.get("file_path") {
            json!({"file_path": path, "cut": true})
        } else {
            Value::Null
        };
        store::add_message_at(
            pool,
            &r.session_id,
            "tool",
            &line,
            json!({"tool": {"id": id, "name": name, "parent": parent, "input": small}}),
            r.at(),
        )
        .await?;
        self.emit(ChatEvent::Tool {
            session_id: r.session_id.clone(),
            id,
            name: name.clone(),
            input: scrubbed,
            parent,
        });
        if let Some(t) = self.guard(&r.session_id, |g| g.on_call(&r.session_id, &name, &input)) {
            self.trip(r, t).await?;
        }
        Ok(())
    }

    async fn on_tool_result(
        &self,
        r: &Arc<Running>,
        id: String,
        name: String,
        is_error: bool,
        text: &str,
        parent: Option<String>,
        background: Option<bool>,
    ) -> AppResult<()> {
        let pool = self.ctx.app_sqlite()?;
        let created = !is_error && made_files::created_by(&name, text);
        store::mark_tool_result(pool, &r.session_id, &id, is_error, background, created).await?;
        if !is_error {
            made_files::record(&self.ctx, &r.session_id, &id, &name, created).await?;
        }
        if let Some(ran) = r.note_tool_result(&id) {
            let scan = !self.shares_folder(r, &ran);
            self.find_files(r, &id, ran, text, scan);
        }
        self.emit(ChatEvent::ToolResult {
            session_id: r.session_id.clone(),
            id,
            is_error,
            parent,
            background,
        });
        // 자유 대화에서 할 일이 생기면 그 할 일에 귀속
        if !is_error
            && r.kind == "app"
            && matches!(
                name.as_str(),
                "mcp__tting-task-manager__capture" | "mcp__tting-task-manager__run_request"
            )
            && let Some(task) = task_made_by(text)
            && store::link_task(pool, &r.session_id, &task)
                .await
                .unwrap_or(false)
        {
            self.ctx.events.changed("chat");
        }
        if let Some(t) = self.guard(&r.session_id, |g| g.on_result(&name, is_error, text)) {
            self.trip(r, t).await?;
        }
        Ok(())
    }

    /// 흘러나온 글. 쓰던 문단은 앱이 꺼져도 남게 이따금 저장한다.
    async fn on_text(&self, r: &Arc<Running>, text: String) -> AppResult<()> {
        let draft = {
            let mut st = r.st.lock().expect("st lock");
            st.turn_text.push_str(&text);
            st.draft.push_str(&text);
            let due = st.draft_saved.is_none_or(|t| t.elapsed() >= DRAFT_EVERY);
            due.then(|| {
                st.draft_saved = Some(Instant::now());
                st.draft.clone()
            })
        };
        self.emit(ChatEvent::Text {
            session_id: r.session_id.clone(),
            text,
        });
        if let Some(d) = draft.filter(|_| r.kind == "app") {
            store::save_draft(self.ctx.app_sqlite()?, &r.session_id, Some(&d)).await?;
        }
        Ok(())
    }

    /// 문단의 끝을 알려 주지 않는 엔진(Antigravity)의 글을 쓴 때의 자리에 남긴다.
    /// 턴이 끝날 때 한꺼번에 남기면 답 도중에 보낸 말이 그 전에 쓴 글보다 앞에 온다.
    async fn keep_written(&self, r: &Arc<Running>) -> AppResult<()> {
        let text = r.st.lock().expect("st lock").draft.clone();
        if text.trim().is_empty() {
            return Ok(());
        }
        self.on_assistant_text(r, &text).await
    }

    async fn on_assistant_text(&self, r: &Arc<Running>, text: &str) -> AppResult<()> {
        store::add_message_at(
            self.ctx.app_sqlite()?,
            &r.session_id,
            "assistant",
            text,
            json!({}),
            r.at(),
        )
        .await?;
        let saved = {
            let mut st = r.st.lock().expect("st lock");
            st.draft.clear();
            st.draft_saved.take().is_some()
        };
        if saved && r.kind == "app" {
            store::save_draft(self.ctx.app_sqlite()?, &r.session_id, None).await?;
        }
        if let Some(t) = self.guard(&r.session_id, |g| g.on_response(text)) {
            self.trip(r, t).await?;
        }
        Ok(())
    }

    /// 앱 · 플러그인이 정한 승인 도구와 설정의 승인 도구만 카드, 나머지는 즉시 허락.
    async fn gate(&self, r: &Running, tool: &str, input: &Value) -> Gate {
        if claude::tool_matches(&r.deny, tool) {
            return Gate::Refuse;
        }
        if crate::approvals::plugin_needs_card(&self.ctx.plugin_servers(), tool, input)
            && let (Some(t), Some((id, name))) = (self.ctx.plugin_tools(), plugin_tool(tool))
        {
            // 카드를 만들지 못한 까닭은 도구를 불러야 모델에 닿는다. 허용이 없으면 앱 서버가 실행하지 않는다
            return match t.card(id, name, input).await {
                Ok(card) => Gate::Ask(Some(card)),
                Err(_) => Gate::Pass,
            };
        }
        let asks = crate::approvals::needs_card(r.kind == "app", tool, input)
            || claude::tool_matches(&r.ask, tool);
        if asks { Gate::Ask(None) } else { Gate::Pass }
    }

    /// 승인을 기다리게 두고 화면과 알림에 알린다.
    async fn ask_person(&self, r: &Arc<Running>, pending: Pending, mut a: PendingApproval) {
        if let Some(c) = &a.card {
            a.description = Some(c.title.clone());
        }
        self.notify_approval(&r.session_id, &a).await;
        let event = ChatEvent::Approval {
            session_id: r.session_id.clone(),
            request_id: a.request_id.clone(),
            tool: a.tool.clone(),
            input: a.input.clone(),
            description: a.description.clone(),
        };
        let mut st = r.st.lock().expect("st lock");
        st.approvals.insert(a.request_id.clone(), (pending, a));
        drop(st);
        self.emit(event);
    }

    async fn on_claude(&self, r: &Arc<Running>, p: Parsed, parser: &StreamParser) -> AppResult<()> {
        if r.interrupted.load(Ordering::Relaxed) {
            if let Parsed::Result {
                total_cost_usd,
                spent,
                ..
            } = p
            {
                let pool = self.ctx.app_sqlite()?;
                store::settle_cost(pool, &r.session_id, total_cost_usd).await?;
                store::add_tokens(pool, &r.session_id, spent).await?;
                r.interrupted_cost.notify_one();
            }
            return Ok(());
        }
        match p {
            Parsed::Init { session_id } => {
                store::mark_engine_started(self.ctx.app_sqlite()?, &r.session_id, &session_id)
                    .await?;
            }
            Parsed::TextDelta { text } => self.on_text(r, text).await?,
            Parsed::AssistantText { text, parent } => {
                if parent.is_none() {
                    self.on_assistant_text(r, &text).await?;
                }
            }
            Parsed::ToolUse {
                id,
                name,
                input,
                parent,
            } => self.on_tool(r, id, name, input, parent).await?,
            Parsed::ToolResult {
                id,
                name,
                is_error,
                text,
                parent,
                background,
            } => {
                if background {
                    r.st.lock().expect("st lock").background = parser.background.len();
                }
                self.on_tool_result(
                    r,
                    id,
                    name,
                    is_error,
                    &text,
                    parent,
                    background.then_some(true),
                )
                .await?
            }
            Parsed::TaskDone {
                id,
                parent,
                is_error,
            } => {
                r.st.lock().expect("st lock").background = parser.background.len();
                let name =
                    r.st.lock()
                        .expect("st lock")
                        .names
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| "Agent".into());
                self.on_tool_result(r, id, name, is_error, "", parent, Some(false))
                    .await?
            }
            Parsed::Permission {
                request_id,
                tool,
                input,
                description,
            } => match self.gate(r, &tool, &input).await {
                Gate::Ask(card) => {
                    let pending = Pending::Claude {
                        input: input.clone(),
                    };
                    let a = PendingApproval {
                        request_id,
                        tool,
                        input,
                        description,
                        card,
                    };
                    self.ask_person(r, pending, a).await;
                }
                g => {
                    let allow = matches!(g, Gate::Pass);
                    let line = claude::permission_response(&request_id, allow, &input);
                    r.answer(&request_id, line);
                }
            },
            Parsed::OtherControl {
                request_id,
                subtype,
            } => {
                let why = format!("unsupported request: {subtype}");
                r.answer(&request_id, claude::control_error(&request_id, &why));
            }
            Parsed::Result {
                text,
                total_cost_usd,
                turn_cost_usd,
                is_error,
                subtype,
                spent,
            } => {
                let cost = Cost {
                    turn: turn_cost_usd,
                    total: total_cost_usd,
                };
                // 기다리던 말보다 먼저 묻는다: 다음 턴이 시작되기 전의 문맥을 받는다
                self.ask_context(r);
                self.finish_turn(r, text, cost, spent, is_error, subtype)
                    .await?;
            }
            Parsed::Context { context } => {
                store::set_context(self.ctx.app_sqlite()?, &r.session_id, context).await?;
                self.ctx.events.changed("chat");
                if r.kind == "run" {
                    self.ctx.events.changed("runs");
                }
            }
        }
        Ok(())
    }

    /// 문맥이 얼마나, 무엇으로 찼는지 CLI 에 묻는다 (모델을 부르지 않는다). 끊는 중이면 묻지 않는다.
    pub(super) fn ask_context(&self, r: &Arc<Running>) {
        let st = r.st.lock().expect("st lock");
        if !st.cut && !st.tripped && !st.reconnect {
            let id = format!("context-{}", tting_task_manager_base::ids::new_id());
            r.write(claude::context_request(&id), json!({"context": id}));
        }
    }

    async fn on_acp(&self, r: &Arc<Running>, p: AcpIn) -> AppResult<()> {
        match p {
            AcpIn::Response { id, result, error } => {
                let n = id.as_u64().unwrap_or(0);
                let (waiter, is_prompt) = {
                    let mut st = r.st.lock().expect("st lock");
                    let is_prompt = st.prompt_id == Some(n);
                    if is_prompt {
                        st.prompt_id = None;
                    }
                    (st.waiters.remove(&n), is_prompt)
                };
                if let Some(w) = waiter {
                    let _ = w.send(match error {
                        Some(e) => Err(e),
                        None => Ok(result.unwrap_or(Value::Null)),
                    });
                } else if is_prompt {
                    let text = r.st.lock().expect("st lock").turn_text.clone();
                    self.keep_written(r).await?;
                    let (is_error, subtype) = match (&error, &result) {
                        (Some(e), _) => (
                            true,
                            e.get("message").and_then(Value::as_str).map(String::from),
                        ),
                        (None, Some(v)) => (
                            false,
                            v.get("stopReason")
                                .and_then(Value::as_str)
                                .map(String::from),
                        ),
                        _ => (false, None),
                    };
                    let shown = if is_error && text.trim().is_empty() {
                        subtype.clone().unwrap_or_default()
                    } else {
                        text
                    };
                    let spent = result
                        .as_ref()
                        .map_or_else(Spent::default, |v| Spent::of_acp(&v["usage"]));
                    self.finish_turn(r, shown, Cost::default(), spent, is_error, subtype)
                        .await?;
                }
            }
            AcpIn::Context { used, size } => {
                let new = r.st.lock().expect("st lock").context.replace((used, size))
                    != Some((used, size));
                if new {
                    let context = Context {
                        tokens: used,
                        max: Some(size),
                        parts: None,
                    };
                    store::set_context(self.ctx.app_sqlite()?, &r.session_id, context).await?;
                }
            }
            AcpIn::Text { text } => self.on_text(r, text).await?,
            AcpIn::Tool { id, name, input } => {
                self.keep_written(r).await?;
                self.on_tool(r, id, name, input, None).await?
            }
            AcpIn::ToolDone {
                id,
                name,
                is_error,
                text,
            } => {
                self.on_tool_result(r, id, name, is_error, &text, None, None)
                    .await?
            }
            AcpIn::Permission {
                id,
                tool,
                input,
                title,
                options,
            } => {
                let rid = acp::id_text(&id);
                let respond = |allow| {
                    let option = acp::permission_option(&options, allow);
                    acp::respond(&id, acp::permission_result(option))
                };
                match self.gate(r, &tool, &input).await {
                    Gate::Ask(card) => {
                        let a = PendingApproval {
                            request_id: rid,
                            tool,
                            input,
                            description: title,
                            card,
                        };
                        self.ask_person(r, Pending::Acp { id, options }, a).await;
                    }
                    g => r.answer(&rid, respond(matches!(g, Gate::Pass))),
                }
            }
            AcpIn::OtherRequest { id, method } => {
                let why = format!("unsupported request: {method}");
                r.answer(&acp::id_text(&id), acp::respond_error(&id, -32601, &why));
            }
        }
        Ok(())
    }

    /// 그 사이 같은 폴더에서 다른 대화도 명령을 돌렸으면 누가 만든 파일인지 알 수 없다.
    fn shares_folder(&self, r: &Arc<Running>, ran: &Ran) -> bool {
        let all = self.running.lock().expect("running lock");
        all.values().any(|o| {
            o.kind == "app" && !Arc::ptr_eq(o, r) && ran.shares(&o.cwd) && o.ran_since(ran.since())
        })
    }

    fn find_files(&self, r: &Arc<Running>, tool_id: &str, ran: Ran, output: &str, scan: bool) {
        let (ctx, session, id) = (self.ctx.clone(), r.session_id.clone(), tool_id.to_owned());
        let output = output.to_owned();
        tokio::spawn(async move {
            if let Err(e) = made_files::record_ran(&ctx, &session, &id, ran, output, scan).await {
                tracing::warn!(session = %session, error = %e, "files of a command not recorded");
            }
        });
    }

    async fn finish_turn(
        &self,
        r: &Arc<Running>,
        text: String,
        cost: Cost,
        spent: Spent,
        is_error: bool,
        subtype: Option<String>,
    ) -> AppResult<()> {
        let open = {
            let st = r.st.lock().expect("st lock");
            !st.cut && !st.tripped && (st.reconnect || !st.queue.is_empty() || st.background > 0)
        };
        let cost_usd = store::finish_turn_at(
            self.ctx.app_sqlite()?,
            &r.session_id,
            cost,
            spent,
            open,
            Some(r.at()),
        )
        .await?;
        let left = {
            let mut st = r.st.lock().expect("st lock");
            st.left.retain(|(_, ran)| ran.age() < LEFT_FOR);
            st.left.clone()
        };
        for (id, ran) in left {
            self.find_files(r, &id, ran, "", false);
        }
        let (cut, continues, reconnect) = {
            let mut st = r.st.lock().expect("st lock");
            st.busy = false;
            for id in st.approvals.drain().map(|(id, _)| id) {
                self.ctx
                    .events
                    .resolved(&approval_subject(&r.session_id, &id));
            }
            let cut = st.cut || st.tripped;
            // 배경 작업이 남아 있으면 그것이 끝난 뒤의 턴에서 다시 띄운다
            let reconnect = st.reconnect && !cut && st.background == 0;
            (
                cut,
                reconnect || !st.queue.is_empty() || st.background > 0,
                reconnect,
            )
        };
        if !cut {
            // 이벤트보다 먼저 남긴다: `done` 을 받고 표시(`runs.live`)를 읽는 화면이 「답 옴」을 본다.
            // 남기지 못해도 턴은 끝난 것으로 알린다
            if let Err(e) =
                store::mark_answered(self.ctx.app_sqlite()?, &r.session_id, is_error).await
            {
                tracing::warn!(session = %r.session_id, error = %e, "answer end time not saved");
            }
            self.emit(ChatEvent::Done {
                session_id: r.session_id.clone(),
                text,
                cost_usd,
                is_error,
                subtype,
                continues,
            });
        }
        if reconnect {
            self.reconnect(r);
            return Ok(());
        }
        // 기다리던 발화를 이어 보낸다
        let next = r.st.lock().expect("st lock").queue.pop_front();
        if let Some(n) = next {
            store::begin_turn(self.ctx.app_sqlite()?, &r.session_id, n.seq).await?;
            self.dispatch(r, n);
        } else if !continues {
            crate::delegate::on_turn_end(&self.ctx, &r.session_id);
        }
        Ok(())
    }

    /// 다시 인가 뒤: 프로세스를 내리고(cut) 새 `--mcp-config` 로 띄워 `session-resume-after-authorize` 로 이어 간다.
    /// stdout 처리 태스크 안에서 불리므로 따로 돈다.
    fn reconnect(&self, r: &Arc<Running>) {
        let queued: Vec<Prompt> = {
            let mut st = r.st.lock().expect("st lock");
            st.reconnect = false;
            st.queue.drain(..).collect()
        };
        let eng = engine(&self.ctx);
        let id = r.session_id.clone();
        tokio::spawn(async move {
            eng.cut_to_resume(&id).await;
            let msg = eng.ctx.skills.get().render(
                "delegated-runs/session-resume-after-authorize",
                "message",
                &tting_task_manager_skills::Slots::new(),
            );
            let msg = match msg {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!(error = %e, "session-resume-after-authorize skill missing");
                    eng.give_up(&id).await;
                    return;
                }
            };
            if let Err(e) = eng.send(&id, &msg, json!({"auto": "authorize"})).await {
                tracing::warn!(session = %id, error = %e, "restart after authorize failed");
                eng.give_up(&id).await;
                return;
            }
            if let Some(nr) = eng.get(&id) {
                for q in queued {
                    eng.dispatch(&nr, q);
                }
            }
        });
    }

    pub fn approve(&self, session_id: &str, request_id: &str, allow: bool) -> AppResult<()> {
        let r = self
            .get(session_id)
            .ok_or_else(|| AppError::not_found(format!("running conversation {session_id}")))?;
        {
            let mut st = r.st.lock().expect("st lock");
            let (pending, asked) = st
                .approvals
                .remove(request_id)
                .ok_or_else(|| AppError::not_found(format!("approval request {request_id}")))?;
            if allow {
                self.let_through(session_id, asked);
            }
            let line = match pending {
                Pending::Claude { input } => claude::permission_response(request_id, allow, &input),
                Pending::Acp { id, options } => {
                    let option = acp::permission_option(&options, allow);
                    acp::respond(&id, acp::permission_result(option))
                }
            };
            r.answer(request_id, line);
        }
        self.ctx
            .events
            .resolved(&approval_subject(session_id, request_id));
        self.emit(ChatEvent::ApprovalAnswered {
            session_id: session_id.into(),
            request_id: request_id.into(),
        });
        Ok(())
    }

    /// 플러그인 도구는 허용한 호출만 앱 서버가 실행한다.
    fn let_through(&self, session_id: &str, asked: PendingApproval) {
        let (Some(card), Some(t)) = (asked.card, self.ctx.plugin_tools()) else {
            return;
        };
        let Some((plugin, tool)) = plugin_tool(&asked.tool) else {
            return;
        };
        t.approve(Approved {
            session: session_id.into(),
            plugin: plugin.into(),
            tool: tool.into(),
            args: asked.input,
            stamp: card.stamp,
        });
    }

    /// 승인을 기다리는 도구 호출을 알림으로 남긴다. 답하거나 그 턴이 끝나면 읽음이 된다.
    async fn notify_approval(&self, session_id: &str, a: &PendingApproval) {
        let task = match self.ctx.app_sqlite() {
            Ok(db) => store::get(db, session_id)
                .await
                .ok()
                .and_then(|s| s.task_id),
            Err(_) => None,
        };
        let route = match task {
            Some(t) => {
                json!({"screen": "rooms", "task": tting_task_manager_base::refs::to_ref(&t)})
            }
            None => json!({"screen": "chats", "session": session_id}),
        };
        // 화면에는 도구의 내부 이름(`mcp__<서버>__`) 대신 무엇을 묻는지 적는다
        let name = a.tool.rsplit("__").next().unwrap_or(&a.tool);
        let (key, vars) = match (&a.card, name) {
            (Some(c), _) => (
                "server.notice.approval_card",
                json!({"plugin": c.from, "title": c.title}),
            ),
            (None, "run_request") => ("server.notice.approval_run", json!({})),
            _ => ("server.notice.approval_needed", json!({"tool": name})),
        };
        self.ctx.events.notice_about(
            &approval_subject(session_id, &a.request_id),
            tting_task_manager_server_kit::NoticeLevel::Info,
            key,
            vars,
            Some(route),
        );
    }

    pub async fn stop_deleted(&self) -> AppResult<()> {
        let ids = self.processes().into_iter().map(|p| p.session).collect();
        for id in store::deleted_of(self.ctx.app_sqlite()?, ids).await? {
            self.stop(&id);
        }
        Ok(())
    }

    /// 멈춤. 맵에서 즉시 떼고 끊는다 (`error`/`done` 은 내지 않는다).
    pub fn stop(&self, session_id: &str) -> bool {
        match self.detach(session_id) {
            Some(r) => {
                let asked: Vec<String> = {
                    let mut st = r.st.lock().expect("st lock");
                    st.cut = true;
                    st.queue.clear();
                    st.approvals.keys().cloned().collect()
                };
                for id in asked {
                    let subject = approval_subject(session_id, &id);
                    self.ctx.events.resolved(&subject);
                }
                r.kill(Why::Stop);
                true
            }
            None => false,
        }
    }

    /// 끊고 끝날 때까지 기다린다 (`cut=true` → 실패/완료 이벤트 없음).
    pub async fn cut_and_wait(&self, session_id: &str) -> bool {
        let cut = self.detach(session_id);
        if let Some(r) = &cut {
            let why = {
                let mut st = r.st.lock().expect("st lock");
                st.cut = true;
                if st.moving { Why::Move } else { Why::Stop }
            };
            r.kill(why);
        }
        self.wait_left(session_id).await;
        cut.is_some()
    }

    /// 곧 `send` 로 이어 갈 세션을 끊는다. 잇지 못하면 `give_up` 으로 그 턴을 끝낸다.
    async fn cut_to_resume(&self, session_id: &str) {
        if let Some(r) = self.get(session_id) {
            r.st.lock().expect("st lock").moving = true;
        }
        self.cut_and_wait(session_id).await;
    }

    async fn give_up(&self, session_id: &str) {
        if let Ok(pool) = self.ctx.app_sqlite()
            && let Err(e) = store::end_turn(pool, session_id).await
        {
            tracing::warn!(session = %session_id, error = %e, "turn end not saved");
        }
        crate::delegate::on_turn_end(&self.ctx, session_id);
    }

    /// Restart session: 응답 중이면 cut 후 끝나길 기다리고, 스킬을 다시 읽고, `message` 로 이어 간다.
    /// 유휴면 끊기만 하고 `message` 가 있으면 보낸다 (다음 발화가 `--resume` + 최신 시스템 프롬프트).
    pub async fn restart(
        self: &Arc<Self>,
        session_id: &str,
        message: Option<&str>,
        meta: Value,
    ) -> AppResult<bool> {
        let was_busy = self.is_busy(session_id);
        match message {
            Some(_) => self.cut_to_resume(session_id).await,
            None => drop(self.cut_and_wait(session_id).await),
        }
        self.guard(session_id, |g| g.reset_calls());
        self.ctx.skills.reload();
        if let Some(m) = message
            && let Err(e) = self.send(session_id, m, meta).await
        {
            self.give_up(session_id).await;
            return Err(e);
        }
        Ok(was_busy)
    }

    /// 계정 전환 전: 실행 중인 Claude 프로세스를 모두 cut (agy 제외). 끊은 세션 목록을 돌려준다.
    pub async fn hold(&self) -> Vec<String> {
        let ids: Vec<(String, bool)> = self
            .running
            .lock()
            .expect("running lock")
            .values()
            .filter(|r| r.engine == Engine::Claude)
            .map(|r| (r.session_id.clone(), r.busy()))
            .collect();
        let mut cut = Vec::new();
        for (id, busy) in ids {
            if busy {
                self.cut_to_resume(&id).await;
                cut.push(id);
            } else {
                self.cut_and_wait(&id).await;
            }
        }
        cut
    }

    pub fn reap_idle(&self, idle: Duration) -> Vec<String> {
        let victims: Vec<String> = self
            .running
            .lock()
            .expect("running lock")
            .values()
            .filter(|r| !r.busy() && r.idle_for() >= idle)
            .map(|r| r.session_id.clone())
            .collect();
        for v in &victims {
            self.stop(v);
        }
        victims
    }

    /// 계정 전환 뒤: 끊었던 세션을 이어 간다 (다음 프로세스는 `--resume`).
    pub async fn resume_after_switch(
        self: &Arc<Self>,
        ids: &[String],
        message: &str,
    ) -> Vec<String> {
        let mut ok = Vec::new();
        for id in ids {
            match self
                .send(id, message, json!({"auto": "account_switch"}))
                .await
            {
                Ok(()) => ok.push(id.clone()),
                Err(e) => {
                    tracing::warn!(session = %id, error = %e, "resume after account switch failed");
                    self.give_up(id).await;
                }
            }
        }
        ok
    }

    /// 다른 엔진으로 넘긴다 (work_handoff): 끊고, 모델을 바꾸고, 이월 표시. 다음 발화가 새 엔진에서 이어 간다.
    pub async fn handoff(self: &Arc<Self>, session_id: &str, model: &str) -> AppResult<()> {
        self.cut_to_resume(session_id).await;
        store::switch_engine(self.ctx.app_sqlite()?, session_id, model).await
    }
}

/// 계정 전환이 끊고 이어 갈 세션 = 이 엔진의 Claude 세션.
pub(crate) struct EngineHolder(pub Arc<ChatEngine>);

#[async_trait::async_trait]
impl Holder for EngineHolder {
    async fn hold(&self) -> Vec<String> {
        self.0.hold().await
    }
    async fn resume(&self, ids: &[String], message: &str) -> Vec<String> {
        self.0.resume_after_switch(ids, message).await
    }
}

#[cfg(test)]
mod tests {
    use super::session_in_use;

    #[test]
    fn the_session_id_comes_out_of_the_in_use_error() {
        assert_eq!(
            session_in_use(
                "Error: Session ID 376418a5-6673-4e26-95fb-2bb36762168f is already in use."
            ),
            Some("376418a5-6673-4e26-95fb-2bb36762168f")
        );
        assert_eq!(session_in_use("Error: rate limited"), None);
        assert_eq!(session_in_use("Session ID  is already in use"), None);
    }
}
