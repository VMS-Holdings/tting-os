//! tting-task-manager 전용 MCP · 스킬을 에이전트마다 넣고 빼는 일과, 기록 파일이 없는 에이전트의 hook.
//! MCP 는 그 에이전트의 명령으로 넣는다. 설정 파일 형식과 쓰는 중인 파일을 우리가 떠맡지 않게 된다.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tting_task_manager_base::{AppError, AppResult, legacy};
use tting_task_manager_db::rusqlite::{Connection, OptionalExtension, params};
use tting_task_manager_db::{db_err, exec};

use crate::folder;
use crate::library::{self, InstallState};
use crate::providers::{
    HOOKS_FILE, Homes, MCP_FILE, McpCli, PROVIDERS, Provider, Recording, Scope, UserRoot,
};

/// 앱 안 대화가 쓰는 서버 이름(`tting-task-manager`)과 겹치지 않아야 한다.
pub const MCP_NAME: &str = "tting-task-manager-connect";
pub const MCP_PATH: &str = "/mcp/connect";
pub const SKILL_NAME: &str = "tting-task-manager";
const SKILL_FOLDER: &str = "agents";
const FAILED_KEY: &str = "server.error.skillhub_setup_failed";
const CLI_TIMEOUT: Duration = Duration::from_secs(60);
const REASON_CHARS: usize = 200;

/// hook 이 부르는 우리 명령: `tting-task-manager usage-hook cursor`.
pub const HOOK_COMMAND: &str = "usage-hook";
/// (사건, matcher). MCP 는 서버 이름을 주는 사건에서, 스킬은 `SKILL.md` 를 읽은 사건에서 안다.
const HOOKS: [(&str, Option<&str>); 2] =
    [("afterMCPExecution", None), ("postToolUse", Some("^Read$"))];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Mcp,
    Skill,
    Hook,
}

#[derive(Debug, Serialize)]
pub struct AgentSetup {
    pub agent: Provider,
    pub installed: bool,
    pub usage: Recording,
    pub needs_hook: bool,
    pub mcp: InstallState,
    pub skill: InstallState,
}

#[derive(Debug, Serialize)]
pub struct Setup {
    pub mcp_name: &'static str,
    pub mcp_url: String,
    pub skill_name: &'static str,
    pub agents: Vec<AgentSetup>,
}

/// 묶음에 든 전용 스킬의 폴더.
pub(crate) fn skill_source(code_skills: &Path) -> PathBuf {
    code_skills.join(SKILL_FOLDER).join(SKILL_NAME)
}

/// 전용 스킬을 넣는 폴더. 여럿이 함께 읽는 폴더에 넣으면 하나만 켜고 끌 수 없어, 그 에이전트만의 폴더를 쓴다.
fn skill_root(homes: &Homes, p: Provider) -> Vec<UserRoot> {
    let roots = p.agent().user_roots(homes).into_iter();
    roots.filter(|r| r.origin.is_none()).take(1).collect()
}

/// 밀려나거나 뺀 사본은 보관함(`library`)의 `.removed` 로 간다.
pub(crate) fn set_skill(
    homes: &Homes,
    p: Provider,
    on: bool,
    source: &Path,
    library: &Path,
) -> AppResult<()> {
    if !p.agent().installed(homes) {
        return Err(failed(p, "not installed on this computer"));
    }
    let root = skill_root(homes, p);
    if on {
        return library::put(library, source, SKILL_NAME, p, &root, true);
    }
    match library::take_out(library, SKILL_NAME, p, &root) {
        Err(AppError::NotFound(_)) => Ok(()),
        done => done,
    }
}

fn mcp_state(homes: &Homes, p: Provider) -> InstallState {
    let agent = p.agent();
    let has = agent
        .mcp(homes)
        .iter()
        .any(|m| m.name == MCP_NAME && m.scope == Scope::User);
    let can = agent.mcp_cli().is_none_or(|c| homes.has_bin(c.bin));
    match (has, can) {
        (true, _) => InstallState::Installed,
        (false, true) => InstallState::Absent,
        (false, false) => InstallState::Unavailable,
    }
}

pub(crate) fn view(homes: &Homes, source: &Path, mcp_url: String) -> Setup {
    let hash_of = |dir: &Path| folder::hash(dir, &folder::list(dir)).ok();
    let ours = hash_of(source);
    let agents = PROVIDERS
        .into_iter()
        .map(|p| {
            let agent = p.agent();
            let installed = agent.installed(homes);
            let off = InstallState::Unavailable;
            AgentSetup {
                agent: p,
                installed,
                usage: agent.recording(homes),
                needs_hook: agent.needs_hook(),
                mcp: if installed { mcp_state(homes, p) } else { off },
                skill: if installed {
                    library::state(ours.as_deref(), &skill_root(homes, p), SKILL_NAME, hash_of)
                } else {
                    off
                },
            }
        })
        .collect();
    Setup {
        mcp_name: MCP_NAME,
        mcp_url,
        skill_name: SKILL_NAME,
        agents,
    }
}

fn failed(p: Provider, why: &str) -> AppError {
    let why = tting_task_manager_scrub::scrubbed_line(why, REASON_CHARS);
    AppError::unavailable(format!("{} setup failed: {why}", p.id()))
        .keyed(FAILED_KEY, "reason", why)
}

async fn run(
    homes: &Homes,
    p: Provider,
    cli: &McpCli,
    args: &[&str],
    name: &str,
    url: &str,
) -> AppResult<()> {
    let bin = homes
        .bin(cli.bin)
        .ok_or_else(|| failed(p, &format!("{} not found", cli.bin)))?;
    let mut cmd = tokio::process::Command::new(bin);
    tting_task_manager_platform::prepare_tokio_command(&mut cmd);
    homes.confine(&mut cmd);
    let path = std::env::var_os("PATH");
    cmd.args(args.iter().map(|a| match *a {
        "{name}" => name,
        "{url}" => url,
        a => a,
    }))
    .env(
        "PATH",
        tting_task_manager_platform::user_path(path.as_deref()),
    )
    .env("NO_COLOR", "1")
    .current_dir(&homes.home)
    .stdin(Stdio::null())
    .kill_on_drop(true);
    let out = tokio::time::timeout(CLI_TIMEOUT, cmd.output())
        .await
        .map_err(|_| failed(p, &format!("{} did not answer", cli.bin)))?
        .map_err(|e| failed(p, &e.to_string()))?;
    if out.status.success() {
        return Ok(());
    }
    let text = [out.stderr, out.stdout].concat();
    let text = String::from_utf8_lossy(&text);
    let line = text.lines().find(|l| !l.trim().is_empty());
    Err(failed(p, line.unwrap_or("unknown error")))
}

pub(crate) async fn set_mcp(homes: &Homes, p: Provider, on: bool, url: &str) -> AppResult<()> {
    let state = {
        let homes = homes.clone();
        crate::blocking(move || mcp_state(&homes, p)).await?
    };
    if (state == InstallState::Installed) == on {
        return Ok(());
    }
    let Some(cli) = p.agent().mcp_cli() else {
        let file = homes.cursor.join(MCP_FILE);
        return edit_json(&file, |root| {
            let servers = entry(root, "mcpServers", json!({}));
            let servers = servers.as_object_mut().ok_or("mcpServers")?;
            if on {
                servers.insert(MCP_NAME.into(), json!({ "url": url }));
            } else {
                servers.shift_remove(MCP_NAME);
            }
            Ok(())
        });
    };
    let args = if on { cli.add } else { cli.remove };
    run(homes, p, &cli, args, MCP_NAME, url).await?;
    let homes = homes.clone();
    let now = crate::blocking(move || mcp_state(&homes, p)).await?;
    if (now == InstallState::Installed) == on {
        return Ok(());
    }
    Err(failed(p, "its settings did not change"))
}

fn old_mcp_name() -> String {
    format!("{}-connect", legacy::NAME)
}

fn has_mcp(homes: &Homes, p: Provider, name: &str) -> bool {
    let all = p.agent().mcp(homes);
    all.iter().any(|m| m.name == name && m.scope == Scope::User)
}

/// 옛 이름으로 넣어 둔 전용 MCP 를 새 이름으로 바꿔 넣는다. 새 이름을 넣은 뒤에만 옛 이름을 뺀다. 바꿨으면 true.
pub(crate) async fn rename_mcp(homes: &Homes, p: Provider, url: &str) -> AppResult<bool> {
    let old = old_mcp_name();
    let (h, o) = (homes.clone(), old.clone());
    let (was, now) =
        crate::blocking(move || (has_mcp(&h, p, &o), has_mcp(&h, p, MCP_NAME))).await?;
    if !was {
        return Ok(false);
    }
    let Some(cli) = p.agent().mcp_cli() else {
        edit_json(&homes.cursor.join(MCP_FILE), |root| {
            let servers = root["mcpServers"].as_object_mut().ok_or("mcpServers")?;
            servers.shift_remove(&old);
            servers
                .entry(MCP_NAME)
                .or_insert_with(|| json!({ "url": url }));
            Ok(())
        })?;
        return Ok(true);
    };
    if !now {
        run(homes, p, &cli, cli.add, MCP_NAME, url).await?;
    }
    run(homes, p, &cli, cli.remove, &old, url).await?;
    Ok(true)
}

/// 옛 이름으로 넣어 둔 전용 스킬을 새 이름으로 바꿔 넣는다. 옛 사본은 보관함의 `.removed` 로 간다. 바꿨으면 true.
pub(crate) fn rename_skill(
    homes: &Homes,
    p: Provider,
    source: &Path,
    library: &Path,
) -> AppResult<bool> {
    let root = skill_root(homes, p);
    if !root.iter().any(|r| r.dir.join(legacy::NAME).is_dir()) {
        return Ok(false);
    }
    library::put(library, source, SKILL_NAME, p, &root, true)?;
    library::take_out(library, legacy::NAME, p, &root)?;
    Ok(true)
}

/// 파일이 없으면 만들고, 읽을 수 없는 모양이면 건드리지 않는다.
fn edit_json(
    path: &Path,
    edit: impl FnOnce(&mut Value) -> Result<(), &'static str>,
) -> AppResult<()> {
    let odd = |what: &str| failed(Provider::Cursor, &format!("{}: {what}", path.display()));
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut root = match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => {
            serde_json::from_str(&text).map_err(|e| odd(&e.to_string()))?
        }
        Ok(_) => json!({}),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(odd(&e.to_string())),
    };
    if !root.is_object() {
        return Err(odd("not an object"));
    }
    edit(&mut root).map_err(odd)?;
    let text = serde_json::to_string_pretty(&root)? + "\n";
    let save = || -> std::io::Result<()> {
        let dir = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let temp = dir.join(format!(".tting-task-manager-{}.tmp", std::process::id()));
        std::fs::write(&temp, text)?;
        if let Ok(meta) = std::fs::metadata(&path) {
            std::fs::set_permissions(&temp, meta.permissions())?;
        }
        std::fs::rename(&temp, &path)
    };
    save().map_err(|e| odd(&e.to_string()))
}

fn entry<'a>(root: &'a mut Value, key: &str, empty: Value) -> &'a mut Value {
    let slot = &mut root[key];
    if slot.is_null() {
        *slot = empty;
    }
    slot
}

fn is_ours(hook: &Value) -> bool {
    let mine = format!("{HOOK_COMMAND} {}", Provider::Cursor.id());
    hook["command"].as_str().is_some_and(|c| c.contains(&mine))
}

fn hook_commands(homes: &Homes) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(homes.cursor.join(HOOKS_FILE)).ok()?;
    let root: Value = serde_json::from_str(&text).ok()?;
    HOOKS
        .iter()
        .map(|(event, _)| {
            let list = root["hooks"][event].as_array()?;
            let ours = list.iter().find(|h| is_ours(h))?;
            ours["command"].as_str().map(str::to_string)
        })
        .collect()
}

pub(crate) fn hook_is_on(homes: &Homes) -> bool {
    hook_commands(homes).is_some()
}

/// `command` 가 있으면 넣고 없으면 뺀다. 남이 넣은 hook 은 그대로 둔다.
pub(crate) fn set_hook(homes: &Homes, command: Option<&str>) -> AppResult<()> {
    edit_json(&homes.cursor.join(HOOKS_FILE), |root| {
        entry(root, "version", json!(1));
        let hooks = entry(root, "hooks", json!({}));
        if !hooks.is_object() {
            return Err("hooks");
        }
        for (event, matcher) in HOOKS {
            let list = entry(hooks, event, json!([]));
            let list = list.as_array_mut().ok_or(event)?;
            list.retain(|h| !is_ours(h));
            if let Some(command) = command {
                let mut hook = json!({ "command": command });
                if let Some(m) = matcher {
                    hook["matcher"] = json!(m);
                }
                list.push(hook);
            }
        }
        let map = hooks.as_object_mut().ok_or("hooks")?;
        map.retain(|_, list| list.as_array().is_none_or(|l| !l.is_empty()));
        Ok(())
    })
}

pub(crate) fn hook_wanted(c: &Connection, p: Provider) -> AppResult<bool> {
    let row: Option<bool> = c
        .query_row(
            "SELECT wanted FROM skillhub_hooks WHERE provider = ?1",
            [p.id()],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)?;
    Ok(row.unwrap_or(true))
}

pub(crate) fn want_hook(c: &Connection, p: Provider, on: bool) -> AppResult<()> {
    exec(
        c,
        "INSERT INTO skillhub_hooks (provider, wanted) VALUES (?1, ?2)
         ON CONFLICT (provider) DO UPDATE SET wanted = excluded.wanted",
        params![p.id(), on],
    )?;
    Ok(())
}

/// 사람이 끄지 않았으면 hook 을 넣고, 앱이 옮겨져 명령이 달라졌으면 고친다. 바꿨으면 true.
pub(crate) fn keep_hook(homes: &Homes, p: Provider, command: &str) -> AppResult<bool> {
    if !p.agent().needs_hook() || !p.agent().installed(homes) {
        return Ok(false);
    }
    let same = hook_commands(homes).is_some_and(|all| all.iter().all(|c| c == command));
    if same {
        return Ok(false);
    }
    set_hook(homes, Some(command))?;
    Ok(true)
}
