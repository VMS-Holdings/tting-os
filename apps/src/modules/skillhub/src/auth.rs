//! CLI 가 물고 있는 MCP 서버에 붙어 보고(상태 확인 · 다시 연결) 그 CLI 의 명령으로 로그인한다. 화면의 단추로만 시작한다.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::StreamExt;
use regex::Regex;
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult};
use tting_task_manager_platform::pty::{Output, Pty, Shell, Wait};

use crate::providers::{
    Checked, Homes, McpAuthCli, McpEntry, McpStatus, PROVIDERS, Provider, Scope, Transport, segment,
};
use crate::view::{LoginOut, McpCheckOut, McpOut};
use crate::{Hub, SCOPE, blocking};

const CHECK_AFTER: chrono::Duration = chrono::Duration::minutes(10);
/// 모든 서버에 붙어 본다. stdio 서버를 모두 띄워 오래 걸린다(서버 90개에 22초).
const LIST_TIMEOUT: Duration = Duration::from_secs(120);
const GET_TIMEOUT: Duration = Duration::from_secs(60);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);
/// 로그인 명령이 끝난 뒤에도 브라우저에서 마저 승인하는 서버(claude.ai 커넥터)가 있어 얼마간 더 본다.
const FOLLOW_EVERY: Duration = Duration::from_secs(5);
const FOLLOW_TIMES: u32 = 36;
const ISSUE_CHARS: usize = 300;
const OUTPUT_KEEP: usize = 64 * 1024;
const PTY_COLS: u16 = 200;
const PTY_ROWS: u16 = 40;
/// 프로젝트 폴더의 서버를 한꺼번에 붙어 보는 수.
const PROJECT_CHECKS: usize = 4;
const CONNECTOR_PREFIX: &str = "claude.ai ";
const PLUGIN_PREFIX: &str = "plugin:";

/// 로그인 명령이 찍는 승인 주소. 터미널 링크(OSC 8)로 감싸 찍기도 해 BEL · ESC 에서 끊는다.
static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https?://[^\s\x07\x1b]+").expect("url pattern"));

/// (에이전트, CLI 가 아는 이름, 프로젝트 폴더). 프로젝트 설정의 서버는 그 폴더에서 물어야 CLI 가 안다.
type Server = (Provider, String, Option<PathBuf>);
type Place = (String, Option<PathBuf>);

#[derive(Default)]
struct Check {
    running: bool,
    at: Option<DateTime<Utc>>,
    error: Option<String>,
    servers: BTreeMap<Place, Checked>,
}

impl Check {
    /// 모든 서버의 목록을 받았다. 받지 못했으면 목록에 없는 서버를 가려낼 수 없다.
    fn listed(&self) -> bool {
        self.at.is_some() && self.error.is_none()
    }
}

struct Login {
    id: u64,
    url: Option<String>,
    /// 명령이 끝나 브라우저 쪽 승인을 기다리는 동안은 없다.
    pty: Option<Arc<Pty>>,
}

#[derive(Default)]
pub(crate) struct Auth {
    checks: Mutex<HashMap<Provider, Check>>,
    one: Mutex<HashSet<Server>>,
    logins: Mutex<HashMap<Server, Login>>,
    next: AtomicU64,
}

fn fill(args: &[&str], name: &str) -> Vec<String> {
    args.iter()
        .map(|a| if *a == "{name}" { name } else { a }.to_string())
        .collect()
}

fn issue_line(text: &str) -> String {
    tting_task_manager_scrub::scrubbed_line(text, ISSUE_CHARS)
}

fn tidy(mut c: Checked) -> Checked {
    c.issue = c.issue.as_deref().map(issue_line);
    c
}

/// 설정 파일에는 없고 CLI 만 아는 서버(아직 한 번도 잇지 않은 claude.ai 커넥터 같은 것).
fn unlisted(provider: Provider, server: &str, c: &Checked) -> McpEntry {
    let plugin = server
        .strip_prefix(PLUGIN_PREFIX)
        .and_then(|rest| rest.split_once(':'));
    let scope = match plugin {
        Some(_) => Scope::Plugin,
        None if server.starts_with(CONNECTOR_PREFIX) => Scope::Connector,
        None => Scope::User,
    };
    let name = segment(server);
    let display = match plugin {
        Some((_, short)) => Some(short.to_string()),
        None => (name != server).then(|| server.to_string()),
    };
    McpEntry {
        provider,
        name,
        display,
        transport: c.transport,
        target: c.target.clone(),
        scope,
        origin: plugin.map(|(p, _)| p.to_string()),
        enabled: true,
        needs_login: false,
        cli_name: Some(server.to_string()),
        cwd: None,
    }
}

impl Auth {
    pub(crate) fn add_unlisted(&self, entries: &mut Vec<McpEntry>) {
        let checks = self.checks.lock().expect("mcp checks lock");
        for (&p, check) in checks.iter() {
            for ((server, _), c) in check.servers.iter().filter(|((_, cwd), _)| cwd.is_none()) {
                let same = entries.iter_mut().find(|e| {
                    e.provider == p && e.cwd.is_none() && e.cli_name.as_deref() == Some(server)
                });
                match same {
                    Some(e) if e.transport == Transport::Unknown => {
                        e.transport = c.transport;
                        e.target = e.target.take().or_else(|| c.target.clone());
                    }
                    Some(_) => {}
                    None => entries.push(unlisted(p, server, c)),
                }
            }
        }
    }

    pub(crate) fn decorate(&self, rows: &mut [McpOut], homes: &Homes) {
        let has_cli: HashMap<Provider, bool> = PROVIDERS
            .into_iter()
            .map(|p| {
                (
                    p,
                    p.agent().mcp_auth().is_some_and(|c| homes.has_bin(c.bin)),
                )
            })
            .collect();
        let checks = self.checks.lock().expect("mcp checks lock");
        let one = self.one.lock().expect("mcp check lock");
        let logins = self.logins.lock().expect("mcp logins lock");
        for row in rows.iter_mut() {
            let Some(name) = row.cli_name.clone() else {
                continue;
            };
            let check = checks.get(&row.provider);
            let place = (name, row.cwd.clone());
            match check.map(|c| (c, c.servers.get(&place))) {
                Some((_, Some(c))) => {
                    row.status = Some(c.status);
                    row.issue = c.issue.clone();
                    row.needs_login = c.status == McpStatus::NeedsLogin;
                }
                Some((c, None)) if c.listed() && row.cwd.is_none() => {
                    row.status = Some(McpStatus::Unused);
                    row.needs_login = false;
                }
                _ => {}
            }
            let server = (row.provider, place.0, place.1);
            row.checking = check.is_some_and(|c| c.running) || one.contains(&server);
            row.login = logins.get(&server).map(|l| LoginOut { url: l.url.clone() });
            row.can_login = has_cli[&row.provider]
                && row.transport != Transport::Stdio
                && !matches!(
                    row.status,
                    Some(McpStatus::NotConfigured | McpStatus::Unused | McpStatus::Pending)
                );
        }
    }

    pub(crate) fn checks(&self, homes: &Homes) -> Vec<McpCheckOut> {
        let checks = self.checks.lock().expect("mcp checks lock");
        PROVIDERS
            .into_iter()
            .filter(|p| p.agent().mcp_auth().is_some_and(|c| homes.has_bin(c.bin)))
            .map(|p| {
                let c = checks.get(&p);
                McpCheckOut {
                    provider: p,
                    running: c.is_some_and(|c| c.running),
                    checked_at: c.and_then(|c| c.at),
                    error: c.and_then(|c| c.error.clone()),
                }
            })
            .collect()
    }

    fn put(&self, (p, name, cwd): &Server, c: Checked) {
        let mut checks = self.checks.lock().expect("mcp checks lock");
        let place = (name.clone(), cwd.clone());
        checks.entry(*p).or_default().servers.insert(place, c);
    }

    fn login_is(&self, server: &Server, id: u64) -> bool {
        let logins = self.logins.lock().expect("mcp logins lock");
        logins.get(server).is_some_and(|l| l.id == id)
    }
}

fn auth_cli(p: Provider) -> AppResult<McpAuthCli> {
    p.agent()
        .mcp_auth()
        .ok_or_else(|| AppError::invalid(format!("{} has no command to check MCP servers", p.id())))
}

async fn run_cli(
    homes: &Homes,
    bin: &str,
    args: Vec<String>,
    cwd: &Path,
    timeout: Duration,
) -> AppResult<String> {
    let path = homes
        .bin(bin)
        .ok_or_else(|| AppError::unavailable(format!("{bin} not found")))?;
    let mut cmd = tokio::process::Command::new(path);
    tting_task_manager_platform::prepare_tokio_command(&mut cmd);
    homes.confine(&mut cmd);
    let user_path = std::env::var_os("PATH");
    cmd.args(args)
        .env(
            "PATH",
            tting_task_manager_platform::user_path(user_path.as_deref()),
        )
        .env("NO_COLOR", "1")
        .current_dir(cwd)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| AppError::unavailable(format!("{bin} did not answer")))?
        .map_err(|e| AppError::unavailable(format!("{bin}: {e}")))?;
    Ok(String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
}

impl Hub {
    async fn cli_server(&self, key: &str) -> AppResult<(Server, McpOut)> {
        crate::parse_key(key)?;
        let row = self
            .rows()
            .await?
            .mcp
            .into_iter()
            .find(|m| m.key == key)
            .ok_or_else(|| AppError::not_found(format!("MCP server {key}")))?;
        let name = row
            .cli_name
            .clone()
            .ok_or_else(|| AppError::invalid(format!("{key} is not in the settings of its CLI")))?;
        Ok(((row.provider, name, row.cwd.clone()), row))
    }

    /// 서버 하나(`key`)나 그 CLI 의 모든 서버에 다시 붙어 본다. 모든 서버는 `force` 가 아니면 오래됐을 때만 본다.
    pub async fn check_mcp(
        self: &Arc<Self>,
        provider: Provider,
        key: Option<String>,
        force: bool,
    ) -> AppResult<McpCheckOut> {
        auth_cli(provider)?;
        match key {
            Some(key) => {
                let (server, _) = self.cli_server(&key).await?;
                if server.0 != provider {
                    return Err(AppError::invalid(format!(
                        "{key} is not a {} server",
                        provider.id()
                    )));
                }
                if self
                    .auth
                    .one
                    .lock()
                    .expect("mcp check lock")
                    .insert(server.clone())
                {
                    let hub = self.clone();
                    tokio::spawn(async move {
                        hub.check_one(&server).await;
                        hub.auth.one.lock().expect("mcp check lock").remove(&server);
                        hub.ctx.events.changed(SCOPE);
                    });
                }
            }
            None => self.start_check_all(provider, force),
        }
        self.ctx.events.changed(SCOPE);
        let out = self.auth.checks(&self.out.homes);
        out.into_iter()
            .find(|c| c.provider == provider)
            .ok_or_else(|| AppError::unavailable(format!("{} is not installed", provider.id())))
    }

    fn start_check_all(self: &Arc<Self>, p: Provider, force: bool) {
        {
            let mut checks = self.auth.checks.lock().expect("mcp checks lock");
            let c = checks.entry(p).or_default();
            let fresh = c.at.is_some_and(|t| Utc::now() - t < CHECK_AFTER);
            if c.running || (fresh && !force) {
                return;
            }
            c.running = true;
        }
        let hub = self.clone();
        tokio::spawn(async move {
            let done = hub.list_all(p).await;
            let in_projects = hub.check_projects(p).await;
            {
                let mut checks = hub.auth.checks.lock().expect("mcp checks lock");
                let c = checks.entry(p).or_default();
                c.running = false;
                c.at = Some(Utc::now());
                match done {
                    Ok(found) => {
                        c.error = None;
                        c.servers = found
                            .into_iter()
                            .map(|(name, s)| ((name, None), s))
                            .chain(in_projects)
                            .collect();
                    }
                    Err(e) => c.error = Some(issue_line(e.text())),
                }
            }
            hub.ctx.events.changed(SCOPE);
        });
    }

    async fn list_all(&self, p: Provider) -> AppResult<Vec<(String, Checked)>> {
        let cli = auth_cli(p)?;
        let homes = &self.out.homes;
        let text = run_cli(
            homes,
            cli.bin,
            fill(cli.list, ""),
            &homes.home,
            LIST_TIMEOUT,
        )
        .await?;
        Ok((cli.parse_list)(&text)
            .into_iter()
            .map(|(n, c)| (n, tidy(c)))
            .collect())
    }

    /// 홈에서 본 목록에 나오지 않는 프로젝트 설정의 서버를 저마다 그 폴더에서 붙어 본다.
    async fn check_projects(&self, p: Provider) -> Vec<(Place, Checked)> {
        let Ok(snapshot) = self.snapshot().await else {
            return Vec::new();
        };
        let servers: Vec<Server> = snapshot
            .mcp
            .into_iter()
            .filter(|e| e.provider == p && e.cwd.is_some())
            .filter_map(|e| Some((p, e.cli_name?, e.cwd)))
            .collect();
        futures::stream::iter(servers)
            .map(|server| async move {
                let found = self.ask_one(&server).await;
                found.map(|c| ((server.1, server.2), c))
            })
            .buffer_unordered(PROJECT_CHECKS)
            .filter_map(|found| async move { found })
            .collect()
            .await
    }

    async fn ask_one(&self, (p, name, cwd): &Server) -> Option<Checked> {
        let cli = auth_cli(*p).ok()?;
        let homes = &self.out.homes;
        let at = cwd.as_deref().unwrap_or(&homes.home);
        match run_cli(homes, cli.bin, fill(cli.get, name), at, GET_TIMEOUT).await {
            Ok(text) => (cli.parse_get)(&text, name).map(tidy),
            Err(e) => Some(Checked {
                status: McpStatus::Failed,
                issue: Some(issue_line(e.text())),
                transport: Transport::Unknown,
                target: None,
            }),
        }
    }

    async fn check_one(&self, server: &Server) -> Option<Checked> {
        let checked = self.ask_one(server).await?;
        self.auth.put(server, checked.clone());
        self.ctx.events.changed(SCOPE);
        Some(checked)
    }

    /// 그 CLI 의 로그인 명령을 PTY 에서 돌린다. CLI 가 브라우저를 열고, 끝나면 그 서버에 다시 붙어 본다.
    pub async fn login_mcp(self: &Arc<Self>, key: &str) -> AppResult<Value> {
        let (server, row) = self.cli_server(key).await?;
        if !row.can_login {
            return Err(AppError::invalid(format!("{key} does not take a sign-in")));
        }
        let cli = auth_cli(server.0)?;
        let homes = &self.out.homes;
        let program = homes
            .bin(cli.bin)
            .ok_or_else(|| AppError::unavailable(format!("{} not found", cli.bin)))?;
        self.cancel_login(key).await?;
        let shell = Shell {
            program,
            args: fill(cli.login, &server.1),
        };
        let mut env = homes.child_env();
        env.push(("NO_COLOR", "1".into()));
        let cwd = server.2.clone().unwrap_or_else(|| homes.home.clone());
        let (pty, output, wait) =
            blocking(move || Pty::open(&shell, &cwd, &env, PTY_COLS, PTY_ROWS)).await??;
        let pty = Arc::new(pty);
        let id = self.auth.next.fetch_add(1, Ordering::Relaxed);
        let login = Login {
            id,
            url: None,
            pty: Some(pty.clone()),
        };
        self.auth
            .logins
            .lock()
            .expect("mcp logins lock")
            .insert(server.clone(), login);
        self.ctx.events.changed(SCOPE);
        self.follow_login(server, id, output, wait, pty);
        Ok(json!({}))
    }

    fn follow_login(
        self: &Arc<Self>,
        server: Server,
        id: u64,
        output: Output,
        wait: Wait,
        pty: Arc<Pty>,
    ) {
        let hub = self.clone();
        let read = server.clone();
        std::thread::spawn(move || hub.read_login(&read, id, output));
        // 로그인 칸만 PTY 를 쥔다. 끝났거나 취소했으면 여기서는 닫을 것이 없다.
        let late = Arc::downgrade(&pty);
        drop(pty);
        tokio::spawn(async move {
            tokio::time::sleep(LOGIN_TIMEOUT).await;
            if let Some(pty) = late.upgrade() {
                pty.close();
            }
        });
        let hub = self.clone();
        tokio::spawn(async move {
            let code = blocking(wait).await.ok().flatten();
            hub.after_login(server, id, code).await;
        });
    }

    /// 승인 주소가 나오면 화면에 준다. 출력은 읽어 주어야 CLI 가 멈추지 않는다.
    fn read_login(&self, server: &Server, id: u64, mut output: Output) {
        let mut seen = String::new();
        let mut buf = [0u8; 4096];
        let mut found = false;
        while let Ok(n) = output.read(&mut buf) {
            if n == 0 {
                break;
            }
            if found || seen.len() > OUTPUT_KEEP {
                continue;
            }
            seen.push_str(&String::from_utf8_lossy(&buf[..n]));
            if let Some(url) = URL.find(&seen) {
                found = true;
                let mut logins = self.auth.logins.lock().expect("mcp logins lock");
                if let Some(l) = logins.get_mut(server).filter(|l| l.id == id) {
                    l.url = Some(url.as_str().to_string());
                }
                drop(logins);
                self.ctx.events.changed(SCOPE);
            }
        }
    }

    async fn after_login(&self, server: Server, id: u64, code: Option<i32>) {
        {
            let mut logins = self.auth.logins.lock().expect("mcp logins lock");
            match logins.get_mut(&server).filter(|l| l.id == id) {
                Some(l) => l.pty = None,
                None => return,
            }
        }
        let mut now = self.check_one(&server).await;
        let waiting = |c: &Option<Checked>| {
            c.as_ref()
                .is_some_and(|c| c.status == McpStatus::NeedsLogin)
        };
        if code == Some(0) {
            for _ in 0..FOLLOW_TIMES {
                if !waiting(&now) || !self.auth.login_is(&server, id) {
                    break;
                }
                tokio::time::sleep(FOLLOW_EVERY).await;
                now = self.check_one(&server).await;
            }
        }
        let mut logins = self.auth.logins.lock().expect("mcp logins lock");
        if logins.get(&server).is_some_and(|l| l.id == id) {
            logins.remove(&server);
        }
        drop(logins);
        self.ctx.events.changed(SCOPE);
    }

    pub async fn cancel_login(&self, key: &str) -> AppResult<Value> {
        let (server, _) = self.cli_server(key).await?;
        let gone = self
            .auth
            .logins
            .lock()
            .expect("mcp logins lock")
            .remove(&server);
        if let Some(pty) = gone.and_then(|l| l.pty) {
            blocking(move || pty.close()).await?;
        }
        self.ctx.events.changed(SCOPE);
        Ok(json!({}))
    }
}
