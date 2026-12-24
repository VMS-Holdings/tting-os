//! AI CLI 가 깔린 방식. 앱이 쓰는 실행 파일의 자리를 보고 가르고, 그 자리를 올리는 명령을 만든다.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tting_task_manager_platform::{can_write, canonicalize};

use super::{Runner, argv, read_json};

const ASK_TIMEOUT: Duration = Duration::from_secs(20);
/// ref: https://code.claude.com/docs/en/setup#install-with-linux-package-managers
const SYSTEM_PACKAGE: &str = "claude-code";
const SYSTEM_SOURCES: [&str; 3] = [
    "/etc/apt/sources.list.d/claude-code.list",
    "/etc/yum.repos.d/claude-code.repo",
    "/etc/apk/repositories",
];

#[derive(Debug, Clone, PartialEq)]
pub enum How {
    /// 공식 설치 스크립트. CLI 가 스스로 올린다.
    Script,
    Homebrew {
        prefix: PathBuf,
        name: String,
        cask: bool,
    },
    Npm {
        prefix: PathBuf,
    },
    Pnpm {
        home: PathBuf,
    },
    Bun {
        home: PathBuf,
    },
    Mise {
        bin: PathBuf,
        tool: String,
    },
    Winget {
        id: String,
    },
    Apt,
    Dnf,
    Apk,
    /// 알아내지 못했다. CLI 가 스스로 올리게 둔다.
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    provider: &'static str,
    pub how: How,
    path: PathBuf,
    /// 링크를 따라간 실제 파일
    real: PathBuf,
    /// npm · pnpm · bun 이 푼 패키지 폴더
    package_dir: Option<PathBuf>,
    /// npm 의 `latest` · `stable` 꼬리표
    tag: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub via: Option<String>,
    pub path: String,
    pub command: String,
    /// 관리자 암호를 물어 터미널에서 돌려야 한다
    pub terminal: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(&'static str, String)>,
    /// 묻지 않게 하는 인자. 화면의 명령에는 넣지 않는다.
    pub quiet: &'static [&'static str],
}

impl Step {
    fn new(program: impl Into<String>, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: argv(args),
            env: vec![],
            quiet: &[],
        }
    }

    pub fn argv(&self) -> Vec<String> {
        let quiet = self.quiet.iter().map(|a| a.to_string());
        self.args.iter().cloned().chain(quiet).collect()
    }

    fn line(&self) -> String {
        let name = Path::new(&self.program).file_name();
        let name = name.map_or(self.program.clone(), |n| n.to_string_lossy().to_string());
        let words = std::iter::once(name).chain(self.args.iter().map(|a| quoted(a)));
        words.collect::<Vec<_>>().join(" ")
    }
}

fn quoted(arg: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || r"@%+=:,./\_-".contains(c);
    if !arg.is_empty() && arg.chars().all(plain) {
        return arg.into();
    }
    format!("'{}'", arg.replace('\'', r"'\''"))
}

pub fn bin(provider: &str) -> &str {
    match provider {
        "antigravity" => "agy",
        other => other,
    }
}

pub fn npm_package(provider: &str) -> Option<&'static str> {
    match provider {
        "claude" => Some("@anthropic-ai/claude-code"),
        "codex" => Some("@openai/codex"),
        "grok" => Some("@xai-official/grok"),
        _ => None,
    }
}

/// `dir` 를 품은 폴더와 `dir` 바로 아래의 이름.
fn split_at(p: &Path, dir: &str) -> Option<(PathBuf, String)> {
    let parts: Vec<_> = p.components().collect();
    let i = parts.iter().position(|c| c.as_os_str() == dir)?;
    let below = parts.get(i + 1)?.as_os_str().to_str()?;
    Some((parts[..i].iter().collect(), below.to_string()))
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries.map(|e| e.path()).filter(|p| p.is_dir()).collect()
}

/// pnpm 은 링크가 아니라 스크립트를 둔다. 그 옆 `global/<판>/` 에 패키지가 있는지 본다 (11 부터는 한 겹 더 안).
fn in_pnpm_home(home: &Path, package: &str) -> Option<PathBuf> {
    let roots = subdirs(&home.join("global"));
    let nested = roots.iter().flat_map(|r| subdirs(r)).collect::<Vec<_>>();
    let mut dirs = roots.iter().chain(&nested);
    dirs.find_map(|d| Some(d.join("node_modules").join(package)).filter(|p| p.is_dir()))
}

fn from_node_package(link: &Path, real: &Path, package: &str) -> Option<(How, PathBuf)> {
    let dir = link.parent()?;
    let up = dir.parent();
    if let Some(home) = up {
        let at = home.join("install/global/node_modules").join(package);
        if at.is_dir() {
            return Some((How::Bun { home: home.into() }, at));
        }
    }
    for home in [Some(dir), up].into_iter().flatten() {
        if let Some(at) = in_pnpm_home(home, package) {
            return Some((How::Pnpm { home: home.into() }, at));
        }
    }
    // Windows 의 npm 은 prefix 바로 아래에 `codex.cmd` 와 `node_modules` 를 둔다
    let beside = dir.join("node_modules").join(package);
    if beside.is_dir() {
        return Some((How::Npm { prefix: dir.into() }, beside));
    }
    let at = real.ancestors().find(|a| a.ends_with(package))?;
    let modules = at
        .ancestors()
        .nth(Path::new(package).components().count())?;
    let lib = modules
        .parent()
        .filter(|l| modules.ends_with("node_modules") && l.ends_with("lib"))?;
    let prefix = lib.parent()?.to_path_buf();
    Some((How::Npm { prefix }, at.into()))
}

/// npm 으로 깐 grok 도 실행 파일을 `~/.grok/bin` 에 둔다. 어떻게 깔렸는지는 grok 이 설정에 적는다.
fn grok_came_by_npm(link: &Path) -> bool {
    let home = link.parent().and_then(Path::parent);
    let config = home.and_then(|h| std::fs::read_to_string(h.join("config.toml")).ok());
    let line = |l: &str| l.replace(' ', "") == r#"installer="npm""#;
    config.is_some_and(|c| c.lines().any(line))
}

fn is_script(provider: &str, link: &Path, real: &Path) -> bool {
    let in_dir = |d: &str| link.parent().is_some_and(|p| p.ends_with(d));
    match provider {
        "codex" => split_at(real, "standalone").is_some_and(|(p, _)| p.ends_with("packages")),
        "grok" => in_dir(".grok/bin") && !grok_came_by_npm(link),
        "antigravity" => in_dir(".local/bin") || in_dir("agy/bin"),
        _ => in_dir(".local/bin"),
    }
}

/// 파일의 자리만 보고 가른다. mise 는 도구 이름을 물어야 해서 `tool` 이 빈 채로 나온다.
fn place(provider: &str, link: &Path, real: &Path, by_mise: bool) -> (How, Option<PathBuf>) {
    for (dir, cask) in [("Caskroom", true), ("Cellar", false)] {
        if let Some((prefix, name)) = split_at(real, dir) {
            return (How::Homebrew { prefix, name, cask }, None);
        }
    }
    if let Some((_, folder)) = split_at(real, "Packages").filter(|(p, _)| p.ends_with("WinGet")) {
        let id = folder.split('_').next().unwrap_or_default().to_string();
        return (How::Winget { id }, None);
    }
    let own_tool =
        |(p, tool): (PathBuf, String)| (by_mise || p.ends_with("mise")) && tool != "node";
    if split_at(real, "installs").is_some_and(own_tool) {
        let (bin, tool) = (PathBuf::from("mise"), String::new());
        return (How::Mise { bin, tool }, None);
    }
    if let Some((how, at)) = npm_package(provider).and_then(|p| from_node_package(link, real, p)) {
        return (how, Some(at));
    }
    if is_script(provider, link, real) {
        return (How::Script, None);
    }
    (How::Unknown, None)
}

async fn ask(runner: &dyn Runner, program: &str, args: &[&str]) -> Option<String> {
    let out = runner.run(program, &argv(args), None, ASK_TIMEOUT).await;
    let out = out.ok().filter(|o| o.ok)?;
    let line = out.stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.to_string())
}

async fn system_owner(runner: &dyn Runner, real: &Path) -> Option<How> {
    if !real.starts_with("/usr/bin") {
        return None;
    }
    let file = real.to_str()?;
    let owners: [(How, &str, &[&str]); 3] = [
        (How::Apt, "dpkg", &["-S", file]),
        (How::Dnf, "rpm", &["-qf", file]),
        (How::Apk, "apk", &["info", "--who-owns", file]),
    ];
    for (how, program, args) in owners {
        let said = ask(runner, program, args).await;
        if said.is_some_and(|s| s.contains(SYSTEM_PACKAGE)) {
            return Some(how);
        }
    }
    None
}

impl Install {
    /// 앱이 쓰는 실행 파일이 어떻게 깔렸는지 본다. 같은 CLI 가 여럿이면 앱이 고르는 하나다.
    pub async fn find(runner: &dyn Runner, provider: &'static str, tag: &'static str) -> Self {
        let name = bin(provider);
        let link = runner.path(name).unwrap_or_else(|| name.into());
        let mut real = canonicalize(&link).unwrap_or_else(|_| link.clone());
        let mut path = link.clone();
        // mise 의 shim 은 모두 mise 자신을 가리킨다. 실제 파일은 mise 가 안다.
        let mise = real
            .file_stem()
            .is_some_and(|n| n == "mise")
            .then(|| real.clone());
        if let Some(m) = &mise {
            let said = ask(runner, &m.to_string_lossy(), &["which", name]).await;
            if let Some(p) = said {
                path = PathBuf::from(p);
                real = canonicalize(&path).unwrap_or_else(|_| path.clone());
            }
        }
        let (mut how, package_dir) = place(provider, &path, &real, mise.is_some());
        if let How::Mise { bin: m, tool } = &mut how {
            if let Some(shim) = mise {
                *m = shim;
            }
            let args = ["which", "--plugin", name];
            match ask(runner, &m.to_string_lossy(), &args).await {
                Some(said) => *tool = said,
                None => how = How::Unknown,
            }
        }
        if how == How::Unknown
            && provider == "claude"
            && let Some(owner) = system_owner(runner, &real).await
        {
            how = owner;
        }
        Self {
            provider,
            how,
            path,
            real,
            package_dir,
            tag,
        }
    }

    /// WinGet 은 도는 실행 파일을 덮어쓰지 못한다. 도는 파일은 이름을 바꿔 비켜 두고 그 자리에 사본을 둔다.
    /// ref: https://code.claude.com/docs/en/setup#auto-updates
    pub fn step_aside(&self) -> std::io::Result<()> {
        if !matches!(self.how, How::Winget { .. }) {
            return Ok(());
        }
        self.sweep_aside();
        let aside = self.aside(&chrono::Utc::now().timestamp_millis().to_string());
        std::fs::rename(&self.real, &aside)?;
        std::fs::copy(&aside, &self.real)
            .map(drop)
            .or_else(|e| std::fs::rename(&aside, &self.real).and(Err(e)))
    }

    /// 비켜 둔 파일을 지운다. 아직 도는 것은 지워지지 않고 다음 업데이트 때 다시 지운다.
    pub fn sweep_aside(&self) {
        if !matches!(self.how, How::Winget { .. }) {
            return;
        }
        let old = self.aside("");
        let entries = self.real.parent().map(std::fs::read_dir);
        for e in entries.into_iter().flatten().flatten().flatten() {
            if e.path()
                .to_string_lossy()
                .starts_with(&*old.to_string_lossy())
            {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    fn aside(&self, mark: &str) -> PathBuf {
        PathBuf::from(format!("{}.old.{mark}", self.real.display()))
    }

    fn via(&self) -> Option<&'static str> {
        Some(match self.how {
            How::Script => "script",
            How::Homebrew { .. } => "homebrew",
            How::Npm { .. } => "npm",
            How::Pnpm { .. } => "pnpm",
            How::Bun { .. } => "bun",
            How::Mise { .. } => "mise",
            How::Winget { .. } => "winget",
            How::Apt => "apt",
            How::Dnf => "dnf",
            How::Apk => "apk",
            How::Unknown => return None,
        })
    }

    pub fn shown(&self) -> Shown {
        Shown {
            via: self.via().map(Into::into),
            path: self.path.to_string_lossy().to_string(),
            command: self.command(),
            terminal: self.needs_admin(),
        }
    }

    /// 관리자 암호가 있어야 한다: OS 의 패키지 관리자, 또는 이 사용자가 쓸 수 없는 npm 폴더.
    pub fn needs_admin(&self) -> bool {
        match &self.how {
            How::Apt | How::Dnf | How::Apk => true,
            How::Npm { .. } => {
                let holder = self.package_dir.as_deref().and_then(Path::parent);
                holder.is_some_and(|d| !can_write(d))
            }
            _ => false,
        }
    }

    pub fn command(&self) -> String {
        let system = |line: &str| line.replace("{}", SYSTEM_PACKAGE);
        match self.how {
            // `apt upgrade <패키지>` 는 다른 패키지까지 모두 올린다 (apt-get(8))
            How::Apt => system("sudo apt update && sudo apt install --only-upgrade {}"),
            How::Dnf => system("sudo dnf upgrade {}"),
            How::Apk => system("sudo apk update && sudo apk upgrade {}"),
            _ if self.needs_admin() => format!("sudo {}", self.step().line()),
            _ => self.step().line(),
        }
    }

    pub fn step(&self) -> Step {
        let package = npm_package(self.provider).unwrap_or_default();
        let package = format!("{package}@{}", self.tag);
        let near = |dir: &Path, name: &str| {
            let own = dir.join("bin").join(name);
            if own.is_file() {
                own.to_string_lossy().to_string()
            } else {
                name.to_string()
            }
        };
        let text = |p: &Path| p.to_string_lossy().to_string();
        match &self.how {
            How::Homebrew { prefix, name, cask } => {
                let kind = if *cask { "--cask" } else { "--formula" };
                let brew = near(prefix, "brew");
                let mut step = Step::new(brew, &["upgrade", kind, name]);
                step.env = vec![("HOMEBREW_NO_ENV_HINTS", "1".into())];
                step
            }
            How::Npm { prefix } => {
                let args = ["install", "-g", "--prefix", &text(prefix), &package];
                Step::new(near(prefix, "npm"), &args)
            }
            How::Pnpm { home } => {
                let mut step = Step::new("pnpm", &["add", "-g", &package]);
                step.env = vec![("PNPM_HOME", text(home))];
                step
            }
            How::Bun { home } => {
                let mut step = Step::new(near(home, "bun"), &["install", "-g", &package]);
                step.env = vec![("BUN_INSTALL", text(home))];
                step
            }
            // 설정에 버전을 못 박아 두었으면 `--bump` 가 있어야 올라간다
            How::Mise { bin, tool } => {
                let mut step = Step::new(text(bin), &["upgrade", "--bump", tool]);
                step.quiet = &["--yes"];
                step
            }
            How::Winget { id } => {
                let mut step = Step::new("winget", &["upgrade", "--id", id, "--exact"]);
                step.quiet = &[
                    "--silent",
                    "--accept-source-agreements",
                    "--accept-package-agreements",
                    "--disable-interactivity",
                ];
                step
            }
            _ => Step::new(bin(self.provider), &["update"]),
        }
    }

    /// 실행 파일이 망가져 버전을 답하지 못할 때 패키지에 적힌 버전.
    pub fn package_version(&self) -> Option<String> {
        let manifest = read_json(&self.package_dir.as_ref()?.join("package.json"))?;
        manifest["version"].as_str().map(Into::into)
    }
}

/// Linux 저장소는 채널마다 주소가 다르다.
pub fn system_channel() -> &'static str {
    let latest = SYSTEM_SOURCES.iter().any(|f| {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        let mut urls = ["apt", "rpm", "apk"].iter();
        urls.any(|kind| text.contains(&format!("claude-code/{kind}/latest")))
    });
    if latest { "latest" } else { "stable" }
}
