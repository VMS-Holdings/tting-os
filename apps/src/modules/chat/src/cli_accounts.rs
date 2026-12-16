//! Coding Agent 멀티 계정: 계정 사본 · 전환 · 사용량.
//!
//! - 파일 위치는 전부 [`Home`] 아래, `security`·`agy`·`claude`·`codex` 호출은 전부 [`Runner`] 뒤에 둔다.
//!   시험은 임시 HOME + 가짜 Runner 를 쓴다 (실제 키체인·홈은 건드리지 않는다).
//! - `agy logout` 은 절대 부르지 않는다 (서버 쪽 토큰이 무효가 된다).
//! - 사용량은 Primary 계정만 조회하고, 비활성 계정은 마지막 캐시를 "기준 시각" 과 함께 보여 준다.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use regex::Regex;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tting_os_base::{AppError, AppResult};

mod usage;

pub use usage::{PollPlan, READABLE, UsageCache, UsagePoller, providers_view, view_id};

/// Claude Code 의 실제 로그인 키체인 항목. 사본은 `<이것>@<이름>`.
const CLAUDE_SERVICE: &str = "Claude Code-credentials";
/// Antigravity(agy) 실제 로그인 키체인 항목. 사본은 `gemini@<이름>`.
const AGY_SERVICE: &str = "gemini";
/// 우리가 전환 중임을 알리는 표식 (`~/.claude-auth/tting-os-switch.json`).
const SWITCH_MARKER: &str = "tting-os-switch.json";

pub const PROVIDERS: [&str; 4] = ["claude", "antigravity", "codex", "grok"];

/// 사용자 홈. 시험·점검은 `TTING_OS_AGENT_HOME` 으로 다른 곳을 가리킨다.
#[derive(Debug, Clone)]
pub struct Home {
    pub root: PathBuf,
}

impl Home {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    /// 실제 홈 (또는 `TTING_OS_AGENT_HOME`).
    fn real() -> Self {
        match std::env::var_os("TTING_OS_AGENT_HOME") {
            Some(p) if !p.is_empty() => Self::new(p),
            _ => Self::new(dirs::home_dir().unwrap_or_default()),
        }
    }
    fn is_override() -> bool {
        std::env::var_os("TTING_OS_AGENT_HOME").is_some_and(|p| !p.is_empty())
    }
    pub fn claude_json(&self) -> PathBuf {
        self.root.join(".claude.json")
    }
    pub fn claude_auth(&self) -> PathBuf {
        self.root.join(".claude-auth")
    }
    pub fn marker(&self) -> PathBuf {
        self.claude_auth().join(SWITCH_MARKER)
    }
    pub fn agy_auth(&self) -> PathBuf {
        self.root.join(".agy-auth")
    }
    pub fn codex_dir(&self) -> PathBuf {
        self.root.join(".codex")
    }
    pub fn codex_auth(&self) -> PathBuf {
        self.root.join(".codex-auth")
    }
}

#[derive(Debug, Clone, Default)]
pub struct Out {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// 바깥 CLI 경계 (`security` · `claude` · `agy` · `codex` · `claude-switch`).
#[async_trait]
pub trait Runner: Send + Sync {
    async fn run(
        &self,
        bin: &str,
        args: &[String],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> AppResult<Out>;
    fn has(&self, bin: &str) -> bool;
}

/// 실제 실행. `TTING_OS_AGENT_HOME` 이 있으면 자식의 HOME 도 그곳으로.
struct LiveRunner {
    home: Option<PathBuf>,
    /// 자식의 작업 폴더 (CLI 가 작업 폴더마다 남기는 기록이 한곳에만 생기게).
    cwd: Option<PathBuf>,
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
        if bin == "security" && !tting_os_platform::has_security_cli() {
            return Err(AppError::unavailable(
                "coding agent account copies are only supported on macOS for now",
            ));
        }
        let path = tting_os_platform::resolve_bin(bin);
        let mut cmd = tokio::process::Command::new(&path);
        tting_os_platform::prepare_tokio_command(&mut cmd);
        cmd.args(args)
            .env(
                "PATH",
                tting_os_platform::user_path(std::env::var_os("PATH").as_deref()),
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
    fn has(&self, bin: &str) -> bool {
        tting_os_platform::resolve_bin(bin).is_absolute()
    }
}

const SEC_TIMEOUT: Duration = Duration::from_secs(15);

fn argv(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// `security` CLI 로 다루는 macOS 키체인.
struct Keychain<'a> {
    r: &'a dyn Runner,
}

static ACCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""acct"<blob>="([^"]*)""#).expect("re"));

impl Keychain<'_> {
    async fn read(&self, service: &str) -> AppResult<Option<String>> {
        let o = self
            .r
            .run(
                "security",
                &argv(&["find-generic-password", "-s", service, "-w"]),
                None,
                SEC_TIMEOUT,
            )
            .await?;
        Ok(o.ok.then(|| o.stdout.trim_end_matches('\n').to_string()))
    }

    /// 기존 항목의 계정(-a) 이름. 없으면 None.
    async fn account_of(&self, service: &str) -> AppResult<Option<String>> {
        let o = self
            .r
            .run(
                "security",
                &argv(&["find-generic-password", "-s", service]),
                None,
                SEC_TIMEOUT,
            )
            .await?;
        if !o.ok {
            return Ok(None);
        }
        let all = format!("{}\n{}", o.stdout, o.stderr);
        Ok(ACCT_RE.captures(&all).map(|c| c[1].to_string()))
    }

    /// 덮어쓰기 (`-U`). 기존 항목의 계정 이름을 그대로 쓴다 (다르면 항목이 둘이 된다).
    async fn write(&self, service: &str, secret: &str) -> AppResult<()> {
        // 새 사본은 원래 항목(`@` 앞)의 계정 이름을 따른다
        let base = service.split('@').next().unwrap_or(service);
        let acct = match self.account_of(service).await? {
            Some(a) => a,
            None => match self.account_of(base).await? {
                Some(a) => a,
                None => std::env::var("USER").unwrap_or_else(|_| "tting-os".into()),
            },
        };
        let o = self
            .r
            .run(
                "security",
                &argv(&[
                    "add-generic-password",
                    "-U",
                    "-a",
                    &acct,
                    "-s",
                    service,
                    "-w",
                    secret,
                ]),
                None,
                SEC_TIMEOUT,
            )
            .await?;
        if !o.ok {
            return Err(AppError::unavailable(format!(
                "keychain write failed ({service}): {}",
                tting_os_scrub::scrubbed_line(&o.stderr, 200)
            )));
        }
        Ok(())
    }

    async fn delete(&self, service: &str) -> AppResult<()> {
        let _ = self
            .r
            .run(
                "security",
                &argv(&["delete-generic-password", "-s", service]),
                None,
                SEC_TIMEOUT,
            )
            .await?;
        Ok(())
    }
}

/// 계정 이름: 영숫자 · `-_.@` 만.
fn check_name(name: &str) -> AppResult<()> {
    if name.is_empty()
        || name.len() > 64
        || name.starts_with('.')
        || name == "current"
        || name.trim_end_matches(".json") == SWITCH_MARKER.trim_end_matches(".json")
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
    {
        return Err(AppError::invalid(format!("invalid account name: {name}")));
    }
    Ok(())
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
    let _ = tting_os_platform::set_private_permissions(&tmp);
    std::fs::rename(&tmp, p).map_err(AppError::internal)
}

fn restore_file(p: &Path, before: &Option<String>) {
    match before {
        Some(t) => {
            let _ = write_private(p, t);
        }
        None => {
            let _ = std::fs::remove_file(p);
        }
    }
}

static EMAIL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").expect("re"));

fn find_email(text: &str) -> Option<String> {
    EMAIL_RE.find(text).map(|m| m.as_str().to_lowercase())
}

#[derive(Debug, Clone, serde::Serialize)]
struct AccountInfo {
    name: String,
    email: Option<String>,
    primary: bool,
}

/// 계정 사본·전환·사용량의 바깥 경계 묶음.
#[derive(Clone)]
pub struct Accounts {
    pub home: Home,
    pub runner: Arc<dyn Runner>,
}

/// 전환 중 끊고 이어 갈 세션 (실제는 ChatEngine).
#[async_trait]
pub trait Holder: Send + Sync {
    /// 실행 중인 Claude 세션을 끊는다 (agy 제외). 응답 중이던 세션 id.
    async fn hold(&self) -> Vec<String>;
    /// 끊었던 세션을 `--resume` 으로 다시 띄우고 `message` 를 보낸다. 이어 간 세션 id.
    async fn resume(&self, ids: &[String], message: &str) -> Vec<String>;
}

impl Accounts {
    pub fn live() -> Self {
        Self::live_with(None)
    }

    pub fn live_in(cwd: impl Into<PathBuf>) -> Self {
        Self::live_with(Some(cwd.into()))
    }

    fn live_with(cwd: Option<PathBuf>) -> Self {
        Self {
            home: Home::real(),
            runner: Arc::new(LiveRunner {
                home: Home::is_override().then(|| Home::real().root),
                cwd,
            }),
        }
    }

    fn kc(&self) -> Keychain<'_> {
        Keychain {
            r: self.runner.as_ref(),
        }
    }

    /// `~/.claude.json` 의 `oauthAccount`.
    fn claude_current(&self) -> Option<Value> {
        read_json(&self.home.claude_json())?
            .get("oauthAccount")
            .cloned()
            .filter(|v| v.is_object())
    }

    fn claude_uuid(&self) -> Option<String> {
        self.claude_current()?
            .get("accountUuid")
            .and_then(Value::as_str)
            .map(String::from)
    }

    /// 사본 `~/.claude-auth/<이름>.json` 의 oauthAccount (`{oauthAccount:{..}}` 또는 그 자체).
    pub fn claude_profile(&self, name: &str) -> Option<Value> {
        let v = read_json(&self.home.claude_auth().join(format!("{name}.json")))?;
        Some(v.get("oauthAccount").cloned().unwrap_or(v)).filter(|v| v.is_object())
    }

    fn claude_profiles(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.home.claude_auth())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                let stem = n.strip_suffix(".json")?;
                (check_name(stem).is_ok() && e.path().is_file()).then(|| stem.to_string())
            })
            .collect();
        v.sort();
        v
    }

    /// 지금 로그인된 계정의 사본 이름.
    pub fn claude_primary(&self) -> Option<String> {
        let uuid = self.claude_uuid()?;
        self.claude_profiles().into_iter().find(|n| {
            self.claude_profile(n)
                .and_then(|p| {
                    p.get("accountUuid")
                        .and_then(Value::as_str)
                        .map(String::from)
                })
                .as_deref()
                == Some(uuid.as_str())
        })
    }

    fn claude_accounts(&self) -> Vec<AccountInfo> {
        let primary = self.claude_primary();
        self.claude_profiles()
            .into_iter()
            .map(|n| AccountInfo {
                email: self.claude_profile(&n).and_then(|p| {
                    p.get("emailAddress")
                        .and_then(Value::as_str)
                        .map(String::from)
                }),
                primary: primary.as_deref() == Some(n.as_str()),
                name: n,
            })
            .collect()
    }

    /// 인증 정보 교체만 (hold/resume 은 [`switch_claude`] 가). 실패하면 원래대로 되돌린다.
    async fn claude_swap(&self, name: &str) -> AppResult<()> {
        let kc = self.kc();
        let live_before = kc.read(CLAUDE_SERVICE).await?;
        let cj_path = self.home.claude_json();
        let cj_before = std::fs::read_to_string(&cj_path).ok();
        let res = self.claude_swap_inner(name, live_before.as_deref()).await;
        if let Err(e) = &res {
            tracing::warn!(account = name, error = %e, "claude account switch failed; rolling back");
            match &live_before {
                Some(c) => {
                    let _ = kc.write(CLAUDE_SERVICE, c).await;
                }
                None => {
                    let _ = kc.delete(CLAUDE_SERVICE).await;
                }
            }
            restore_file(&cj_path, &cj_before);
        }
        res
    }

    async fn claude_swap_inner(&self, name: &str, live_before: Option<&str>) -> AppResult<()> {
        let kc = self.kc();
        let profile = self.claude_profile(name);
        let want = profile
            .as_ref()
            .and_then(|p| p.get("accountUuid").and_then(Value::as_str))
            .map(String::from);
        if self.runner.has("claude-switch") {
            let o = self
                .runner
                .run(
                    "claude-switch",
                    &argv(&["use", name]),
                    None,
                    Duration::from_secs(60),
                )
                .await?;
            if !o.ok {
                return Err(AppError::unavailable(format!(
                    "claude-switch failed: {}",
                    tting_os_scrub::scrubbed_line(&o.stderr, 300)
                )));
            }
        } else {
            let profile = profile
                .ok_or_else(|| AppError::not_found(format!("Claude account copy {name}")))?;
            let target = kc
                .read(&format!("{CLAUDE_SERVICE}@{name}"))
                .await?
                .ok_or_else(|| AppError::not_found(format!("keychain {CLAUDE_SERVICE}@{name}")))?;
            // 갱신 토큰 보존: 지금 계정의 최신 토큰을 그 사본에 먼저 돌려 둔다
            if let (Some(cur), Some(live)) = (self.claude_primary(), live_before)
                && cur != name
            {
                kc.write(&format!("{CLAUDE_SERVICE}@{cur}"), live).await?;
            }
            kc.write(CLAUDE_SERVICE, &target).await?;
            let mut cj = read_json(&self.home.claude_json()).unwrap_or_else(|| json!({}));
            cj["oauthAccount"] = profile;
            write_private(
                &self.home.claude_json(),
                &serde_json::to_string_pretty(&cj).map_err(AppError::internal)?,
            )?;
        }
        if let Some(w) = want
            && self.claude_uuid().as_deref() != Some(w.as_str())
        {
            return Err(AppError::conflict(format!(
                "after switching the account is not {name}"
            )));
        }
        Ok(())
    }

    /// 지금 로그인을 `name` 사본으로 저장한다 (먼저 `claude /login` 으로 로그인).
    async fn claude_add(&self, name: &str) -> AppResult<()> {
        let cur = self
            .claude_current()
            .ok_or_else(|| AppError::unavailable("Claude Code is not logged in"))?;
        if let Some(p) = self.claude_primary()
            && p != name
        {
            return Err(AppError::conflict(format!(
                "the current login is already saved as {p}"
            )));
        }
        let creds = self
            .kc()
            .read(CLAUDE_SERVICE)
            .await?
            .ok_or_else(|| AppError::unavailable("Claude Code keychain item not found"))?;
        self.kc()
            .write(&format!("{CLAUDE_SERVICE}@{name}"), &creds)
            .await?;
        write_private(
            &self.home.claude_auth().join(format!("{name}.json")),
            &json!({"oauthAccount": cur}).to_string(),
        )
    }

    fn agy_profiles(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.home.agy_auth().join("profiles"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join("account.json").is_file())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| check_name(n).is_ok())
            .collect();
        v.sort();
        v
    }

    pub fn agy_current(&self) -> Option<String> {
        std::fs::read_to_string(self.home.agy_auth().join("current"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    fn agy_email(&self, name: &str) -> Option<String> {
        read_json(
            &self
                .home
                .agy_auth()
                .join("profiles")
                .join(name)
                .join("account.json"),
        )?
        .get("email")
        .and_then(Value::as_str)
        .map(str::to_lowercase)
    }

    async fn agy_status_email(&self) -> AppResult<Option<String>> {
        let o = self
            .runner
            .run(
                "agy",
                &argv(&["login", "--status"]),
                None,
                Duration::from_secs(30),
            )
            .await?;
        Ok(find_email(&format!("{}\n{}", o.stdout, o.stderr)))
    }

    /// 백업 → 주입 → `agy login --status` 이메일 검증 (불일치면 되돌림). logout 은 쓰지 않는다.
    async fn agy_swap(&self, name: &str) -> AppResult<()> {
        let kc = self.kc();
        let want = self
            .agy_email(name)
            .ok_or_else(|| AppError::not_found(format!("Antigravity account copy {name}")))?;
        let target = kc
            .read(&format!("{AGY_SERVICE}@{name}"))
            .await?
            .ok_or_else(|| AppError::not_found(format!("keychain {AGY_SERVICE}@{name}")))?;
        let live = kc.read(AGY_SERVICE).await?;
        let cur = self.agy_current();
        if let (Some(c), Some(l)) = (&cur, &live)
            && c != name
        {
            kc.write(&format!("{AGY_SERVICE}@{c}"), l).await?;
        }
        kc.write(AGY_SERVICE, &target).await?;
        let got = self.agy_status_email().await.unwrap_or(None);
        if got.as_deref() != Some(want.as_str()) {
            match &live {
                Some(l) => kc.write(AGY_SERVICE, l).await?,
                None => kc.delete(AGY_SERVICE).await?,
            }
            return Err(AppError::conflict(format!(
                "agy login check failed: {} (expected {want}); restored the previous account",
                got.unwrap_or_else(|| "이메일 없음".into())
            )));
        }
        write_private(&self.home.agy_auth().join("current"), name)
    }

    async fn agy_add(&self, name: &str) -> AppResult<()> {
        let live = self
            .kc()
            .read(AGY_SERVICE)
            .await?
            .ok_or_else(|| AppError::unavailable("agy is not logged in"))?;
        let email = self
            .agy_status_email()
            .await?
            .ok_or_else(|| AppError::unavailable("agy login --status shows no email"))?;
        self.kc()
            .write(&format!("{AGY_SERVICE}@{name}"), &live)
            .await?;
        write_private(
            &self
                .home
                .agy_auth()
                .join("profiles")
                .join(name)
                .join("account.json"),
            &json!({"email": email, "saved_at": Utc::now()}).to_string(),
        )?;
        if self.agy_current().is_none() {
            write_private(&self.home.agy_auth().join("current"), name)?;
        }
        Ok(())
    }

    /// `cli_auth_credentials_store` 값 (없으면 None = 기본 keyring/auto).
    pub(crate) fn codex_store(&self) -> Option<String> {
        let t = std::fs::read_to_string(self.home.codex_dir().join("config.toml")).ok()?;
        t.lines().find_map(|l| {
            let l = l.split('#').next()?.trim();
            let (k, v) = l.split_once('=')?;
            (k.trim() == "cli_auth_credentials_store")
                .then(|| v.trim().trim_matches(['"', '\'']).to_string())
        })
    }

    fn codex_guard(&self) -> AppResult<()> {
        if self.codex_store().as_deref() != Some("file") {
            return Err(AppError::invalid(
                "Codex credentials are in the keyring and cannot be switched. Set \
                 cli_auth_credentials_store = \"file\" in ~/.codex/config.toml, run `codex login` again, then add the account",
            ));
        }
        Ok(())
    }

    fn codex_profile_path(&self, name: &str) -> PathBuf {
        self.home
            .codex_auth()
            .join("profiles")
            .join(name)
            .join("auth.json")
    }

    fn codex_profiles(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.home.codex_auth().join("profiles"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join("auth.json").is_file())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| check_name(n).is_ok())
            .collect();
        v.sort();
        v
    }

    fn codex_account_id(v: &Value) -> Option<String> {
        v.pointer("/tokens/account_id")
            .and_then(Value::as_str)
            .map(String::from)
    }

    pub fn codex_primary(&self) -> Option<String> {
        if let Some(c) = std::fs::read_to_string(self.home.codex_auth().join("current"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            return Some(c);
        }
        let live = read_json(&self.home.codex_dir().join("auth.json"))?;
        let id = Self::codex_account_id(&live)?;
        self.codex_profiles().into_iter().find(|n| {
            read_json(&self.codex_profile_path(n))
                .and_then(|v| Self::codex_account_id(&v))
                .as_deref()
                == Some(id.as_str())
        })
    }

    fn codex_swap(&self, name: &str) -> AppResult<()> {
        self.codex_guard()?;
        let target = std::fs::read_to_string(self.codex_profile_path(name))
            .map_err(|_| AppError::not_found(format!("Codex account copy {name}")))?;
        let live_path = self.home.codex_dir().join("auth.json");
        let live = std::fs::read_to_string(&live_path).ok();
        let cur_path = self.home.codex_auth().join("current");
        let cur_before = std::fs::read_to_string(&cur_path).ok();
        if let (Some(c), Some(l)) = (self.codex_primary(), &live)
            && c != name
        {
            write_private(&self.codex_profile_path(&c), l)?;
        }
        let res = write_private(&live_path, &target).and_then(|_| {
            if std::fs::read_to_string(&live_path).ok().as_deref() != Some(target.as_str()) {
                return Err(AppError::internal("could not verify auth.json"));
            }
            write_private(&cur_path, name)
        });
        if res.is_err() {
            restore_file(&live_path, &live);
            restore_file(&cur_path, &cur_before);
        }
        res
    }

    fn codex_add(&self, name: &str) -> AppResult<()> {
        self.codex_guard()?;
        let live = std::fs::read_to_string(self.home.codex_dir().join("auth.json"))
            .map_err(|_| AppError::unavailable("~/.codex/auth.json not found (codex login)"))?;
        write_private(&self.codex_profile_path(name), &live)?;
        if !self.home.codex_auth().join("current").exists() {
            write_private(&self.home.codex_auth().join("current"), name)?;
        }
        Ok(())
    }

    pub fn signed_in(&self) -> (Vec<&'static str>, Option<(&'static str, String)>) {
        let installed: Vec<&'static str> = PROVIDERS
            .into_iter()
            .filter(|p| self.installed(p))
            .collect();
        let who = installed
            .iter()
            .find_map(|p| self.primary_of(p).map(|a| (*p, a)));
        (installed, who)
    }

    pub(crate) fn installed(&self, provider: &str) -> bool {
        self.runner.has(match provider {
            "antigravity" => "agy",
            other => other,
        })
    }

    fn accounts_of(&self, provider: &str) -> Vec<AccountInfo> {
        match provider {
            "claude" => self.claude_accounts(),
            "antigravity" => {
                let cur = self.agy_current();
                self.agy_profiles()
                    .into_iter()
                    .map(|n| AccountInfo {
                        email: self.agy_email(&n),
                        primary: cur.as_deref() == Some(n.as_str()),
                        name: n,
                    })
                    .collect()
            }
            "codex" => {
                let cur = self.codex_primary();
                self.codex_profiles()
                    .into_iter()
                    .map(|n| AccountInfo {
                        email: None,
                        primary: cur.as_deref() == Some(n.as_str()),
                        name: n,
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn primary_of(&self, provider: &str) -> Option<String> {
        match provider {
            "claude" => self.claude_primary().or_else(|| {
                self.claude_current()?
                    .get("emailAddress")
                    .and_then(Value::as_str)
                    .map(String::from)
            }),
            "antigravity" => self.agy_current(),
            "codex" => self.codex_primary(),
            _ => None,
        }
    }

    pub async fn add_account(&self, provider: &str, name: &str) -> AppResult<()> {
        check_name(name)?;
        match provider {
            "claude" => self.claude_add(name).await,
            "antigravity" => self.agy_add(name).await,
            "codex" => self.codex_add(name),
            _ => Err(AppError::unavailable(format!(
                "{provider} does not support saved accounts"
            ))),
        }
    }

    /// 사본만 지운다. 지금 쓰는 계정은 지우지 않는다.
    pub async fn remove_account(&self, provider: &str, name: &str) -> AppResult<()> {
        check_name(name)?;
        if self.primary_of(provider).as_deref() == Some(name) {
            return Err(AppError::conflict(
                "cannot remove the account in use; switch to another account first",
            ));
        }
        match provider {
            "claude" => {
                self.kc()
                    .delete(&format!("{CLAUDE_SERVICE}@{name}"))
                    .await?;
                let _ = std::fs::remove_file(self.home.claude_auth().join(format!("{name}.json")));
            }
            "antigravity" => {
                self.kc().delete(&format!("{AGY_SERVICE}@{name}")).await?;
                let _ = std::fs::remove_dir_all(self.home.agy_auth().join("profiles").join(name));
            }
            "codex" => {
                let _ = std::fs::remove_dir_all(self.home.codex_auth().join("profiles").join(name));
            }
            _ => return Err(AppError::invalid(format!("unknown provider: {provider}"))),
        }
        Ok(())
    }

    /// 전환. Claude 만 실행 중 세션을 끊고(hold) 새 계정으로 이어 간다.
    pub async fn switch(
        &self,
        provider: &str,
        name: &str,
        holder: &dyn Holder,
        resume_message: &str,
    ) -> AppResult<Value> {
        check_name(name)?;
        match provider {
            "claude" => self.switch_claude(name, holder, resume_message).await,
            "antigravity" => {
                self.agy_swap(name).await?;
                Ok(json!({"provider": provider, "account": name, "resumed": []}))
            }
            "codex" => {
                self.codex_swap(name)?;
                Ok(json!({"provider": provider, "account": name, "resumed": []}))
            }
            _ => Err(AppError::unavailable(format!(
                "{provider} does not support account switching"
            ))),
        }
    }

    /// hold → 표식 → 교체(실패 시 되돌림) → 표식 지움 → 끊은 세션을 이어 간다 (실패해도 이어 간다).
    async fn switch_claude(
        &self,
        name: &str,
        holder: &dyn Holder,
        resume_message: &str,
    ) -> AppResult<Value> {
        if !self.runner.has("claude-switch")
            && (self.claude_profile(name).is_none()
                || self
                    .kc()
                    .read(&format!("{CLAUDE_SERVICE}@{name}"))
                    .await?
                    .is_none())
        {
            return Err(AppError::not_found(format!("Claude account copy {name}")));
        }
        let from = self.claude_primary();
        let held = holder.hold().await;
        let marker = self.home.marker();
        let _ = write_private(
            &marker,
            &json!({"from": from, "to": name, "at": Utc::now(), "pid": std::process::id()})
                .to_string(),
        );
        let res = self.claude_swap(name).await;
        let _ = std::fs::remove_file(&marker);
        let resumed = holder.resume(&held, resume_message).await;
        res?;
        Ok(
            json!({"provider": "claude", "account": name, "from": from, "held": held, "resumed": resumed}),
        )
    }
}

/// 앱 밖(터미널) 전환 감지: `~/.claude.json` accountUuid 를 비교한다. 우리 표식이 있으면 무시.
#[derive(Debug, Default)]
pub struct ClaudeWatch {
    pub last: Option<String>,
    started: bool,
}

impl ClaudeWatch {
    /// 바뀌었으면 `(이전, 지금)`. 첫 호출은 기준만 잡는다.
    pub fn poll(&mut self, acc: &Accounts) -> Option<(Option<String>, Option<String>)> {
        let now = acc.claude_uuid();
        if !self.started {
            self.started = true;
            self.last = now;
            return None;
        }
        if now == self.last {
            return None;
        }
        let prev = std::mem::replace(&mut self.last, now.clone());
        if acc.home.marker().exists() {
            return None;
        }
        Some((prev, now))
    }
}
