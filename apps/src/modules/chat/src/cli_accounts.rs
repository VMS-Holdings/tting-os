//! Coding Agent 여러 계정: 로그인 보관 · 더하기 · 전환 · 사용량.
//!
//! - 보관한 로그인은 앱의 비밀 저장소 `agents/<제공자>/<계정 id>` 에만 둔다. 다른 도구가 남긴 파일은 읽지 않는다.
//! - 바깥 CLI 호출은 전부 [`Runner`] 뒤에 둔다. 시험은 임시 HOME + 가짜 Runner 를 쓴다 (실제 키체인·홈은 건드리지 않는다).
//! - `agy logout` 은 절대 부르지 않는다 (서버 쪽 토큰이 무효가 된다).
//! - 사용량은 지금 쓰는 계정만 조회한다. 보관한 로그인으로 부르면 갱신 토큰이 바뀌어 보관본이 깨진다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tting_task_manager_platform::ClaudeHome;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;
use tting_task_manager_base::chat_models::Engine;
use tting_task_manager_base::hash::sha256_hex;
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_secrets::{SecretKey, SecretStore, SecretString};

mod installs;
mod live;
mod login;
mod updates;
mod usage;

pub use updates::{CliUpdates, LiveWeb, News, Web};
pub use usage::{PollPlan, READABLE, UsageCache, UsagePoller, providers_view, view_id};

pub const PROVIDERS: [&str; 4] = ["claude", "antigravity", "codex", "grok"];
/// 로그인을 보관했다가 바꿔 끼울 수 있는 제공자.
const KEEPABLE: [&str; 3] = ["claude", "antigravity", "codex"];

/// 사용자 홈. 시험·점검은 `TTING_TASK_MANAGER_AGENT_HOME` 으로 다른 곳을 가리킨다.
#[derive(Debug, Clone)]
pub struct Home {
    pub root: PathBuf,
    pub claude: ClaudeHome,
}

impl Home {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            claude: ClaudeHome::at(&root, None),
            root,
        }
    }
    /// 실제 홈 (또는 `TTING_TASK_MANAGER_AGENT_HOME`).
    fn real() -> Self {
        match tting_task_manager_platform::agent_home_override() {
            Some(p) => Self::new(p),
            None => Self {
                root: tting_task_manager_platform::user_home(),
                claude: ClaudeHome::from_env(),
            },
        }
    }
    fn is_override() -> bool {
        tting_task_manager_platform::agent_home_override().is_some()
    }
    pub fn claude_json(&self) -> PathBuf {
        self.claude.json.clone()
    }
    pub fn codex_dir(&self) -> PathBuf {
        self.root.join(".codex")
    }
}

#[derive(Debug, Clone, Default)]
pub struct Out {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// 바깥 CLI 경계 (`security` · `claude` · `agy` · `codex`).
#[async_trait]
pub trait Runner: Send + Sync {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> AppResult<Out>;
    /// 환경 변수를 더해 실행한다. 따로 로그인할 때 설정 폴더를 바꿔 준다.
    async fn run_env(
        &self,
        bin: &str,
        args: &[String],
        _env: &[(&str, String)],
        timeout: Duration,
    ) -> AppResult<Out> {
        self.run(bin, args, None, timeout).await
    }
    fn has(&self, bin: &str) -> bool;
    fn path(&self, _bin: &str) -> Option<PathBuf> {
        None
    }
    fn has_keychain(&self) -> bool {
        true
    }
    fn has_desktop(&self, _provider: &str) -> bool {
        false
    }
}

/// 실제 실행. `TTING_TASK_MANAGER_AGENT_HOME` 이 있으면 자식의 HOME 도 그곳으로.
struct LiveRunner {
    home: Option<PathBuf>,
    /// 자식의 작업 폴더 (CLI 가 작업 폴더마다 남기는 기록이 한곳에만 생기게).
    cwd: Option<PathBuf>,
}

impl LiveRunner {
    async fn spawn(
        &self,
        bin: &str,
        args: &[String],
        env: &[(&str, String)],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> AppResult<Out> {
        let path = tting_task_manager_platform::resolve_bin(bin);
        let mut cmd = tokio::process::Command::new(&path);
        tting_task_manager_platform::prepare_tokio_command(&mut cmd);
        cmd.args(args)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .env(
                "PATH",
                tting_task_manager_platform::user_path(std::env::var_os("PATH").as_deref()),
            )
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(h) = &self.home {
            cmd.env("HOME", h);
        }
        if let Some(d) = self.cwd.as_deref().filter(|d| d.is_dir()) {
            cmd.current_dir(d);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::unavailable(format!("{bin} failed to start: {e}")))?;
        if let (Some(text), Some(mut si)) = (stdin, child.stdin.take()) {
            let _ = si.write_all(text.as_bytes()).await;
            let _ = si.flush().await;
            drop(si);
        }
        let out = tokio::time::timeout(timeout, child.wait_with_output())
            .await
            .map_err(|_| AppError::unavailable(format!("{bin} timed out")))?
            .map_err(AppError::internal)?;
        Ok(Out {
            ok: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }
}

#[async_trait]
impl Runner for LiveRunner {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> AppResult<Out> {
        self.spawn(bin, args, &[], stdin, timeout).await
    }
    async fn run_env(
        &self,
        bin: &str,
        args: &[String],
        env: &[(&str, String)],
        timeout: Duration,
    ) -> AppResult<Out> {
        self.spawn(bin, args, env, None, timeout).await
    }
    fn has(&self, bin: &str) -> bool {
        self.path(bin).is_some()
    }
    fn path(&self, bin: &str) -> Option<PathBuf> {
        Some(tting_task_manager_platform::resolve_bin(bin)).filter(|p| p.is_absolute())
    }
    fn has_keychain(&self) -> bool {
        tting_task_manager_platform::has_security_cli()
    }
    fn has_desktop(&self, provider: &str) -> bool {
        use tting_task_manager_platform::DesktopApp;
        let app = match provider {
            "claude" => DesktopApp::Claude,
            "antigravity" => DesktopApp::Antigravity,
            _ => return false,
        };
        tting_task_manager_platform::has_desktop_app(app)
    }
}

fn argv(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// 원자적 쓰기 (같은 폴더 임시 파일 → rename, 0600).
fn write_private(p: &Path, text: &str) -> AppResult<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(AppError::internal)?;
    }
    let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(AppError::internal)?;
    let _ = tting_task_manager_platform::set_private_permissions(&tmp);
    std::fs::rename(&tmp, p).map_err(AppError::internal)
}

static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").expect("re"));

fn find_email(text: &str) -> Option<String> {
    EMAIL_RE.find(text).map(|m| m.as_str().to_lowercase())
}

/// 전환 중 끊고 이어 갈 세션 (실제는 ChatEngine).
#[async_trait]
pub trait Holder: Send + Sync {
    /// 실행 중인 Claude 세션을 끊는다 (agy 제외). 응답 중이던 세션 id.
    async fn hold(&self) -> Vec<String>;
    /// 끊었던 세션을 `--resume` 으로 다시 띄우고 `message` 를 보낸다. 이어 간 세션 id.
    async fn resume(&self, ids: &[String], message: &str) -> Vec<String>;
}

/// 대화 · Run · 판정을 맡길 수 있는 CLI 와 그 제공자.
pub(crate) const WORKERS: [(Engine, &str); 2] =
    [(Engine::Claude, "claude"), (Engine::Agy, "antigravity")];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CliState {
    pub id: Engine,
    pub installed: bool,
    /// 같은 회사의 데스크탑 앱은 깔려 있다. CLI 는 따로 설치한다.
    pub desktop: bool,
    pub signed_in: bool,
    /// CLI 가 제때 답하지 않아 로그인했는지 모른다.
    #[serde(skip)]
    pub unsure: bool,
    /// API 키나 클라우드 계정으로 쓰면 이름이 없다.
    pub account: Option<String>,
    /// 앱이 브라우저 로그인을 띄울 수 있다. 아니면 터미널에서 로그인한다.
    pub can_login: bool,
    pub waiting: bool,
}

/// 로그인한 사람. `id` 는 제공자가 주는 계정 식별값에서 만든다 (조직마다 다르다).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    pub id: String,
    pub email: Option<String>,
    pub org: Option<String>,
}

impl Who {
    fn new(identity: &str, email: Option<String>, org: Option<String>) -> Self {
        Self {
            id: sha256_hex(identity)[..16].to_string(),
            email,
            org,
        }
    }
    pub fn name(&self) -> String {
        self.email.clone().unwrap_or_else(|| self.id.clone())
    }
}

/// 비밀 저장소에 두는 한 계정.
#[derive(Clone, Serialize, Deserialize)]
pub struct Kept {
    pub who: Who,
    login: String,
    /// 키체인 항목의 계정 이름. CLI 가 이 이름으로 찾는다.
    #[serde(default)]
    acct: Option<String>,
    /// Claude: `~/.claude.json` 의 `oauthAccount`.
    #[serde(default)]
    profile: Value,
}

/// 브라우저에서 끝나기를 기다리는 로그인.
struct Waiting {
    since: DateTime<Utc>,
    cancel: Arc<Notify>,
}

#[derive(Default)]
struct State {
    loaded: bool,
    kept: BTreeMap<&'static str, Vec<Who>>,
    /// agy 는 파일로 알 수 없어 `agy login --status` 로 읽어 둔 것.
    agy: Option<Who>,
    waiting: BTreeMap<&'static str, Waiting>,
    /// 앱이 마지막으로 바꿔 끼운 Claude 계정 ([`ClaudeWatch`] 가 바깥 전환과 가른다).
    switched_to: Option<String>,
}

/// 계정 보관 · 전환 · 사용량의 바깥 경계 묶음.
#[derive(Clone)]
pub struct Accounts {
    pub home: Home,
    pub runner: Arc<dyn Runner>,
    secrets: Arc<dyn SecretStore>,
    state: Arc<Mutex<State>>,
}

fn key_of(provider: &str, id: &str) -> AppResult<SecretKey> {
    SecretKey::parse(&format!("agents/{}/{id}", view_id(provider)))
}

fn no_account(id: &str) -> AppError {
    AppError::not_found(format!("no saved login for account {id}"))
        .with_key("server.error.agent_account_missing", Default::default())
}

impl Accounts {
    pub fn new(home: Home, runner: Arc<dyn Runner>, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            home,
            runner,
            secrets,
            state: Arc::default(),
        }
    }

    pub fn live_in(cwd: impl Into<PathBuf>, secrets: Arc<dyn SecretStore>) -> Self {
        let runner = LiveRunner {
            home: Home::is_override().then(|| Home::real().root),
            cwd: Some(cwd.into()),
        };
        Self::new(Home::real(), Arc::new(runner), secrets)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("accounts state")
    }

    /// 비밀 저장소에서 보관한 계정을 한 번 읽어 둔다.
    pub async fn load(&self) -> AppResult<()> {
        if self.state().loaded {
            return Ok(());
        }
        self.recover_agy().await?;
        let mut kept: BTreeMap<&'static str, Vec<Who>> = BTreeMap::new();
        for p in KEEPABLE {
            for k in self
                .secrets
                .list(&format!("agents/{}/", view_id(p)))
                .await?
            {
                if let Some(v) = self.read_kept(&k).await? {
                    kept.entry(p).or_default().push(v.who);
                }
            }
        }
        let mut s = self.state();
        s.kept = kept;
        s.loaded = true;
        Ok(())
    }

    async fn read_kept(&self, k: &SecretKey) -> AppResult<Option<Kept>> {
        let v = self.secrets.get(k).await?;
        Ok(v.and_then(|v| serde_json::from_str(v.expose()).ok()))
    }

    async fn keep(&self, provider: &'static str, v: &Kept) -> AppResult<()> {
        let k = key_of(provider, &v.who.id)?;
        let text = serde_json::to_string(v).map_err(AppError::internal)?;
        let same = self.secrets.get(&k).await?;
        if same.is_none_or(|s| s.expose() != text) {
            self.secrets.set(&k, SecretString::new(text)).await?;
        }
        let mut s = self.state();
        let list = s.kept.entry(provider).or_default();
        list.retain(|w| w.id != v.who.id);
        list.push(v.who.clone());
        Ok(())
    }

    /// 지금 쓰는 로그인을 보관한다. CLI 가 갱신한 토큰도 이것으로 보관본에 옮긴다.
    async fn keep_current(&self, provider: &'static str) -> AppResult<()> {
        let live = self.live(provider).await?;
        if let (Some(who), Some(login)) = (self.current(provider), live::login_of(provider, &live))
        {
            let kept = Kept {
                who,
                login,
                acct: live.acct,
                profile: live.profile,
            };
            self.keep(provider, &kept).await?;
        }
        Ok(())
    }

    /// 보관한 계정이 하나라도 있을 때만 보관본을 새 토큰으로 맞춘다.
    async fn keep_fresh(&self, provider: &str) {
        let Some(p) = KEEPABLE.into_iter().find(|p| *p == provider) else {
            return;
        };
        if self.state().kept.get(p).is_none_or(Vec::is_empty) {
            return;
        }
        if let Err(e) = self.keep_current(p).await {
            tracing::warn!(provider = p, error = %e, "saved login not refreshed");
        }
    }

    /// 보관한 계정과 지금 쓰는 계정.
    fn accounts_of(&self, provider: &str) -> Vec<Who> {
        let mut v = self.state().kept.get(provider).cloned().unwrap_or_default();
        if let Some(now) = self.current(provider)
            && !v.iter().any(|w| w.id == now.id)
        {
            v.push(now);
        }
        v.sort_by_key(|w| (w.name(), w.org.clone()));
        v
    }

    /// 일을 맡길 수 있는 CLI 마다 이 컴퓨터에서 쓸 수 있는지. 로그인한 계정을 이미 알면 CLI 를 부르지 않는다.
    pub async fn clis(&self) -> Vec<CliState> {
        let mut out = Vec::new();
        for (engine, provider) in WORKERS {
            let installed = self.installed(provider);
            let asked = match engine {
                _ if !installed => Ok(false),
                _ if self.current(provider).is_some() => Ok(true),
                Engine::Claude => self.claude_auth().await,
                Engine::Agy => self.refresh_who(provider).await,
            };
            let who = self.current(provider).filter(|_| installed);
            out.push(CliState {
                id: engine,
                installed,
                desktop: self.runner.has_desktop(provider),
                signed_in: *asked.as_ref().unwrap_or(&false),
                unsure: asked.is_err(),
                account: who.map(|w| w.name()),
                can_login: self.switchable(provider),
                waiting: self.waiting_since(provider).is_some(),
            });
        }
        out
    }

    pub(crate) fn installed(&self, provider: &str) -> bool {
        self.runner.has(match provider {
            "antigravity" => "agy",
            other => other,
        })
    }

    /// 보관한 로그인만 지운다. 지금 쓰는 계정은 지우지 않는다.
    pub async fn remove_account(&self, provider: &'static str, id: &str) -> AppResult<()> {
        self.load().await?;
        if self.current(provider).is_some_and(|w| w.id == id) {
            return Err(AppError::conflict("cannot remove the account in use")
                .with_key("server.error.agent_account_in_use", Default::default()));
        }
        self.secrets.delete(&key_of(provider, id)?).await?;
        if let Some(v) = self.state().kept.get_mut(provider) {
            v.retain(|w| w.id != id);
        }
        Ok(())
    }

    /// 고른 계정으로 바꾼다. Claude 는 실행 중 세션을 끊었다가(hold) 실패해도 이어 간다.
    pub async fn switch(
        &self,
        provider: &'static str,
        id: &str,
        holder: &dyn Holder,
        resume_message: &str,
    ) -> AppResult<Value> {
        self.load().await?;
        self.not_waiting(provider)?;
        let target = self
            .read_kept(&key_of(provider, id)?)
            .await?
            .ok_or_else(|| no_account(id))?;
        let from = self.current(provider).map(|w| w.id);
        let claude = provider == "claude";
        let held = if claude { holder.hold().await } else { vec![] };
        let res = self.swap(provider, &target).await;
        let resumed = if claude {
            holder.resume(&held, resume_message).await
        } else {
            vec![]
        };
        res?;
        Ok(json!({
            "provider": provider, "account": id, "name": target.who.name(),
            "from": from, "held": held, "resumed": resumed,
        }))
    }

    /// 지금 로그인을 보관하고 `target` 을 끼운다. 끼운 뒤 CLI 가 말하는 계정이 다르면 되돌린다.
    async fn swap(&self, provider: &'static str, target: &Kept) -> AppResult<()> {
        let before = self.live(provider).await?;
        let from = self.current(provider);
        self.keep_current(provider).await?;
        let put = async {
            self.state().switched_to = Some(target.who.id.clone());
            self.put_live(provider, &live::with_login(provider, &before, target)?)
                .await?;
            self.check(provider, &target.who).await
        };
        if let Err(e) = put.await {
            tracing::warn!(provider, error = %e, "account switch failed; rolling back");
            self.state().switched_to = from.as_ref().map(|w| w.id.clone());
            let name = target.who.name();
            return Err(
                match self.put_back(provider, &before, from.as_ref()).await {
                    Ok(()) if e.key().is_some() => e,
                    Ok(()) => e.keyed("server.error.agent_switch_failed", "account", name),
                    Err(b) => {
                        tracing::error!(provider, error = %b, "previous login not restored");
                        b.keyed("server.error.agent_switch_signed_out", "account", name)
                    }
                },
            );
        }
        if provider == "antigravity" {
            self.state().agy = Some(target.who.clone());
        }
        Ok(())
    }
}

/// 되돌리기를 다시 해 보기까지 쉬는 시간.
const BACK_AGAIN: [Duration; 2] = [Duration::from_millis(500), Duration::from_secs(2)];

impl Accounts {
    /// 원래 로그인으로 되돌리고, CLI 가 그 계정으로 로그인돼 있다고 할 때까지 본다.
    /// 끊은 대화는 그 뒤에 이어 간다: 로그인이 없는 채로 이으면 그 자리에서 멈춘다.
    async fn put_back(
        &self,
        provider: &'static str,
        before: &live::Live,
        from: Option<&Who>,
    ) -> AppResult<()> {
        let mut waits = BACK_AGAIN.into_iter();
        loop {
            let back = async {
                self.put_live(provider, before).await?;
                match from {
                    Some(who) => self.check(provider, who).await,
                    None => Ok(()),
                }
            };
            let Err(e) = back.await else {
                return Ok(());
            };
            let Some(wait) = waits.next() else {
                return Err(e);
            };
            tracing::warn!(provider, error = %e, "previous login not confirmed; trying again");
            tokio::time::sleep(wait).await;
        }
    }
}

/// 앱 밖(터미널) 전환 감지: 지금 로그인한 Claude 계정이 바뀌었고 앱이 바꾼 것이 아니다.
#[derive(Debug, Default)]
pub struct ClaudeWatch {
    pub last: Option<String>,
    started: bool,
}

impl ClaudeWatch {
    /// 바뀌었으면 `(이전, 지금)`. 첫 호출은 기준만 잡는다.
    pub fn poll(&mut self, acc: &Accounts) -> Option<(Option<String>, Option<String>)> {
        let now = acc.current("claude").map(|w| w.id);
        let first = !std::mem::replace(&mut self.started, true);
        let prev = std::mem::replace(&mut self.last, now.clone());
        if first || now == prev || (now.is_some() && now == acc.state().switched_to) {
            return None;
        }
        Some((prev, now))
    }
}
